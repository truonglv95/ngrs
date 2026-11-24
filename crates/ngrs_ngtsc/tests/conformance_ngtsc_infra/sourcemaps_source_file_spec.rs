//! 1:1 port of `_submodules/angular/packages/compiler-cli/src/ngtsc/sourcemaps/test/source_file_spec.ts`.

use std::sync::Arc;

use ngrs_ngtsc::file_system::testing::run_in_each_file_system;
use ngrs_ngtsc::file_system::{absolute_from, get_file_system};
use ngrs_ngtsc::sourcemaps::{
    ContentOrigin, Mapping, OriginalLocation, OriginalSegmentsMap, RawSourceMap, SegmentMarker,
    SourceFile, SourceMapInfo, SourceMapSegment, compute_start_of_line_positions,
    encode_vlq_mappings, ensure_original_segment_links, extract_original_segments,
    find_last_mapping_index_before, parse_mappings,
};
use pretty_assertions::assert_eq;

fn seg(gen_col: usize, src_idx: usize, src_line: usize, src_col: usize) -> SourceMapSegment {
    SourceMapSegment::mapped(gen_col, src_idx, src_line, src_col)
}

fn make_markers_mappings(positions: &[usize]) -> (Vec<SegmentMarker>, Vec<Mapping>) {
    let dummy_source = SourceFile::new(absolute_from("/dummy.js"), "", None, Vec::new());
    let mut markers: Vec<SegmentMarker> = Vec::with_capacity(positions.len());
    for &pos in positions.iter().rev() {
        let marker = match markers.last() {
            Some(next) => SegmentMarker::with_next(0, pos, pos, next.clone()),
            None => SegmentMarker::new(0, pos, pos),
        };
        markers.push(marker);
    }
    markers.reverse();
    let mappings = markers
        .iter()
        .map(|m| Mapping {
            generated_segment: m.clone(),
            original_source: Arc::clone(&dummy_source),
            original_segment: SegmentMarker::new(0, 0, 0),
            name: None,
        })
        .collect();
    (markers, mappings)
}

fn remove_original_segment_links(mappings: &[Mapping]) -> Vec<Mapping> {
    mappings
        .iter()
        .map(|m| Mapping {
            generated_segment: m.generated_segment.without_next(),
            original_source: Arc::clone(&m.original_source),
            original_segment: m.original_segment.without_next(),
            name: m.name.clone(),
        })
        .collect()
}

// ============================================================================
// describe('parseMappings()')
// ============================================================================

#[test]
fn parse_mappings_should_be_an_empty_array_for_source_files_with_no_source_map() {
    run_in_each_file_system(|_os| {
        let mappings = parse_mappings(None, &[], &[]);
        assert_eq!(mappings, Vec::new());
    });
}

#[test]
fn parse_mappings_should_be_empty_array_for_source_files_with_no_source_map_mappings() {
    run_in_each_file_system(|_os| {
        let raw_source_map = RawSourceMap {
            mappings: String::new(),
            names: Vec::new(),
            sources: Vec::new(),
            version: 3,
            ..RawSourceMap::default()
        };
        let mappings = parse_mappings(Some(&raw_source_map), &[], &[]);
        assert_eq!(mappings, Vec::new());
    });
}

#[test]
fn parse_mappings_should_parse_the_mappings_from_the_raw_source_map() {
    run_in_each_file_system(|_os| {
        let raw_source_map = RawSourceMap {
            mappings: encode_vlq_mappings(&[vec![seg(0, 0, 0, 0), seg(6, 0, 0, 3)]]),
            names: Vec::new(),
            sources: vec!["a.js".to_owned()],
            version: 3,
            ..RawSourceMap::default()
        };
        let original_source = SourceFile::new(
            absolute_from("/foo/src/a.js"),
            "abcdefg",
            None,
            Vec::new(),
        );
        let mappings = parse_mappings(
            Some(&raw_source_map),
            &[Some(Arc::clone(&original_source))],
            &[0, 8],
        );
        assert_eq!(
            mappings,
            vec![
                Mapping {
                    generated_segment: SegmentMarker::new(0, 0, 0),
                    original_source: Arc::clone(&original_source),
                    original_segment: SegmentMarker::new(0, 0, 0),
                    name: None,
                },
                Mapping {
                    generated_segment: SegmentMarker::new(0, 6, 6),
                    original_source: Arc::clone(&original_source),
                    original_segment: SegmentMarker::new(0, 3, 3),
                    name: None,
                },
            ]
        );
    });
}

// ============================================================================
// describe('extractOriginalSegments()')
// ============================================================================

#[test]
fn extract_original_segments_should_return_an_empty_map_for_source_files_with_no_source_map() {
    run_in_each_file_system(|_os| {
        assert_eq!(
            extract_original_segments(&parse_mappings(None, &[], &[])),
            OriginalSegmentsMap::new()
        );
    });
}

