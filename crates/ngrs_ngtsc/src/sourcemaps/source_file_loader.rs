//! Recursive loader for source files, inline/external/implied source maps, URL scheme mappings,
//! and circular dependency protection.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/sourcemaps/src/source_file_loader.ts`.

use std::cell::RefCell;
use std::sync::Arc;

use indexmap::IndexMap;
use rustc_hash::FxHashMap;

use super::content_origin::ContentOrigin;
use super::raw_source_map::{
    MapAndPath, RawSourceMap, SourceMapInfo, parse_external_source_map_comment,
    parse_inline_source_map_comment,
};
use super::source_file::SourceFile;
use crate::file_system::{AbsoluteFsPath, ReadonlyFileSystem};
use crate::logging::Logger;

/// Recursively loads a [`SourceFile`], its inline/external/implied source map, and any upstream
/// source files referenced in `sources` / `sourcesContent`.
///
/// Mirrors `SourceFileLoader` in
/// `@angular/compiler-cli/src/ngtsc/sourcemaps/src/source_file_loader.ts`.
pub struct SourceFileLoader {
    fs: Arc<dyn ReadonlyFileSystem>,
    logger: Arc<dyn Logger>,
    scheme_map: IndexMap<String, AbsoluteFsPath>,
    current_paths: RefCell<Vec<AbsoluteFsPath>>,
    raw_map_json_cache: RefCell<FxHashMap<AbsoluteFsPath, String>>,
}

impl SourceFileLoader {
    /// Creates a new [`SourceFileLoader`] with `scheme_map` keys normalized to lowercase.
    pub fn new(
        fs: Arc<dyn ReadonlyFileSystem>,
        logger: Arc<dyn Logger>,
        scheme_map: IndexMap<String, AbsoluteFsPath>,
    ) -> Self {
        let normalized_schemes = scheme_map
            .into_iter()
            .map(|(k, v)| (k.to_ascii_lowercase(), v))
            .collect();
        Self {
            fs,
            logger,
            scheme_map: normalized_schemes,
            current_paths: RefCell::new(Vec::new()),
            raw_map_json_cache: RefCell::new(FxHashMap::default()),
        }
    }

    /// Attempts to read an external `//# sourceMappingURL=<file>` or implied `<source_path>.map`
    /// JSON payload from disk (using the per-loader in-memory cache), returning `(map_path, json)`
    /// when present and no inline `data:` source map comment is used.
    pub fn try_load_external_or_implied_map_json(
        &self,
        source_path: &AbsoluteFsPath,
        source_contents: &str,
    ) -> Option<(AbsoluteFsPath, String)> {
        if !self.scheme_map.is_empty() {
            return None;
        }
        let last_line = get_last_non_empty_line(source_contents);
        if matches!(parse_inline_source_map_comment(last_line), Ok(Some(_)) | Err(_)) {
            return None;
        }
        if let Some(file_name) = parse_external_source_map_comment(last_line) {
            let dir = self.fs.dirname_str(source_path.as_str());
            let external_map_path = self.fs.resolve(&[&dir, file_name]);
            let json = self.read_cached_map_json(&external_map_path).ok()?;
            return Some((external_map_path, json));
        }
        let implied_map_str = format!("{source_path}.map");
        let implied_map_path = self.fs.resolve(&[&implied_map_str]);
        if self.fs.exists(&implied_map_path) {
            let json = self.read_cached_map_json(&implied_map_path).ok()?;
            return Some((implied_map_path, json));
        }
        None
    }

    fn read_cached_map_json(&self, map_path: &AbsoluteFsPath) -> Result<String, String> {
        if let Some(cached) = self.raw_map_json_cache.borrow().get(map_path) {
            return Ok(cached.clone());
        }
        let json = self.fs.read_file(map_path).map_err(|e| e.to_string())?;
        self.raw_map_json_cache
            .borrow_mut()
            .insert(map_path.clone(), json.clone());
        Ok(json)
    }

