//! In-memory overlay filesystem and URI / position utilities for `ngrs lsp`.

use std::collections::HashMap;
use std::sync::RwLock;

use tsrs_core::{compute_ecma_line_starts, position_to_line_and_byte_offset};

use crate::file_system::{
    AbsoluteFsPath, FileStats, FileSystem, FsResult, OsFileSystem, PathManipulation, PathSegment,
    ReadonlyFileSystem, RelativePath,
};

/// Wraps [`OsFileSystem`] with an in-memory map of unsaved open IDE buffers so `ngrs_ngtsc`
/// type-checks live edits immediately without requiring disk saves.
#[derive(Default)]
pub struct OverlayFileSystem {
    inner: OsFileSystem,
    overlays: RwLock<HashMap<String, String>>,
}

impl OverlayFileSystem {
    pub fn new() -> Self {
        Self {
            inner: OsFileSystem::new(),
            overlays: RwLock::new(HashMap::new()),
        }
    }

    pub fn set_overlay(&self, abs_path: &str, content: String) {
        let norm = normalize_key(abs_path);
        let canon = canonical_overlay_key(abs_path);
        if let Ok(mut map) = self.overlays.write() {
            if let Some(c) = canon
                && c != norm
            {
                map.insert(c, content.clone());
            }
            map.insert(norm, content);
        }
    }

    pub fn remove_overlay(&self, abs_path: &str) {
        let norm = normalize_key(abs_path);
        let canon = canonical_overlay_key(abs_path);
        if let Ok(mut map) = self.overlays.write() {
            map.remove(&norm);
            if let Some(c) = canon {
                map.remove(&c);
            }
        }
    }

    pub fn open_overlay_paths(&self) -> Vec<String> {
        self.overlays
            .read()
            .map(|map| map.keys().cloned().collect())
            .unwrap_or_default()
    }

    pub fn has_overlay(&self, abs_path: &str) -> bool {
        let norm = normalize_key(abs_path);
        if let Ok(map) = self.overlays.read() {
            if map.contains_key(&norm) {
                return true;
            }
            if let Some(c) = canonical_overlay_key(abs_path) {
                return map.contains_key(&c);
            }
        }
        false
    }

    pub fn get_text(&self, abs_path: &str) -> Option<String> {
        let norm = normalize_key(abs_path);
        if let Ok(map) = self.overlays.read() {
            if let Some(text) = map.get(&norm) {
                return Some(text.clone());
            }
            if let Some(c) = canonical_overlay_key(abs_path)
                && let Some(text) = map.get(&c)
            {
                return Some(text.clone());
            }
        }
        std::fs::read_to_string(abs_path).ok()
    }
}

fn strip_verbatim_prefix(s: &str) -> &str {
    if let Some(rest) = s.strip_prefix(r"\\?\").or_else(|| s.strip_prefix("//?/")) {
        let bytes = rest.as_bytes();
        if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
            return rest;
        }
    }
    s
}

pub fn canonical_overlay_key(abs_path: &str) -> Option<String> {
    std::fs::canonicalize(abs_path)
        .ok()
        .map(|p| normalize_key(&p.to_string_lossy()))
}

pub fn normalize_key(path: &str) -> String {
    strip_verbatim_prefix(path).replace('\\', "/")
}

impl PathManipulation for OverlayFileSystem {
    fn extname(&self, path: &str) -> String {
        self.inner.extname(path)
    }
    fn is_root(&self, path: &AbsoluteFsPath) -> bool {
        self.inner.is_root(path)
    }
    fn is_rooted(&self, path: &str) -> bool {
        self.inner.is_rooted(path)
    }
    fn dirname_str(&self, file: &str) -> String {
        self.inner.dirname_str(file)
    }
    fn join_str(&self, base_path: &str, paths: &[&str]) -> String {
        self.inner.join_str(base_path, paths)
    }
    fn relative_str(&self, from: &str, to: &str) -> RelativePath {
        self.inner.relative_str(from, to)
    }
    fn basename(&self, file_path: &str, extension: Option<&str>) -> PathSegment {
        self.inner.basename(file_path, extension)
    }
    fn normalize_str(&self, path: &str) -> String {
        self.inner.normalize_str(path)
    }
    fn resolve(&self, paths: &[&str]) -> AbsoluteFsPath {
        self.inner.resolve(paths)
    }
    fn pwd(&self) -> AbsoluteFsPath {
        self.inner.pwd()
    }
    fn chdir(&self, path: &AbsoluteFsPath) {
        self.inner.chdir(path)
    }
}