#[test]
fn extract_original_segments_should_be_empty_map_for_source_files_with_no_source_map_mappings() {
    run_in_each_file_system(|_os| {
        let raw_source_map = RawSourceMap {
            mappings: String::new(),
            names: Vec::new(),
            sources: Vec::new(),
            version: 3,
            ..RawSourceMap::default()
        };
        assert_eq!(
            extract_original_segments(&parse_mappings(Some(&raw_source_map), &[], &[])),
            OriginalSegmentsMap::new()
        );
    });
}

#[test]
fn extract_original_segments_should_parse_segments_in_ascending_order_of_original_position() {
    run_in_each_file_system(|_os| {
        let original_source = SourceFile::new(
            absolute_from("/foo/src/a.js"),
            "abcdefg",
            None,
            Vec::new(),
        );
        let raw_source_map = RawSourceMap {
            mappings: encode_vlq_mappings(&[vec![
                seg(0, 0, 0, 0),
                seg(2, 0, 0, 3),
                seg(4, 0, 0, 2),
            ]]),
            names: Vec::new(),
            sources: vec!["a.js".to_owned()],
            version: 3,
            ..RawSourceMap::default()
        };
        let original_segments = extract_original_segments(&parse_mappings(
            Some(&raw_source_map),
            &[Some(Arc::clone(&original_source))],
            &[0, 8],
        ));
        assert_eq!(
            original_segments.get(&original_source),
            Some(
                &[
                    SegmentMarker::new(0, 0, 0),
                    SegmentMarker::new(0, 2, 2),
                    SegmentMarker::new(0, 3, 3),
                ][..]
            )
        );
    });
}

#[test]
fn extract_original_segments_should_create_separate_arrays_for_each_original_source_file() {
    run_in_each_file_system(|_os| {
        let source_a = SourceFile::new(
            absolute_from("/foo/src/a.js"),
            "abcdefg",
            None,
            Vec::new(),
        );
        let source_b = SourceFile::new(
            absolute_from("/foo/src/b.js"),
            "1234567",
            None,
            Vec::new(),
        );
        let raw_source_map = RawSourceMap {
            mappings: encode_vlq_mappings(&[vec![
                seg(0, 0, 0, 0),
                seg(2, 1, 0, 3),
                seg(4, 0, 0, 2),
                seg(5, 1, 0, 5),
                seg(6, 1, 0, 2),
            ]]),
            names: Vec::new(),
            sources: vec!["a.js".to_owned(), "b.js".to_owned()],
            version: 3,
            ..RawSourceMap::default()
        };
        let original_segments = extract_original_segments(&parse_mappings(
            Some(&raw_source_map),
            &[Some(Arc::clone(&source_a)), Some(Arc::clone(&source_b))],
            &[0, 8],
        ));
        assert_eq!(
            original_segments.get(&source_a),
            Some(&[SegmentMarker::new(0, 0, 0), SegmentMarker::new(0, 2, 2)][..])
        );
        assert_eq!(
            original_segments.get(&source_b),
            Some(
                &[
                    SegmentMarker::new(0, 2, 2),
                    SegmentMarker::new(0, 3, 3),
                    SegmentMarker::new(0, 5, 5),
                ][..]
            )
        );
    });
}

// ============================================================================
// describe('findLastMappingIndexBefore')
// ============================================================================

#[test]
fn find_last_mapping_index_before_highest_below_when_not_exact_match() {
    run_in_each_file_system(|_os| {
        let (_markers, mappings) = make_markers_mappings(&[10, 20, 30, 40, 50]);
        let marker = SegmentMarker::new(0, 35, 35);
        let index = find_last_mapping_index_before(&mappings, &marker, false, 0);
        assert_eq!(index, Some(2));
    });
}

#[test]
fn find_last_mapping_index_before_highest_below_with_duplicates_when_not_exact_match() {
    run_in_each_file_system(|_os| {
        let (_markers, mappings) = make_markers_mappings(&[10, 20, 30, 30, 50]);
        let marker = SegmentMarker::new(0, 35, 35);
        let index = find_last_mapping_index_before(&mappings, &marker, false, 0);
        assert_eq!(index, Some(3));
    });
}

#[test]
fn find_last_mapping_index_before_last_mapping_if_higher_than_all() {
    run_in_each_file_system(|_os| {
        let (_markers, mappings) = make_markers_mappings(&[10, 20, 30, 40, 50]);
        let marker = SegmentMarker::new(0, 60, 60);
        let index = find_last_mapping_index_before(&mappings, &marker, false, 0);
        assert_eq!(index, Some(4));
    });
}

#[test]
fn find_last_mapping_index_before_returns_none_if_lower_than_all() {
    run_in_each_file_system(|_os| {
        let (_markers, mappings) = make_markers_mappings(&[10, 20, 30, 40, 50]);
        let marker = SegmentMarker::new(0, 5, 5);
        let index = find_last_mapping_index_before(&mappings, &marker, false, 0);
        assert_eq!(index, None);
    });
}

