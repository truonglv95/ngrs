//! Parsed `SourceFile` representation capable of flattening chained source maps (e.g.
//! generated `.js` -> inline/external template -> original `.ts`) and resolving original
//! line/column locations.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/sourcemaps/src/source_file.ts`.

use std::sync::Arc;

use indexmap::{IndexMap, IndexSet};
use rustc_hash::FxHashMap;

use super::raw_source_map::{
    RawSourceMap, SourceMapInfo, SourceMapSegment, decode_vlq_mappings, encode_vlq_mappings,
    is_source_map_comment_line,
};
use super::segment_marker::{SegmentMarker, compare_segments, offset_segment};
use crate::file_system::{AbsoluteFsPath, PathManipulation};

/// Strips inline and external `sourceMappingURL` comments from `contents` and collapses a trailing
/// double newline `\n\n$` into `\n`.
///
/// Mirrors `removeSourceMapComments` in
/// `@angular/compiler-cli/src/ngtsc/sourcemaps/src/source_file.ts`.
pub fn remove_source_map_comments(contents: &str) -> String {
    if !contents.contains("sourceMappingURL=") {
        if contents.ends_with("\n\n") {
            let mut out = contents[..contents.len() - 1].to_owned();
            let _ = &mut out;
            return out;
        }
        return contents.to_owned();
    }
    remove_source_map_comments_slow(contents)
}

fn remove_source_map_comments_owned(mut contents: String) -> String {
    if !contents.contains("sourceMappingURL=") {
        if contents.ends_with("\n\n") {
            contents.pop();
        }
        return contents;
    }
    remove_source_map_comments_slow(&contents)
}

fn remove_source_map_comments_slow(contents: &str) -> String {
    let mut out = String::with_capacity(contents.len());

    for (idx, raw_line) in contents.split('\n').enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        if is_source_map_comment_line(raw_line) {
            if raw_line.ends_with('\r') {
                out.push('\r');
            }
        } else {
            out.push_str(raw_line);
        }
    }

    if out.ends_with("\n\n") {
        out.pop();
    }
    out
}

/// Resolved original location returned by [`SourceFile::get_original_location`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalLocation {
    pub file: AbsoluteFsPath,
    pub line: usize,
    pub column: usize,
}

/// A mapping between a `generated_segment` in a generated file and an `original_segment` in an
/// `original_source` [`SourceFile`], with an optional symbol `name`.
///
/// Mirrors `Mapping` in `@angular/compiler-cli/src/ngtsc/sourcemaps/src/source_file.ts`.
#[derive(Debug, Clone)]
pub struct Mapping {
    pub generated_segment: SegmentMarker,
    pub original_source: Arc<SourceFile>,
    pub original_segment: SegmentMarker,
    pub name: Option<String>,
}

impl PartialEq for Mapping {
    fn eq(&self, other: &Self) -> bool {
        self.generated_segment == other.generated_segment
            && Arc::ptr_eq(&self.original_source, &other.original_source)
            && self.original_segment == other.original_segment
            && self.name == other.name
    }
}

impl Eq for Mapping {}

/// Loaded source file and its transitively flattened source-map [`Mapping`]s.
///
/// Mirrors `SourceFile` in `@angular/compiler-cli/src/ngtsc/sourcemaps/src/source_file.ts`.
#[derive(Debug)]
pub struct SourceFile {
    pub source_path: AbsoluteFsPath,
    pub contents: String,
    pub raw_map: Option<SourceMapInfo>,
    pub sources: Vec<Option<Arc<SourceFile>>>,
    pub start_of_line_positions: Vec<usize>,
    pub flattened_mappings: Vec<Mapping>,
}

impl SourceFile {
    /// Constructs a [`SourceFile`] (wrapped in [`Arc`]) and immediately flattens any chained
    /// upstream source maps from `sources`.
    pub fn new(
        source_path: AbsoluteFsPath,
        raw_contents: impl Into<String>,
        raw_map: Option<SourceMapInfo>,
        sources: Vec<Option<Arc<SourceFile>>>,
    ) -> Arc<Self> {
        let contents = remove_source_map_comments_owned(raw_contents.into());
        let start_of_line_positions = compute_start_of_line_positions(&contents);
        let flattened_mappings =
            flatten_mappings_internal(raw_map.as_ref(), &sources, &start_of_line_positions);

        Arc::new(Self {
            source_path,
            contents,
            raw_map,
            sources,
            start_of_line_positions,
            flattened_mappings,
        })
    }