impl ReadonlyFileSystem for OverlayFileSystem {
    fn is_case_sensitive(&self) -> bool {
        self.inner.is_case_sensitive()
    }
    fn exists(&self, path: &AbsoluteFsPath) -> bool {
        let key = normalize_key(path.as_str());
        if let Ok(map) = self.overlays.read()
            && map.contains_key(&key)
        {
            return true;
        }
        self.inner.exists(path)
    }
    fn read_file(&self, path: &AbsoluteFsPath) -> FsResult<String> {
        let key = normalize_key(path.as_str());
        if let Ok(map) = self.overlays.read()
            && let Some(content) = map.get(&key)
        {
            return Ok(content.clone());
        }
        self.inner.read_file(path)
    }
    fn read_file_buffer(&self, path: &AbsoluteFsPath) -> FsResult<Vec<u8>> {
        let key = normalize_key(path.as_str());
        if let Ok(map) = self.overlays.read()
            && let Some(content) = map.get(&key)
        {
            return Ok(content.as_bytes().to_vec());
        }
        self.inner.read_file_buffer(path)
    }
    fn readdir(&self, path: &AbsoluteFsPath) -> FsResult<Vec<PathSegment>> {
        self.inner.readdir(path)
    }
    fn lstat(&self, path: &AbsoluteFsPath) -> FsResult<FileStats> {
        let key = normalize_key(path.as_str());
        if let Ok(map) = self.overlays.read()
            && map.contains_key(&key)
        {
            if let Ok(st) = self.inner.lstat(path) {
                return Ok(st);
            }
            return Ok(FileStats::file());
        }
        self.inner.lstat(path)
    }
    fn stat(&self, path: &AbsoluteFsPath) -> FsResult<FileStats> {
        let key = normalize_key(path.as_str());
        if let Ok(map) = self.overlays.read()
            && map.contains_key(&key)
        {
            if let Ok(st) = self.inner.stat(path) {
                return Ok(st);
            }
            return Ok(FileStats::file());
        }
        self.inner.stat(path)
    }
    fn realpath(&self, file_path: &AbsoluteFsPath) -> FsResult<AbsoluteFsPath> {
        self.inner.realpath(file_path)
    }
    fn get_default_lib_location(&self) -> AbsoluteFsPath {
        self.inner.get_default_lib_location()
    }
    fn get_accessible_entries_fast(&self, path: &AbsoluteFsPath) -> Option<tsrs_vfs::Entries> {
        self.inner.get_accessible_entries_fast(path)
    }
}

impl FileSystem for OverlayFileSystem {
    fn write_file(&self, path: &AbsoluteFsPath, data: &[u8], exclusive: bool) -> FsResult<()> {
        self.inner.write_file(path, data, exclusive)
    }
    fn remove_file(&self, path: &AbsoluteFsPath) -> FsResult<()> {
        self.inner.remove_file(path)
    }
    fn symlink(&self, target: &AbsoluteFsPath, path: &AbsoluteFsPath) -> FsResult<()> {
        self.inner.symlink(target, path)
    }
    fn copy_file(&self, from: &AbsoluteFsPath, to: &AbsoluteFsPath) -> FsResult<()> {
        self.inner.copy_file(from, to)
    }
    fn move_file(&self, from: &AbsoluteFsPath, to: &AbsoluteFsPath) -> FsResult<()> {
        self.inner.move_file(from, to)
    }
    fn ensure_dir(&self, path: &AbsoluteFsPath) -> FsResult<()> {
        self.inner.ensure_dir(path)
    }
    fn remove_deep(&self, path: &AbsoluteFsPath) -> FsResult<()> {
        self.inner.remove_deep(path)
    }
}