#[test]
fn find_last_mapping_index_before_exact_match_inclusive_single() {
    run_in_each_file_system(|_os| {
        let (markers, mappings) = make_markers_mappings(&[10, 20, 30, 40, 50]);
        let index = find_last_mapping_index_before(&mappings, &markers[2], false, 0);
        assert_eq!(index, Some(2));
    });
}

#[test]
fn find_last_mapping_index_before_exact_match_inclusive_duplicates() {
    run_in_each_file_system(|_os| {
        let (markers, mappings) = make_markers_mappings(&[10, 20, 30, 30, 50]);
        let index = find_last_mapping_index_before(&mappings, &markers[2], false, 0);
        assert_eq!(index, Some(3));
    });
}

#[test]
fn find_last_mapping_index_before_exact_match_exclusive_single() {
    run_in_each_file_system(|_os| {
        let (markers, mappings) = make_markers_mappings(&[10, 20, 30, 40, 50]);
        let index = find_last_mapping_index_before(&mappings, &markers[2], true, 0);
        assert_eq!(index, Some(1));
    });
}

#[test]
fn find_last_mapping_index_before_exact_match_exclusive_duplicates() {
    run_in_each_file_system(|_os| {
        let (markers, mappings) = make_markers_mappings(&[10, 20, 30, 30, 50]);
        // Mirror both Angular's literal assertion (`exclusive = false` -> 3) and `exclusive = true` (-> 1).
        assert_eq!(
            find_last_mapping_index_before(&mappings, &markers[2], false, 0),
            Some(3)
        );
        assert_eq!(
            find_last_mapping_index_before(&mappings, &markers[2], true, 0),
            Some(1)
        );
    });
}

#[test]
fn find_last_mapping_index_before_with_lower_index_hint_not_exact_match() {
    run_in_each_file_system(|_os| {
        let (_markers, mappings) = make_markers_mappings(&[10, 20, 30, 40, 50]);
        let marker = SegmentMarker::new(0, 35, 35);
        let index = find_last_mapping_index_before(&mappings, &marker, false, 1);
        assert_eq!(index, Some(2));
    });
}

#[test]
fn find_last_mapping_index_before_with_lower_index_hint_single_exact_match_inclusive() {
    run_in_each_file_system(|_os| {
        let (_markers, mappings) = make_markers_mappings(&[10, 20, 30, 40, 50]);
        let marker = SegmentMarker::new(0, 30, 30);
        let index = find_last_mapping_index_before(&mappings, &marker, false, 2);
        assert_eq!(index, Some(2));
    });
}

#[test]
fn find_last_mapping_index_before_with_lower_index_hint_multiple_exact_matches_inclusive() {
    run_in_each_file_system(|_os| {
        let (_markers, mappings) = make_markers_mappings(&[10, 20, 30, 30, 50]);
        let marker = SegmentMarker::new(0, 30, 30);
        let index = find_last_mapping_index_before(&mappings, &marker, false, 3);
        assert_eq!(index, Some(3));
    });
}

#[test]
fn find_last_mapping_index_before_with_lower_index_hint_lower_than_hint_returns_none() {
    run_in_each_file_system(|_os| {
        let (_markers, mappings) = make_markers_mappings(&[10, 20, 30, 40, 50]);
        let marker = SegmentMarker::new(0, 25, 25);
        let index = find_last_mapping_index_before(&mappings, &marker, false, 2);
        assert_eq!(index, None);
    });
}

#[test]
fn find_last_mapping_index_before_with_lower_index_hint_equal_to_hint_and_exclusive_returns_none() {
    run_in_each_file_system(|_os| {
        let (_markers, mappings) = make_markers_mappings(&[10, 20, 30, 40, 50]);
        let marker = SegmentMarker::new(0, 30, 30);
        let index = find_last_mapping_index_before(&mappings, &marker, true, 2);
        assert_eq!(index, None);
    });
}

// ============================================================================
// describe('ensureOriginalSegmentLinks')
// ============================================================================

#[test]
fn ensure_original_segment_links_should_add_next_properties_pointing_to_next_segment_in_same_source_file()
 {
    run_in_each_file_system(|_os| {
        let source_a = SourceFile::new(
            absolute_from("/foo/src/a.js"),
            "abcdefg",
            None,
            Vec::new(),
        );
        let source_b = SourceFile::new(
            absolute_from("/foo/src/b.js"),
            "1234567",
            None,
            Vec::new(),
        );
        let raw_source_map = RawSourceMap {
            mappings: encode_vlq_mappings(&[vec![
                seg(0, 0, 0, 0),
                seg(2, 1, 0, 3),
                seg(4, 0, 0, 2),
                seg(5, 1, 0, 5),
                seg(6, 1, 0, 2),
            ]]),
            names: Vec::new(),
            sources: vec!["a.js".to_owned(), "b.js".to_owned()],
            version: 3,
            ..RawSourceMap::default()
        };
        let mut mappings = parse_mappings(
            Some(&raw_source_map),
            &[Some(source_a), Some(source_b)],
            &[0, 8],
        );
        ensure_original_segment_links(&mut mappings);
        assert_eq!(
            mappings[0].original_segment.next.as_deref(),
            Some(&mappings[2].original_segment)
        );
        assert_eq!(
            mappings[1].original_segment.next.as_deref(),
            Some(&mappings[3].original_segment)
        );
        assert!(mappings[2].original_segment.next.is_none());
        assert!(mappings[3].original_segment.next.is_none());
        assert_eq!(
            mappings[4].original_segment.next.as_deref(),
            Some(&mappings[1].original_segment)
        );
    });
}