    /// Renders a flattened [`RawSourceMap`] whose `sources` and `mappings` point directly to the
    /// pure original upstream source files relative to `self.source_path`'s directory.
    ///
    /// Mirrors `SourceFile.renderFlattenedSourceMap`.
    pub fn render_flattened_source_map(&self, fs: &dyn PathManipulation) -> RawSourceMap {
        let mut sources: Vec<String> = Vec::new();
        let mut sources_content: Vec<Option<String>> = Vec::new();
        let mut source_idx_by_path: IndexMap<String, usize> = IndexMap::new();
        let mut source_idx_by_ptr: FxHashMap<usize, usize> = FxHashMap::default();
        let mut names_set: IndexSet<String> = IndexSet::new();
        let max_line = self
            .flattened_mappings
            .last()
            .map_or(0, |m| m.generated_segment.line + 1);
        let mut mappings: Vec<Vec<SourceMapSegment>> = Vec::with_capacity(max_line);

        let source_path_dir = fs.dirname_str(self.source_path.as_str());

        for mapping in &self.flattened_mappings {
            let src_ptr = Arc::as_ptr(&mapping.original_source) as usize;
            let source_index = if let Some(&cached_idx) = source_idx_by_ptr.get(&src_ptr) {
                cached_idx
            } else {
                let rel_path = fs
                    .relative_str(&source_path_dir, mapping.original_source.source_path.as_str())
                    .into_string();
                let idx = if let Some(&existing_idx) = source_idx_by_path.get(&rel_path) {
                    existing_idx
                } else {
                    let new_idx = sources.len();
                    source_idx_by_path.insert(rel_path.clone(), new_idx);
                    sources.push(rel_path);
                    sources_content.push(Some(mapping.original_source.contents.clone()));
                    new_idx
                };
                source_idx_by_ptr.insert(src_ptr, idx);
                idx
            };

            let name_index = mapping.name.as_ref().map(|n| {
                if let Some((idx, _)) = names_set.get_full(n.as_str()) {
                    idx
                } else {
                    let (idx, _) = names_set.insert_full(n.clone());
                    idx
                }
            });

            let seg = SourceMapSegment {
                generated_column: mapping.generated_segment.column,
                source_index: Some(source_index),
                source_line: Some(mapping.original_segment.line),
                source_column: Some(mapping.original_segment.column),
                name_index,
            };

            let line = mapping.generated_segment.line;
            if mappings.len() <= line {
                mappings.resize_with(line + 1, Vec::new);
            }
            mappings[line].push(seg);
        }

        let names: Vec<String> = names_set.into_iter().collect();

        RawSourceMap {
            version: 3,
            file: Some(
                fs.relative_str(&source_path_dir, self.source_path.as_str())
                    .into_string(),
            ),
            source_root: None,
            sources,
            names,
            sources_content: Some(sources_content),
            mappings: encode_vlq_mappings(&mappings),
        }
    }

    /// Resolves a `(line, column)` (0-based, UTF-16 column) in this generated file back to its
    /// original source file, line, and column across all flattened source maps.
    ///
    /// Mirrors `SourceFile.getOriginalLocation`.
    pub fn get_original_location(&self, line: usize, column: usize) -> Option<OriginalLocation> {
        if self.flattened_mappings.is_empty() {
            return None;
        }

        let position = if line < self.start_of_line_positions.len() {
            self.start_of_line_positions[line] + column
        } else {
            self.contents.encode_utf16().count()
        };

        let location_segment = SegmentMarker::new(line, column, position);
        let mapping_idx = find_last_mapping_index_before(
            &self.flattened_mappings,
            &location_segment,
            false,
            0,
        )
        .unwrap_or(0);

        let mapping = &self.flattened_mappings[mapping_idx];
        let offset = (location_segment.position as isize) - (mapping.generated_segment.position as isize);
        let offset_original = offset_segment(
            &mapping.original_source.start_of_line_positions,
            &mapping.original_segment,
            offset,
        );

        Some(OriginalLocation {
            file: mapping.original_source.source_path.clone(),
            line: offset_original.line,
            column: offset_original.column,
        })
    }
}