    /// Loads `source_path` with optional pre-loaded `contents` and optional pre-loaded `map_and_path`,
    /// recursively loading and flattening any upstream source maps.
    ///
    /// Mirrors all overloads of `SourceFileLoader.loadSourceFile`.
    pub fn load_source_file(
        &self,
        source_path: &AbsoluteFsPath,
        contents: Option<String>,
        map_and_path: Option<MapAndPath>,
    ) -> Option<Arc<SourceFile>> {
        let contents_origin = if contents.is_some() {
            ContentOrigin::Provided
        } else {
            ContentOrigin::FileSystem
        };
        let source_map_info = map_and_path.map(|mp| SourceMapInfo {
            map_path: mp.map_path,
            map: mp.map,
            origin: ContentOrigin::Provided,
        });
        self.load_source_file_internal(source_path, contents, contents_origin, source_map_info)
    }

    /// Convenience helper loading `source_path` directly from disk.
    pub fn load_source_file_from_disk(
        &self,
        source_path: &AbsoluteFsPath,
    ) -> Option<Arc<SourceFile>> {
        self.load_source_file(source_path, None, None)
    }

    /// Convenience helper loading `source_path` with provided in-memory `contents`.
    pub fn load_source_file_with_contents(
        &self,
        source_path: &AbsoluteFsPath,
        contents: impl Into<String>,
    ) -> Option<Arc<SourceFile>> {
        self.load_source_file(source_path, Some(contents.into()), None)
    }

    fn load_source_file_internal(
        &self,
        source_path: &AbsoluteFsPath,
        contents: Option<String>,
        source_origin: ContentOrigin,
        source_map_info: Option<SourceMapInfo>,
    ) -> Option<Arc<SourceFile>> {
        let previous_paths = self.current_paths.borrow().clone();
        let result = self.load_source_file_try(
            source_path,
            contents,
            source_origin,
            source_map_info,
        );
        *self.current_paths.borrow_mut() = previous_paths;

        match result {
            Ok(sf) => sf,
            Err(err_msg) => {
                self.logger.warn(&[&format!(
                    "Unable to fully load {source_path} for source-map flattening: {err_msg}"
                )]);
                None
            }
        }
    }

    fn load_source_file_try(
        &self,
        source_path: &AbsoluteFsPath,
        contents: Option<String>,
        source_origin: ContentOrigin,
        mut source_map_info: Option<SourceMapInfo>,
    ) -> Result<Option<Arc<SourceFile>>, String> {
        let resolved_contents = if let Some(c) = contents {
            c
        } else {
            if !self.fs.exists(source_path) {
                return Ok(None);
            }
            self.read_source_file(source_path)?
        };

        if source_map_info.is_none() {
            source_map_info = self.load_source_map(source_path, &resolved_contents, source_origin)?;
        }

        let sources = match &source_map_info {
            Some(info) => {
                let base_path = info.map_path.as_ref().unwrap_or(source_path);
                self.process_sources(base_path, info)
            }
            None => Vec::new(),
        };

        Ok(Some(SourceFile::new(
            source_path.clone(),
            resolved_contents,
            source_map_info,
            sources,
        )))
    }

    fn load_source_map(
        &self,
        source_path: &AbsoluteFsPath,
        source_contents: &str,
        source_origin: ContentOrigin,
    ) -> Result<Option<SourceMapInfo>, String> {
        let last_line = get_last_non_empty_line(source_contents);

        if let Some(inline_map) = parse_inline_source_map_comment(last_line)
            .map_err(|e| e.to_string())?
        {
            return Ok(Some(SourceMapInfo {
                map: inline_map,
                map_path: None,
                origin: ContentOrigin::Inline,
            }));
        }

        if source_origin == ContentOrigin::Inline {
            return Ok(None);
        }

        if let Some(file_name) = parse_external_source_map_comment(last_line) {
            let dir = self.fs.dirname_str(source_path.as_str());
            let external_map_path = self.fs.resolve(&[&dir, file_name]);
            match self.read_raw_source_map(&external_map_path) {
                Ok(map) => {
                    return Ok(Some(SourceMapInfo {
                        map,
                        map_path: Some(external_map_path),
                        origin: ContentOrigin::FileSystem,
                    }));
                }
                Err(err_msg) => {
                    self.logger.warn(&[&format!(
                        "Unable to fully load {source_path} for source-map flattening: {err_msg}"
                    )]);
                    return Ok(None);
                }
            }
        }

        let implied_map_str = format!("{source_path}.map");
        let implied_map_path = self.fs.resolve(&[&implied_map_str]);
        if self.fs.exists(&implied_map_path) {
            let map = self.read_raw_source_map(&implied_map_path)?;
            return Ok(Some(SourceMapInfo {
                map,
                map_path: Some(implied_map_path),
                origin: ContentOrigin::FileSystem,
            }));
        }

        Ok(None)
    }