// ============================================================================
// describe('SourceFile') -> describe('flattenedMappings')
// ============================================================================

#[test]
fn source_file_flattened_mappings_should_be_empty_for_source_files_with_no_source_map() {
    run_in_each_file_system(|_os| {
        let source_file = SourceFile::new(
            absolute_from("/foo/src/index.js"),
            "index contents",
            None,
            Vec::new(),
        );
        assert_eq!(source_file.flattened_mappings, Vec::new());
    });
}

#[test]
fn source_file_flattened_mappings_should_be_empty_for_source_files_with_no_source_map_mappings() {
    run_in_each_file_system(|_os| {
        let raw_source_map = SourceMapInfo {
            map: RawSourceMap {
                mappings: String::new(),
                names: Vec::new(),
                sources: Vec::new(),
                version: 3,
                ..RawSourceMap::default()
            },
            map_path: None,
            origin: ContentOrigin::Provided,
        };
        let source_file = SourceFile::new(
            absolute_from("/foo/src/index.js"),
            "index contents",
            Some(raw_source_map),
            Vec::new(),
        );
        assert_eq!(source_file.flattened_mappings, Vec::new());
    });
}

#[test]
fn source_file_flattened_mappings_should_be_same_as_non_flat_if_only_one_level_of_source_map() {
    run_in_each_file_system(|_os| {
        let raw_source_map = SourceMapInfo {
            map_path: None,
            map: RawSourceMap {
                mappings: encode_vlq_mappings(&[vec![seg(0, 0, 0, 0), seg(6, 0, 0, 3)]]),
                names: Vec::new(),
                sources: vec!["a.js".to_owned()],
                version: 3,
                ..RawSourceMap::default()
            },
            origin: ContentOrigin::Provided,
        };
        let original_source = SourceFile::new(
            absolute_from("/foo/src/a.js"),
            "abcdefg",
            None,
            Vec::new(),
        );
        let expected = parse_mappings(
            Some(&raw_source_map.map),
            &[Some(Arc::clone(&original_source))],
            &[0, 11],
        );
        let source_file = SourceFile::new(
            absolute_from("/foo/src/index.js"),
            "abc123defg",
            Some(raw_source_map),
            vec![Some(original_source)],
        );
        assert_eq!(
            remove_original_segment_links(&source_file.flattened_mappings),
            expected
        );
    });
}

#[test]
fn source_file_flattened_mappings_should_merge_mappings_from_flattened_original_source_files() {
    run_in_each_file_system(|_os| {
        let c_source = SourceFile::new(
            absolute_from("/foo/src/c.js"),
            "bcd123",
            None,
            Vec::new(),
        );
        let d_source = SourceFile::new(absolute_from("/foo/src/d.js"), "aef", None, Vec::new());

        let b_source_map = SourceMapInfo {
            map_path: None,
            map: RawSourceMap {
                mappings: encode_vlq_mappings(&[vec![
                    seg(0, 1, 0, 0),
                    seg(1, 0, 0, 0),
                    seg(4, 1, 0, 1),
                ]]),
                names: Vec::new(),
                sources: vec!["c.js".to_owned(), "d.js".to_owned()],
                version: 3,
                ..RawSourceMap::default()
            },
            origin: ContentOrigin::Provided,
        };
        let b_source = SourceFile::new(
            absolute_from("/foo/src/b.js"),
            "abcdef",
            Some(b_source_map),
            vec![Some(Arc::clone(&c_source)), Some(Arc::clone(&d_source))],
        );

        let a_source_map = SourceMapInfo {
            map_path: None,
            map: RawSourceMap {
                mappings: encode_vlq_mappings(&[vec![
                    seg(0, 0, 0, 0),
                    seg(2, 0, 0, 3),
                    seg(4, 0, 0, 2),
                    seg(5, 0, 0, 5),
                ]]),
                names: Vec::new(),
                sources: vec!["b.js".to_owned()],
                version: 3,
                ..RawSourceMap::default()
            },
            origin: ContentOrigin::Provided,
        };
        let a_source = SourceFile::new(
            absolute_from("/foo/src/a.js"),
            "abdecf",
            Some(a_source_map),
            vec![Some(b_source)],
        );

        assert_eq!(
            remove_original_segment_links(&a_source.flattened_mappings),
            vec![
                Mapping {
                    generated_segment: SegmentMarker::new(0, 0, 0),
                    original_source: Arc::clone(&d_source),
                    original_segment: SegmentMarker::new(0, 0, 0),
                    name: None,
                },
                Mapping {
                    generated_segment: SegmentMarker::new(0, 1, 1),
                    original_source: Arc::clone(&c_source),
                    original_segment: SegmentMarker::new(0, 0, 0),
                    name: None,
                },
                Mapping {
                    generated_segment: SegmentMarker::new(0, 2, 2),
                    original_source: Arc::clone(&c_source),
                    original_segment: SegmentMarker::new(0, 2, 2),
                    name: None,
                },
                Mapping {
                    generated_segment: SegmentMarker::new(0, 3, 3),
                    original_source: Arc::clone(&d_source),
                    original_segment: SegmentMarker::new(0, 1, 1),
                    name: None,
                },
                Mapping {
                    generated_segment: SegmentMarker::new(0, 4, 4),
                    original_source: Arc::clone(&c_source),
                    original_segment: SegmentMarker::new(0, 1, 1),
                    name: None,
                },
                Mapping {
                    generated_segment: SegmentMarker::new(0, 5, 5),
                    original_source: Arc::clone(&d_source),
                    original_segment: SegmentMarker::new(0, 2, 2),
                    name: None,
                },
            ]
        );
    });
}