fn flatten_mappings_internal(
    raw_map: Option<&SourceMapInfo>,
    sources: &[Option<Arc<SourceFile>>],
    start_of_line_positions: &[usize],
) -> Vec<Mapping> {
    if raw_map.is_none() {
        return Vec::new();
    }
    let mappings = parse_mappings(
        raw_map.map(|m| &m.map),
        sources,
        start_of_line_positions,
    );
    if mappings.is_empty() {
        return mappings;
    }

    // Fast path for 1-level source maps (e.g. `.mjs.map -> .ts` where all upstream sources have
    // empty `flattened_mappings`): zero `Arc<SegmentMarker>` allocations, zero sorting, and zero
    // `Mapping::clone()` calls!
    if sources
        .iter()
        .all(|s| s.as_ref().is_none_or(|sf| sf.flattened_mappings.is_empty()))
    {
        return mappings;
    }

    // Build flat `next_in_source` index links without allocating `Arc<SegmentMarker>` chains.
    let mut next_in_source: Vec<Option<usize>> = vec![None; mappings.len()];
    {
        let mut indices_by_source: FxHashMap<usize, Vec<usize>> = FxHashMap::default();
        for (idx, mapping) in mappings.iter().enumerate() {
            let key = Arc::as_ptr(&mapping.original_source) as usize;
            indices_by_source.entry(key).or_default().push(idx);
        }
        for mut indices in indices_by_source.into_values() {
            indices.sort_by_key(|&i| mappings[i].original_segment.position);
            for pair in indices.windows(2) {
                next_in_source[pair[0]] = Some(pair[1]);
            }
        }
    }

    let mut flattened = Vec::with_capacity(mappings.len());

    for (idx, a_to_b) in mappings.iter().enumerate() {
        let b_source = &a_to_b.original_source;
        if b_source.flattened_mappings.is_empty() {
            flattened.push(a_to_b.clone());
            continue;
        }

        let incoming_start = &a_to_b.original_segment;
        let incoming_end = next_in_source[idx].map(|next_idx| &mappings[next_idx].original_segment);

        let outgoing_start_idx = find_last_mapping_index_before(
            &b_source.flattened_mappings,
            incoming_start,
            false,
            0,
        )
        .unwrap_or(0);

        let outgoing_end_idx = match incoming_end {
            Some(end_marker) => match find_last_mapping_index_before(
                &b_source.flattened_mappings,
                end_marker,
                true,
                outgoing_start_idx,
            ) {
                Some(idx) => Some(idx),
                None => continue,
            },
            None => Some(b_source.flattened_mappings.len() - 1),
        };

        if let Some(end_idx) = outgoing_end_idx {
            for b_to_c in &b_source.flattened_mappings[outgoing_start_idx..=end_idx] {
                flattened.push(merge_mappings(start_of_line_positions, a_to_b, b_to_c));
            }
        }
    }

    flattened
}

/// Binary searches `mappings[lower_index..]` for the highest mapping index whose
/// `generated_segment` is `<= marker` (when `exclusive == false`) or `< marker` (when
/// `exclusive == true`), returning `None` (`-1` in TS) if none matches.
///
/// Mirrors `findLastMappingIndexBefore` in
/// `@angular/compiler-cli/src/ngtsc/sourcemaps/src/source_file.ts`.
pub fn find_last_mapping_index_before(
    mappings: &[Mapping],
    marker: &SegmentMarker,
    exclusive: bool,
    lower_index: usize,
) -> Option<usize> {
    if mappings.is_empty() || lower_index >= mappings.len() {
        return None;
    }

    let test: isize = if exclusive { -1 } else { 0 };
    if compare_segments(&mappings[lower_index].generated_segment, marker) > test {
        return None;
    }

    let mut low = lower_index as isize;
    let mut high = (mappings.len() - 1) as isize;
    let mut matching: Option<usize> = None;

    while low <= high {
        let mid = ((high + low) >> 1) as usize;
        if compare_segments(&mappings[mid].generated_segment, marker) <= test {
            matching = Some(mid);
            low = (mid as isize) + 1;
        } else {
            high = (mid as isize) - 1;
        }
    }

    matching
}