pub fn uri_to_fs_path(uri: &str) -> Option<String> {
    let stripped = uri.strip_prefix("file://")?;
    let decoded = percent_decode(stripped);
    #[cfg(windows)]
    {
        let clean = decoded.strip_prefix('/').unwrap_or(&decoded);
        return Some(clean.replace('/', "\\"));
    }
    #[cfg(not(windows))]
    {
        Some(decoded)
    }
}

pub fn fs_path_to_uri(path: &str) -> String {
    let norm = normalize_key(path);
    let mut encoded = String::with_capacity(norm.len() + 8);
    for (idx, b) in norm.bytes().enumerate() {
        // Preserve Windows drive colon `C:/...` unencoded at index 1 while encoding special URL bytes
        if idx == 1 && b == b':' {
            encoded.push(':');
            continue;
        }
        match b {
            b'%' => encoded.push_str("%25"),
            b' ' => encoded.push_str("%20"),
            b'#' => encoded.push_str("%23"),
            b'?' => encoded.push_str("%3F"),
            #[cfg(windows)]
            b'~' => encoded.push_str("%7E"),
            _ => encoded.push(b as char),
        }
    }
    if encoded.starts_with('/') {
        format!("file://{encoded}")
    } else {
        format!("file:///{encoded}")
    }
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Converts a 0-based `(line, character)` LSP position to a byte offset in `text`.
pub fn lsp_position_to_offset(text: &str, line: u32, character: u32) -> usize {
    let line_starts = compute_ecma_line_starts(text);
    let line_idx = (line as usize).min(line_starts.len().saturating_sub(1));
    let line_start = line_starts.get(line_idx).copied().unwrap_or(0) as usize;
    let line_end = line_starts
        .get(line_idx + 1)
        .map(|&s| s as usize)
        .unwrap_or(text.len());
    let slice = &text[line_start..line_end];
    let mut utf16_col = 0u32;
    let mut byte_off = 0usize;
    for ch in slice.chars() {
        if utf16_col >= character {
            break;
        }
        utf16_col += ch.len_utf16() as u32;
        byte_off += ch.len_utf8();
    }
    (line_start + byte_off).min(text.len())
}

/// Converts a byte offset in `text` to a 0-based `(line, character)` UTF-16 LSP position.
pub fn offset_to_lsp_position(text: &str, offset: usize) -> (u32, u32) {
    let line_starts = compute_ecma_line_starts(text);
    let clamped = offset.min(text.len());
    let (line, byte_col) = position_to_line_and_byte_offset(clamped as u32, &line_starts);
    let line_start = line_starts.get(line).copied().unwrap_or(0) as usize;
    let slice_end = (line_start + (byte_col as usize)).min(text.len());
    let utf16_col: u32 = text
        .get(line_start..slice_end)
        .map(|s| s.chars().map(|c| c.len_utf16() as u32).sum())
        .unwrap_or(byte_col);
    (line as u32, utf16_col)
}

/// Converts a `[start_byte, end_byte)` byte span in `text` to an LSP `Range` JSON value.
pub fn span_to_lsp_range(text: &str, start_byte: usize, end_byte: usize) -> serde_json::Value {
    let (sl, sc) = offset_to_lsp_position(text, start_byte);
    let (el, ec) = offset_to_lsp_position(text, end_byte.max(start_byte));
    serde_json::json!({
        "start": { "line": sl, "character": sc },
        "end": { "line": el, "character": ec }
    })
}

/// Applies an LSP incremental ranged edit (`startLine/startChar`..`endLine/endChar` -> `new_text`)
/// to `text`.
pub fn apply_incremental_text_edit(
    text: &str,
    start_line: u32,
    start_char: u32,
    end_line: u32,
    end_char: u32,
    new_text: &str,
) -> String {
    let start_off = lsp_position_to_offset(text, start_line, start_char);
    let end_off = lsp_position_to_offset(text, end_line, end_char).max(start_off);
    let mut out = String::with_capacity(text.len() - (end_off - start_off) + new_text.len());
    out.push_str(&text[..start_off]);
    out.push_str(new_text);
    out.push_str(&text[end_off..]);
    out
}