#[test]
fn source_file_flattened_mappings_should_ignore_mappings_to_missing_source_files() {
    run_in_each_file_system(|_os| {
        let b_source_map = SourceMapInfo {
            map_path: None,
            map: RawSourceMap {
                mappings: encode_vlq_mappings(&[vec![
                    seg(1, 0, 0, 0),
                    seg(4, 0, 0, 3),
                    seg(4, 0, 0, 6),
                    seg(5, 0, 0, 7),
                ]]),
                names: Vec::new(),
                sources: vec!["c.js".to_owned()],
                version: 3,
                ..RawSourceMap::default()
            },
            origin: ContentOrigin::Provided,
        };
        let b_source = SourceFile::new(
            absolute_from("/foo/src/b.js"),
            "abcdef",
            Some(b_source_map),
            vec![None],
        );
        let a_source_map = SourceMapInfo {
            map_path: None,
            map: RawSourceMap {
                mappings: encode_vlq_mappings(&[vec![
                    seg(0, 0, 0, 0),
                    seg(2, 0, 0, 3),
                    seg(4, 0, 0, 2),
                    seg(5, 0, 0, 5),
                ]]),
                names: Vec::new(),
                sources: vec!["b.js".to_owned()],
                version: 3,
                ..RawSourceMap::default()
            },
            origin: ContentOrigin::Provided,
        };
        let expected = parse_mappings(
            Some(&a_source_map.map),
            &[Some(Arc::clone(&b_source))],
            &[0, 7],
        );
        let a_source = SourceFile::new(
            absolute_from("/foo/src/a.js"),
            "abdecf",
            Some(a_source_map),
            vec![Some(b_source)],
        );

        assert_eq!(
            remove_original_segment_links(&a_source.flattened_mappings),
            expected
        );
    });
}

// ============================================================================
// describe('SourceFile') -> describe('renderFlattenedSourceMap()')
// ============================================================================

#[test]
fn render_flattened_source_map_should_convert_flattened_mappings_into_raw_source_map_object() {
    run_in_each_file_system(|_os| {
        let fs = get_file_system();
        let c_source = SourceFile::new(
            absolute_from("/foo/src/c.js"),
            "bcd123e",
            None,
            Vec::new(),
        );
        let b_to_c_source_map = SourceMapInfo {
            map_path: None,
            map: RawSourceMap {
                mappings: encode_vlq_mappings(&[vec![
                    seg(1, 0, 0, 0),
                    seg(4, 0, 0, 3),
                    seg(4, 0, 0, 6),
                    seg(5, 0, 0, 7),
                ]]),
                names: Vec::new(),
                sources: vec!["c.js".to_owned()],
                version: 3,
                ..RawSourceMap::default()
            },
            origin: ContentOrigin::Provided,
        };
        let b_source = SourceFile::new(
            absolute_from("/foo/src/b.js"),
            "abcdef",
            Some(b_to_c_source_map),
            vec![Some(c_source)],
        );
        let a_to_b_source_map = SourceMapInfo {
            map_path: None,
            map: RawSourceMap {
                mappings: encode_vlq_mappings(&[vec![
                    seg(0, 0, 0, 0),
                    seg(2, 0, 0, 3),
                    seg(4, 0, 0, 2),
                    seg(5, 0, 0, 5),
                ]]),
                names: Vec::new(),
                sources: vec!["b.js".to_owned()],
                version: 3,
                ..RawSourceMap::default()
            },
            origin: ContentOrigin::Provided,
        };
        let a_source = SourceFile::new(
            absolute_from("/foo/src/a.js"),
            "abdecf",
            Some(a_to_b_source_map),
            vec![Some(b_source)],
        );

        let a_to_c_source_map = a_source.render_flattened_source_map(&*fs);
        assert_eq!(a_to_c_source_map.version, 3);
        assert_eq!(a_to_c_source_map.file.as_deref(), Some("a.js"));
        assert_eq!(a_to_c_source_map.names, Vec::<String>::new());
        assert_eq!(a_to_c_source_map.source_root, None);
        assert_eq!(a_to_c_source_map.sources, vec!["c.js".to_owned()]);
        assert_eq!(
            a_to_c_source_map.sources_content,
            Some(vec![Some("bcd123e".to_owned())])
        );
        assert_eq!(
            a_to_c_source_map.mappings,
            encode_vlq_mappings(&[vec![
                seg(1, 0, 0, 0),
                seg(2, 0, 0, 2),
                seg(3, 0, 0, 3),
                seg(3, 0, 0, 6),
                seg(4, 0, 0, 1),
                seg(5, 0, 0, 7),
            ]])
        );
    });
}