/// Merges an `A -> B` mapping (`ab`) and a `B -> C` mapping (`bc`) into an `A -> C` mapping,
/// accounting for offset shifts between `ab.original_segment` and `bc.generated_segment`.
///
/// Mirrors `mergeMappings` in `@angular/compiler-cli/src/ngtsc/sourcemaps/src/source_file.ts`.
pub fn merge_mappings(
    generated_source_start_of_line_positions: &[usize],
    ab: &Mapping,
    bc: &Mapping,
) -> Mapping {
    let name = bc.name.clone().or_else(|| ab.name.clone());
    let diff = compare_segments(&bc.generated_segment, &ab.original_segment);

    if diff > 0 {
        Mapping {
            name,
            generated_segment: offset_segment(
                generated_source_start_of_line_positions,
                &ab.generated_segment,
                diff,
            ),
            original_source: Arc::clone(&bc.original_source),
            original_segment: bc.original_segment.without_next(),
        }
    } else {
        Mapping {
            name,
            generated_segment: ab.generated_segment.without_next(),
            original_source: Arc::clone(&bc.original_source),
            original_segment: offset_segment(
                &bc.original_source.start_of_line_positions,
                &bc.original_segment,
                -diff,
            ),
        }
    }
}

/// Parses `raw_map.mappings` into [`Mapping`] records referencing `sources`.
///
/// Mirrors `parseMappings` in `@angular/compiler-cli/src/ngtsc/sourcemaps/src/source_file.ts`.
pub fn parse_mappings(
    raw_map: Option<&RawSourceMap>,
    sources: &[Option<Arc<SourceFile>>],
    generated_source_start_of_line_positions: &[usize],
) -> Vec<Mapping> {
    let Some(raw_map) = raw_map else {
        return Vec::new();
    };
    let Ok(decoded_lines) = decode_vlq_mappings(&raw_map.mappings) else {
        return Vec::new();
    };

    let mut mappings = Vec::new();
    for (generated_line, line_segments) in decoded_lines.into_iter().enumerate() {
        for seg in line_segments {
            let (Some(src_idx), Some(orig_line), Some(orig_col)) =
                (seg.source_index, seg.source_line, seg.source_column)
            else {
                continue;
            };
            let Some(Some(original_source)) = sources.get(src_idx) else {
                continue;
            };

            let name = seg
                .name_index
                .and_then(|n_idx| raw_map.names.get(n_idx).cloned());

            let gen_line_start = generated_source_start_of_line_positions
                .get(generated_line)
                .copied()
                .unwrap_or_else(|| {
                    generated_source_start_of_line_positions
                        .last()
                        .copied()
                        .unwrap_or(0)
                });
            let orig_line_start = original_source
                .start_of_line_positions
                .get(orig_line)
                .copied()
                .unwrap_or_else(|| {
                    original_source
                        .start_of_line_positions
                        .last()
                        .copied()
                        .unwrap_or(0)
                });

            let generated_segment = SegmentMarker::new(
                generated_line,
                seg.generated_column,
                gen_line_start + seg.generated_column,
            );
            let original_segment = SegmentMarker::new(
                orig_line,
                orig_col,
                orig_line_start + orig_col,
            );

            mappings.push(Mapping {
                generated_segment,
                original_source: Arc::clone(original_source),
                original_segment,
                name,
            });
        }
    }

    mappings
}

/// Insertion-ordered map from [`SourceFile`] identity to sorted original [`SegmentMarker`]s,
/// returned by [`extract_original_segments`].
///
/// Mirrors `Map<SourceFile, SegmentMarker[]>` in
/// `@angular/compiler-cli/src/ngtsc/sourcemaps/src/source_file.ts`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OriginalSegmentsMap {
    by_source: IndexMap<usize, Vec<SegmentMarker>>,
}