    fn process_sources(
        &self,
        base_path: &AbsoluteFsPath,
        info: &SourceMapInfo,
    ) -> Vec<Option<Arc<SourceFile>>> {
        let base_dir = self.fs.dirname_str(base_path.as_str());
        let replaced_root =
            self.replace_scheme_with_path(info.map.source_root.as_deref().unwrap_or(""));
        let source_root = self.fs.resolve(&[&base_dir, &replaced_root]);

        info.map
            .sources
            .iter()
            .enumerate()
            .map(|(index, source)| {
                let replaced_source = self.replace_scheme_with_path(source);
                let path = self
                    .fs
                    .resolve(&[source_root.as_str(), &replaced_source]);
                let content = info
                    .map
                    .sources_content
                    .as_ref()
                    .and_then(|sc| sc.get(index))
                    .and_then(Clone::clone)
                    .filter(|s| !s.is_empty());

                let child_origin =
                    if content.is_some() && info.origin != ContentOrigin::Provided {
                        ContentOrigin::Inline
                    } else {
                        ContentOrigin::FileSystem
                    };

                self.load_source_file_internal(&path, content, child_origin, None)
            })
            .collect()
    }

    fn read_source_file(&self, source_path: &AbsoluteFsPath) -> Result<String, String> {
        self.track_path(source_path)?;
        self.fs
            .read_file(source_path)
            .map_err(|e| e.to_string())
    }

    fn read_raw_source_map(&self, map_path: &AbsoluteFsPath) -> Result<RawSourceMap, String> {
        self.track_path(map_path)?;
        let json = self.read_cached_map_json(map_path)?;
        RawSourceMap::from_json(&json).map_err(|e| e.to_string())
    }

    fn track_path(&self, path: &AbsoluteFsPath) -> Result<(), String> {
        let mut paths = self.current_paths.borrow_mut();
        if paths.contains(path) {
            let chain: Vec<&str> = paths.iter().map(AbsoluteFsPath::as_str).collect();
            return Err(format!(
                "Circular source file mapping dependency: {} -> {path}",
                chain.join(" -> ")
            ));
        }
        paths.push(path.clone());
        Ok(())
    }

    /// Replaces leading URL schemes (`^([a-z][a-z0-9.-]*):\/\/` case-insensitive) using
    /// `self.scheme_map`, or `""` if the scheme is not mapped.
    fn replace_scheme_with_path(&self, path: &str) -> String {
        if let Some((scheme, rest)) = match_leading_scheme(path) {
            let replacement = self
                .scheme_map
                .get(&scheme.to_ascii_lowercase())
                .map_or("", AbsoluteFsPath::as_str);
            return format!("{replacement}{rest}");
        }
        path.to_owned()
    }
}

fn match_leading_scheme(path: &str) -> Option<(&str, &str)> {
    let colon_slash_slash = path.find("://")?;
    if colon_slash_slash == 0 {
        return None;
    }
    let scheme = &path[..colon_slash_slash];
    let bytes = scheme.as_bytes();
    if !bytes[0].is_ascii_alphabetic() {
        return None;
    }
    if !bytes[1..]
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || *b == b'.' || *b == b'-')
    {
        return None;
    }
    Some((scheme, &path[colon_slash_slash + 3..]))
}

fn get_last_non_empty_line(contents: &str) -> &str {
    let trimmed = contents.trim_end_matches(['\n', '\r']);
    if trimmed.is_empty() {
        return "";
    }
    match trimmed.rfind('\n') {
        Some(idx) => &trimmed[idx + 1..],
        None => trimmed,
    }
}