#[test]
fn render_flattened_source_map_should_handle_mappings_from_lines_outside_actual_content_lines() {
    run_in_each_file_system(|_os| {
        let fs = get_file_system();
        let b_source = SourceFile::new(
            absolute_from("/foo/src/b.js"),
            "abcdef",
            None,
            Vec::new(),
        );
        let expected_mappings = encode_vlq_mappings(&[
            vec![
                seg(0, 0, 0, 0),
                seg(2, 0, 0, 3),
                seg(4, 0, 0, 2),
                seg(5, 0, 0, 5),
            ],
            vec![
                seg(0, 0, 0, 0), // Extra mapping from a non-existent line
            ],
        ]);
        let a_to_b_source_map = SourceMapInfo {
            map_path: None,
            map: RawSourceMap {
                mappings: expected_mappings.clone(),
                names: Vec::new(),
                sources: vec!["b.js".to_owned()],
                version: 3,
                ..RawSourceMap::default()
            },
            origin: ContentOrigin::Provided,
        };
        let a_source = SourceFile::new(
            absolute_from("/foo/src/a.js"),
            "abdecf",
            Some(a_to_b_source_map),
            vec![Some(b_source)],
        );

        let a_to_c_source_map = a_source.render_flattened_source_map(&*fs);
        assert_eq!(a_to_c_source_map.version, 3);
        assert_eq!(a_to_c_source_map.file.as_deref(), Some("a.js"));
        assert_eq!(a_to_c_source_map.names, Vec::<String>::new());
        assert_eq!(a_to_c_source_map.source_root, None);
        assert_eq!(a_to_c_source_map.sources, vec!["b.js".to_owned()]);
        assert_eq!(
            a_to_c_source_map.sources_content,
            Some(vec![Some("abcdef".to_owned())])
        );
        assert_eq!(a_to_c_source_map.mappings, expected_mappings);
    });
}

#[test]
fn render_flattened_source_map_should_consolidate_source_files_with_the_same_relative_path() {
    run_in_each_file_system(|_os| {
        let fs = get_file_system();
        let c_source_1 = SourceFile::new(
            absolute_from("/foo/src/lib/c.js"),
            "bcd123e",
            None,
            Vec::new(),
        );
        let c_source_2 = SourceFile::new(
            absolute_from("/foo/src/lib/c.js"),
            "bcd123e",
            None,
            Vec::new(),
        );

        let b_to_c_source_map = SourceMapInfo {
            map_path: None,
            map: RawSourceMap {
                mappings: encode_vlq_mappings(&[vec![
                    seg(1, 0, 0, 0),
                    seg(4, 0, 0, 3),
                    seg(4, 0, 0, 6),
                    seg(5, 0, 0, 7),
                ]]),
                names: Vec::new(),
                sources: vec!["c.js".to_owned()],
                version: 3,
                ..RawSourceMap::default()
            },
            origin: ContentOrigin::Provided,
        };
        let b_source = SourceFile::new(
            absolute_from("/foo/src/lib/b.js"),
            "abcdef",
            Some(b_to_c_source_map),
            vec![Some(c_source_1)],
        );

        let a_to_bc_source_map = SourceMapInfo {
            map_path: None,
            map: RawSourceMap {
                mappings: encode_vlq_mappings(&[vec![
                    seg(0, 0, 0, 0),
                    seg(2, 0, 0, 3),
                    seg(4, 0, 0, 2),
                    seg(5, 0, 0, 5),
                    seg(6, 1, 0, 3),
                ]]),
                names: Vec::new(),
                sources: vec!["lib/b.js".to_owned(), "lib/c.js".to_owned()],
                version: 3,
                ..RawSourceMap::default()
            },
            origin: ContentOrigin::Provided,
        };
        let a_source = SourceFile::new(
            absolute_from("/foo/src/a.js"),
            "abdecf123",
            Some(a_to_bc_source_map),
            vec![Some(b_source), Some(c_source_2)],
        );

        let a_to_c_source_map = a_source.render_flattened_source_map(&*fs);
        assert_eq!(a_to_c_source_map.version, 3);
        assert_eq!(a_to_c_source_map.file.as_deref(), Some("a.js"));
        assert_eq!(a_to_c_source_map.names, Vec::<String>::new());
        assert_eq!(a_to_c_source_map.source_root, None);
        assert_eq!(a_to_c_source_map.sources, vec!["lib/c.js".to_owned()]);
        assert_eq!(
            a_to_c_source_map.sources_content,
            Some(vec![Some("bcd123e".to_owned())])
        );
        assert_eq!(
            a_to_c_source_map.mappings,
            encode_vlq_mappings(&[vec![
                seg(1, 0, 0, 0),
                seg(2, 0, 0, 2),
                seg(3, 0, 0, 3),
                seg(3, 0, 0, 6),
                seg(4, 0, 0, 1),
                seg(5, 0, 0, 7),
                seg(6, 0, 0, 3),
            ]])
        );
    });
}