impl OriginalSegmentsMap {
    /// Creates an empty [`OriginalSegmentsMap`].
    pub fn new() -> Self {
        Self {
            by_source: IndexMap::new(),
        }
    }

    /// Returns `true` if the map contains no entries.
    pub fn is_empty(&self) -> bool {
        self.by_source.is_empty()
    }

    /// Returns the number of original source files in the map.
    pub fn len(&self) -> usize {
        self.by_source.len()
    }

    /// Looks up the sorted [`SegmentMarker`] slice for `source` by `Arc<SourceFile>` identity.
    pub fn get(&self, source: &Arc<SourceFile>) -> Option<&[SegmentMarker]> {
        self.by_source
            .get(&(Arc::as_ptr(source) as usize))
            .map(Vec::as_slice)
    }
}

/// Extracts original [`SegmentMarker`]s grouped by `original_source` identity and sorted
/// in ascending order of `position`.
///
/// Mirrors `extractOriginalSegments` in
/// `@angular/compiler-cli/src/ngtsc/sourcemaps/src/source_file.ts`.
pub fn extract_original_segments(mappings: &[Mapping]) -> OriginalSegmentsMap {
    let mut by_source: IndexMap<usize, Vec<SegmentMarker>> = IndexMap::new();
    for mapping in mappings {
        let key = Arc::as_ptr(&mapping.original_source) as usize;
        by_source
            .entry(key)
            .or_default()
            .push(mapping.original_segment.clone());
    }
    for markers in by_source.values_mut() {
        markers.sort_by_key(|a| a.position);
    }
    OriginalSegmentsMap { by_source }
}

/// Populates `original_segment.next` on every entry in `mappings` so each segment points to the
/// next segment marker in the same `original_source`.
///
/// Mirrors `ensureOriginalSegmentLinks` in
/// `@angular/compiler-cli/src/ngtsc/sourcemaps/src/source_file.ts`.
pub fn ensure_original_segment_links(mappings: &mut [Mapping]) {
    let mut indices_by_source: IndexMap<usize, Vec<usize>> = IndexMap::new();
    for (idx, mapping) in mappings.iter().enumerate() {
        let key = Arc::as_ptr(&mapping.original_source) as usize;
        indices_by_source.entry(key).or_default().push(idx);
    }

    for indices in indices_by_source.values_mut() {
        indices.sort_by_key(|&i| mappings[i].original_segment.position);
        if indices.len() >= 2 {
            for pos in (0..indices.len() - 1).rev() {
                let next_seg = mappings[indices[pos + 1]].original_segment.clone();
                mappings[indices[pos]].original_segment.next = Some(Arc::new(next_seg));
            }
        }
    }
}

/// Computes the cumulative UTF-16 start offset of each `\n`-delimited line in `s` (matching
/// JavaScript's `str.split(/\n/).map(s => s.length)`).
///
/// Mirrors `computeStartOfLinePositions` in
/// `@angular/compiler-cli/src/ngtsc/sourcemaps/src/source_file.ts`.
pub fn compute_start_of_line_positions(s: &str) -> Vec<usize> {
    const NEWLINE_MARKER_OFFSET: usize = 1;
    let est_lines = s.len() / 36 + 2;
    let mut start_positions = Vec::with_capacity(est_lines);
    start_positions.push(0);

    if s.is_ascii() {
        for (idx, &b) in s.as_bytes().iter().enumerate() {
            if b == b'\n' {
                start_positions.push(idx + NEWLINE_MARKER_OFFSET);
            }
        }
        return start_positions;
    }

    let mut cur = 0usize;
    let mut iter = s.split('\n').peekable();
    while let Some(line) = iter.next() {
        if iter.peek().is_some() {
            let len_u16 = if line.is_ascii() {
                line.len()
            } else {
                line.encode_utf16().count()
            };
            cur += len_u16 + NEWLINE_MARKER_OFFSET;
            start_positions.push(cur);
        }
    }
    start_positions
}