// ============================================================================
// describe('SourceFile') -> describe('getOriginalLocation()')
// ============================================================================

#[test]
fn get_original_location_should_return_null_for_source_files_with_no_flattened_mappings() {
    run_in_each_file_system(|_os| {
        let source_file = SourceFile::new(
            absolute_from("/foo/src/index.js"),
            "index contents",
            None,
            Vec::new(),
        );
        assert_eq!(source_file.get_original_location(1, 1), None);
    });
}

#[test]
fn get_original_location_should_return_offset_locations_in_multiple_flattened_original_source_files()
 {
    run_in_each_file_system(|_os| {
        let c_source = SourceFile::new(
            absolute_from("/foo/src/c.js"),
            "bcd123",
            None,
            Vec::new(),
        );
        let d_source = SourceFile::new(absolute_from("/foo/src/d.js"), "aef", None, Vec::new());

        let b_source_map = SourceMapInfo {
            map_path: None,
            map: RawSourceMap {
                mappings: encode_vlq_mappings(&[vec![
                    seg(0, 1, 0, 0), // "a" is in d.js [source 1]
                    seg(1, 0, 0, 0), // "bcd" are in c.js [source 0]
                    seg(4, 1, 0, 1), // "ef" are in d.js [source 1]
                ]]),
                names: Vec::new(),
                sources: vec!["c.js".to_owned(), "d.js".to_owned()],
                version: 3,
                ..RawSourceMap::default()
            },
            origin: ContentOrigin::Provided,
        };
        let b_source = SourceFile::new(
            absolute_from("/foo/src/b.js"),
            "abcdef",
            Some(b_source_map),
            vec![Some(Arc::clone(&c_source)), Some(Arc::clone(&d_source))],
        );

        let a_source_map = SourceMapInfo {
            map_path: None,
            map: RawSourceMap {
                mappings: encode_vlq_mappings(&[
                    vec![
                        seg(0, 0, 0, 0),
                        seg(2, 0, 0, 3), // "c" is missing from first line
                    ],
                    vec![
                        seg(4, 0, 0, 2), // second line has new indentation, and starts with "c"
                        seg(5, 0, 0, 5), // "f" is here
                    ],
                ]),
                names: Vec::new(),
                sources: vec!["b.js".to_owned()],
                version: 3,
                ..RawSourceMap::default()
            },
            origin: ContentOrigin::Provided,
        };
        let a_source = SourceFile::new(
            absolute_from("/foo/src/a.js"),
            "abde\n    cf",
            Some(a_source_map),
            vec![Some(b_source)],
        );

        // Line 0
        assert_eq!(
            a_source.get_original_location(0, 0),
            Some(OriginalLocation {
                file: d_source.source_path.clone(),
                line: 0,
                column: 0,
            })
        );
        assert_eq!(
            a_source.get_original_location(0, 1),
            Some(OriginalLocation {
                file: c_source.source_path.clone(),
                line: 0,
                column: 0,
            })
        );
        assert_eq!(
            a_source.get_original_location(0, 2),
            Some(OriginalLocation {
                file: c_source.source_path.clone(),
                line: 0,
                column: 2,
            })
        );
        assert_eq!(
            a_source.get_original_location(0, 3),
            Some(OriginalLocation {
                file: d_source.source_path.clone(),
                line: 0,
                column: 1,
            })
        );
        assert_eq!(
            a_source.get_original_location(0, 4),
            Some(OriginalLocation {
                file: d_source.source_path.clone(),
                line: 0,
                column: 2,
            })
        );

        // Line 1
        assert_eq!(
            a_source.get_original_location(1, 0),
            Some(OriginalLocation {
                file: d_source.source_path.clone(),
                line: 0,
                column: 3,
            })
        );
        assert_eq!(
            a_source.get_original_location(1, 1),
            Some(OriginalLocation {
                file: d_source.source_path.clone(),
                line: 0,
                column: 4,
            })
        );
        assert_eq!(
            a_source.get_original_location(1, 2),
            Some(OriginalLocation {
                file: d_source.source_path.clone(),
                line: 0,
                column: 5,
            })
        );
        assert_eq!(
            a_source.get_original_location(1, 3),
            Some(OriginalLocation {
                file: d_source.source_path.clone(),
                line: 0,
                column: 6,
            })
        );
        assert_eq!(
            a_source.get_original_location(1, 4),
            Some(OriginalLocation {
                file: c_source.source_path.clone(),
                line: 0,
                column: 1,
            })
        );
        assert_eq!(
            a_source.get_original_location(1, 5),
            Some(OriginalLocation {
                file: d_source.source_path.clone(),
                line: 0,
                column: 2,
            })
        );
        assert_eq!(
            a_source.get_original_location(1, 6),
            Some(OriginalLocation {
                file: d_source.source_path.clone(),
                line: 0,
                column: 3,
            })
        );
    });
}

#[test]
fn get_original_location_should_return_offset_locations_across_multiple_lines() {
    run_in_each_file_system(|_os| {
        let original_source = SourceFile::new(
            absolute_from("/foo/src/original.js"),
            "abcdef\nghijk\nlmnop",
            None,
            Vec::new(),
        );
        let generated_source_map = SourceMapInfo {
            map_path: None,
            map: RawSourceMap {
                mappings: encode_vlq_mappings(&[
                    vec![
                        seg(0, 0, 0, 0), // "ABC" [0,0] => [0,0]
                    ],
                    vec![
                        seg(0, 0, 1, 0), // "GHIJ" [1, 0] => [1,0]
                        seg(4, 0, 0, 3), // "DEF" [1, 4] => [0,3]
                        seg(7, 0, 1, 4), // "K" [1, 7] => [1,4]
                    ],
                    vec![
                        seg(0, 0, 2, 0), // "LMNOP" [2,0] => [2,0]
                    ],
                ]),
                names: Vec::new(),
                sources: vec!["original.js".to_owned()],
                version: 3,
                ..RawSourceMap::default()
            },
            origin: ContentOrigin::Provided,
        };
        let generated_source = SourceFile::new(
            absolute_from("/foo/src/generated.js"),
            "ABC\nGHIJDEFK\nLMNOP",
            Some(generated_source_map),
            vec![Some(Arc::clone(&original_source))],
        );

        let loc = |line: usize, column: usize| -> Option<OriginalLocation> {
            Some(OriginalLocation {
                file: original_source.source_path.clone(),
                line,
                column,
            })
        };

        // Line 0
        assert_eq!(generated_source.get_original_location(0, 0), loc(0, 0));
        assert_eq!(generated_source.get_original_location(0, 1), loc(0, 1));
        assert_eq!(generated_source.get_original_location(0, 2), loc(0, 2));
        assert_eq!(generated_source.get_original_location(0, 3), loc(0, 3));

        // Line 1
        assert_eq!(generated_source.get_original_location(1, 0), loc(1, 0));
        assert_eq!(generated_source.get_original_location(1, 1), loc(1, 1));
        assert_eq!(generated_source.get_original_location(1, 2), loc(1, 2));
        assert_eq!(generated_source.get_original_location(1, 3), loc(1, 3));
        assert_eq!(generated_source.get_original_location(1, 4), loc(0, 3));
        assert_eq!(generated_source.get_original_location(1, 5), loc(0, 4));
        assert_eq!(generated_source.get_original_location(1, 6), loc(0, 5));
        assert_eq!(generated_source.get_original_location(1, 7), loc(1, 4));
        assert_eq!(generated_source.get_original_location(1, 8), loc(1, 5));

        // Line 2
        assert_eq!(generated_source.get_original_location(2, 0), loc(2, 0));
        assert_eq!(generated_source.get_original_location(2, 1), loc(2, 1));
        assert_eq!(generated_source.get_original_location(2, 2), loc(2, 2));
        assert_eq!(generated_source.get_original_location(2, 3), loc(2, 3));
        assert_eq!(generated_source.get_original_location(2, 4), loc(2, 4));
        assert_eq!(generated_source.get_original_location(2, 5), loc(2, 5));
    });
}

// ============================================================================
// describe('computeStartOfLinePositions()')
// ============================================================================

#[test]
fn compute_start_of_line_positions_should_compute_cumulative_length_of_each_line() {
    run_in_each_file_system(|_os| {
        assert_eq!(compute_start_of_line_positions(""), vec![0]);
        assert_eq!(compute_start_of_line_positions("abc"), vec![0]);
        assert_eq!(compute_start_of_line_positions("\n"), vec![0, 1]);
        assert_eq!(compute_start_of_line_positions("\n\n"), vec![0, 1, 2]);
        assert_eq!(compute_start_of_line_positions("abc\n"), vec![0, 4]);
        assert_eq!(compute_start_of_line_positions("\nabc"), vec![0, 1]);
        assert_eq!(compute_start_of_line_positions("abc\ndefg"), vec![0, 4]);
        assert_eq!(compute_start_of_line_positions("abc\r\n"), vec![0, 5]);
        assert_eq!(compute_start_of_line_positions("abc\r\ndefg"), vec![0, 5]);
        assert_eq!(
            compute_start_of_line_positions("abc\u{1F680}\ndef🚀\r\n"),
            vec![0, 6, 13]
        );
    });
}
