//! Raw Source Map v3 representation, Base64 VLQ codec, Base64 data-URI helpers, and lightweight
//! RFC 8259 JSON parser/serializer.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/sourcemaps/src/raw_source_map.ts` plus VLQ & comment
//! codecs matching `@jridgewell/sourcemap-codec` and `convert-source-map`.

use std::borrow::Cow;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::value::RawValue;

use super::content_origin::ContentOrigin;
use super::segment_marker::{SegmentMarker, offset_segment};
use super::source_file::compute_start_of_line_positions;
use crate::file_system::{AbsoluteFsPath, PathManipulation};

const B64_CHARS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

const B64_DECODE_TABLE: [u8; 256] = {
    let mut table = [255u8; 256];
    let mut i = 0usize;
    while i < 64 {
        table[B64_CHARS[i] as usize] = i as u8;
        i += 1;
    }
    table
};

/// Error returned when decoding VLQ mappings, Base64 payloads, or JSON source maps.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SourceMapParseError {
    #[error("Invalid Base64 VLQ character `{0}` in mappings")]
    InvalidVlqChar(char),
    #[error("Unexpected end of Base64 VLQ continuation in mappings")]
    IncompleteVlq,
    #[error("Invalid Base64 payload: {0}")]
    InvalidBase64(String),
    #[error("Invalid SourceMap JSON: {0}")]
    InvalidJson(String),
}

/// Decoded segment within a generated line of a Source Map v3 `mappings` string:
/// - 1 field: `[generated_column]`
/// - 4 fields: `[generated_column, sources_index, source_line, source_column]`
/// - 5 fields: `[generated_column, sources_index, source_line, source_column, names_index]`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceMapSegment {
    pub generated_column: usize,
    pub source_index: Option<usize>,
    pub source_line: Option<usize>,
    pub source_column: Option<usize>,
    pub name_index: Option<usize>,
}

impl SourceMapSegment {
    /// Creates a 1-field unmapped segment.
    pub const fn unmapped(generated_column: usize) -> Self {
        Self {
            generated_column,
            source_index: None,
            source_line: None,
            source_column: None,
            name_index: None,
        }
    }

    /// Creates a 4-field mapped segment.
    pub const fn mapped(
        generated_column: usize,
        source_index: usize,
        source_line: usize,
        source_column: usize,
    ) -> Self {
        Self {
            generated_column,
            source_index: Some(source_index),
            source_line: Some(source_line),
            source_column: Some(source_column),
            name_index: None,
        }
    }

    /// Creates a 5-field named mapped segment.
    pub const fn named(
        generated_column: usize,
        source_index: usize,
        source_line: usize,
        source_column: usize,
        name_index: usize,
    ) -> Self {
        Self {
            generated_column,
            source_index: Some(source_index),
            source_line: Some(source_line),
            source_column: Some(source_column),
            name_index: Some(name_index),
        }
    }
}

/// Decoded Source Map v3 mappings grouped by generated line.
pub type SourceMapMappings = Vec<Vec<SourceMapSegment>>;

/// Raw Source Map v3 JSON payload.
///
/// Mirrors `RawSourceMap` in `@angular/compiler-cli/src/ngtsc/sourcemaps/src/raw_source_map.ts`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawSourceMap {
    pub version: u32,
    pub file: Option<String>,
    pub source_root: Option<String>,
    pub sources: Vec<String>,
    pub names: Vec<String>,
    pub sources_content: Option<Vec<Option<String>>>,
    pub mappings: String,
}

impl Default for RawSourceMap {
    fn default() -> Self {
        Self {
            version: 3,
            file: None,
            source_root: None,
            sources: Vec::new(),
            names: Vec::new(),
            sources_content: None,
            mappings: String::new(),
        }
    }
}

impl RawSourceMap {
    /// Decodes `self.mappings` into [`SourceMapMappings`].
    pub fn decode_mappings(&self) -> Result<SourceMapMappings, SourceMapParseError> {
        decode_vlq_mappings(&self.mappings)
    }

    /// Parses a [`RawSourceMap`] from a JSON string.
    pub fn from_json(json: &str) -> Result<Self, SourceMapParseError> {
        let wire: RawSourceMapDe = serde_json::from_str(json)
            .map_err(|e| SourceMapParseError::InvalidJson(e.to_string()))?;
        Ok(Self {
            version: wire.version,
            file: wire.file,
            source_root: wire.source_root,
            sources: wire.sources,
            names: wire.names,
            sources_content: wire.sources_content,
            mappings: wire.mappings,
        })
    }

    /// Serializes this [`RawSourceMap`] to compact JSON.
    pub fn to_json(&self) -> String {
        let sc_bytes: usize = self.sources_content.as_ref().map_or(0, |sc| {
            sc.iter()
                .map(|opt| opt.as_ref().map_or(5, |s| s.len() + 16))
                .sum()
        });
        let est_cap = 128
            + self.mappings.len()
            + sc_bytes
            + self.sources.iter().map(|s| s.len() + 4).sum::<usize>()
            + self.names.iter().map(|n| n.len() + 4).sum::<usize>();
        let mut buf = Vec::with_capacity(est_cap);
        let ser = RawSourceMapSer {
            version: self.version,
            file: self.file.as_deref(),
            source_root: self.source_root.as_deref(),
            sources: &self.sources,
            names: &self.names,
            sources_content: self.sources_content.as_deref(),
            mappings: &self.mappings,
        };
        serde_json::to_writer(&mut buf, &ser).expect("RawSourceMap JSON serialization cannot fail");
        // SAFETY: `serde_json::to_writer` always writes valid UTF-8 bytes.
        unsafe { String::from_utf8_unchecked(buf) }
    }

    /// Formats this [`RawSourceMap`] as an inline `//# sourceMappingURL=data:application/json;charset=utf-8;base64,...` comment.
    pub fn to_inline_comment(&self) -> String {
        let b64 = base64_encode(self.to_json().as_bytes());
        format!("//# sourceMappingURL=data:application/json;charset=utf-8;base64,{b64}")
    }
}

/// A [`RawSourceMap`] paired with its optional external file path (`None` if inline).
///
/// Mirrors `MapAndPath` in `@angular/compiler-cli/src/ngtsc/sourcemaps/src/raw_source_map.ts`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapAndPath {
    pub map_path: Option<AbsoluteFsPath>,
    pub map: RawSourceMap,
}

/// Loaded source-map metadata including [`ContentOrigin`].
///
/// Mirrors `SourceMapInfo` in `@angular/compiler-cli/src/ngtsc/sourcemaps/src/raw_source_map.ts`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceMapInfo {
    pub map_path: Option<AbsoluteFsPath>,
    pub map: RawSourceMap,
    pub origin: ContentOrigin,
}

/// Encodes [`SourceMapMappings`] into a Source Map v3 Base64 VLQ `mappings` string, matching
/// `@jridgewell/sourcemap-codec`'s `encode()`.
pub fn encode_vlq_mappings(mappings: &[Vec<SourceMapSegment>]) -> String {
    let total_segs: usize = mappings.iter().map(Vec::len).sum();
    let mut out = String::with_capacity(mappings.len() + total_segs * 5);
    let mut prev_source_idx: i64 = 0;
    let mut prev_source_line: i64 = 0;
    let mut prev_source_col: i64 = 0;
    let mut prev_name_idx: i64 = 0;

    for (line_idx, line) in mappings.iter().enumerate() {
        if line_idx > 0 {
            out.push(';');
        }
        let mut prev_gen_col: i64 = 0;

        for (seg_idx, seg) in line.iter().enumerate() {
            if seg_idx > 0 {
                out.push(',');
            }

            let gen_col = seg.generated_column as i64;
            encode_vlq_value(&mut out, gen_col - prev_gen_col);
            prev_gen_col = gen_col;

            if let (Some(src_idx), Some(src_line), Some(src_col)) =
                (seg.source_index, seg.source_line, seg.source_column)
            {
                let src_idx_i = src_idx as i64;
                let src_line_i = src_line as i64;
                let src_col_i = src_col as i64;

                encode_vlq_value(&mut out, src_idx_i - prev_source_idx);
                prev_source_idx = src_idx_i;

                encode_vlq_value(&mut out, src_line_i - prev_source_line);
                prev_source_line = src_line_i;

                encode_vlq_value(&mut out, src_col_i - prev_source_col);
                prev_source_col = src_col_i;

                if let Some(name_idx) = seg.name_index {
                    let name_idx_i = name_idx as i64;
                    encode_vlq_value(&mut out, name_idx_i - prev_name_idx);
                    prev_name_idx = name_idx_i;
                }
            }
        }
    }

    out
}

/// Decodes a Source Map v3 Base64 VLQ `mappings` string into [`SourceMapMappings`], matching
/// `@jridgewell/sourcemap-codec`'s `decode()`.
pub fn decode_vlq_mappings(mappings: &str) -> Result<SourceMapMappings, SourceMapParseError> {
    if mappings.is_empty() {
        return Ok(Vec::new());
    }

    let bytes = mappings.as_bytes();
    let len = bytes.len();
    let mut pos = 0;

    let est_lines = memchr::memchr_iter(b';', bytes).count() + 1;
    let mut lines: SourceMapMappings = Vec::with_capacity(est_lines);
    let mut current_line: Vec<SourceMapSegment> = Vec::new();

    let mut gen_col: i64 = 0;
    let mut source_idx: i64 = 0;
    let mut source_line: i64 = 0;
    let mut source_col: i64 = 0;
    let mut name_idx: i64 = 0;

    while pos < len {
        match bytes[pos] {
            b';' => {
                lines.push(std::mem::take(&mut current_line));
                gen_col = 0;
                pos += 1;
            }
            b',' => {
                pos += 1;
            }
            _ => {
                gen_col += decode_vlq_value(bytes, &mut pos)?;
                let generated_column = gen_col.max(0) as usize;

                if pos >= len || bytes[pos] == b',' || bytes[pos] == b';' {
                    current_line.push(SourceMapSegment::unmapped(generated_column));
                    continue;
                }

                source_idx += decode_vlq_value(bytes, &mut pos)?;
                source_line += decode_vlq_value(bytes, &mut pos)?;
                source_col += decode_vlq_value(bytes, &mut pos)?;

                let name_index = if pos < len && bytes[pos] != b',' && bytes[pos] != b';' {
                    name_idx += decode_vlq_value(bytes, &mut pos)?;
                    Some(name_idx.max(0) as usize)
                } else {
                    None
                };

                current_line.push(SourceMapSegment {
                    generated_column,
                    source_index: Some(source_idx.max(0) as usize),
                    source_line: Some(source_line.max(0) as usize),
                    source_column: Some(source_col.max(0) as usize),
                    name_index,
                });
            }
        }
    }

    lines.push(current_line);
    Ok(lines)
}

/// Encodes a single signed integer as Base64 VLQ and appends it to `out`.
pub fn encode_vlq_value(out: &mut String, value: i64) {
    let mut vlq: u64 = if value < 0 {
        (value.unsigned_abs() << 1) | 1
    } else {
        (value as u64) << 1
    };

    loop {
        let mut digit = (vlq & 31) as usize;
        vlq >>= 5;
        if vlq > 0 {
            digit |= 32;
        }
        out.push(B64_CHARS[digit] as char);
        if vlq == 0 {
            break;
        }
    }
}

fn decode_vlq_value(bytes: &[u8], pos: &mut usize) -> Result<i64, SourceMapParseError> {
    let mut result: u64 = 0;
    let mut shift: u32 = 0;

    loop {
        if *pos >= bytes.len() {
            return Err(SourceMapParseError::IncompleteVlq);
        }
        let ch = bytes[*pos];
        *pos += 1;
        let Some(digit) = decode_b64_digit(ch) else {
            return Err(SourceMapParseError::InvalidVlqChar(ch as char));
        };
        result |= u64::from(digit & 31) << shift;
        shift += 5;
        if (digit & 32) == 0 {
            break;
        }
    }

    let is_neg = (result & 1) == 1;
    let mag = (result >> 1) as i64;
    Ok(if is_neg { -mag } else { mag })
}

#[inline]
fn decode_b64_digit(byte: u8) -> Option<u8> {
    let v = B64_DECODE_TABLE[byte as usize];
    (v != 255).then_some(v)
}

/// Encodes bytes as standard padded Base64.
pub fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    let mut i = 0;
    while i < bytes.len() {
        let b0 = bytes[i];
        let b1 = bytes.get(i + 1).copied();
        let b2 = bytes.get(i + 2).copied();

        out.push(B64_CHARS[(b0 >> 2) as usize] as char);
        out.push(B64_CHARS[(((b0 & 0x03) << 4) | b1.map_or(0, |x| x >> 4)) as usize] as char);
        match b1 {
            Some(x1) => {
                out.push(
                    B64_CHARS[(((x1 & 0x0f) << 2) | b2.map_or(0, |x| x >> 6)) as usize] as char,
                );
            }
            None => out.push('='),
        }
        match b2 {
            Some(x2) => out.push(B64_CHARS[(x2 & 0x3f) as usize] as char),
            None => out.push('='),
        }

        i += 3;
    }
    out
}

/// Decodes a Base64 string (ignoring ASCII whitespace) into raw bytes.
pub fn base64_decode(input: &str) -> Result<Vec<u8>, SourceMapParseError> {
    let filtered: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if filtered.is_empty() {
        return Ok(Vec::new());
    }

    let mut out = Vec::with_capacity((filtered.len() * 3) / 4);
    let mut buf: u32 = 0;
    let mut bits: u8 = 0;

    for byte in filtered {
        if byte == b'=' {
            break;
        }
        let Some(val) = decode_b64_digit(byte) else {
            return Err(SourceMapParseError::InvalidBase64(format!(
                "invalid base64 character `{}`",
                byte as char
            )));
        };
        buf = (buf << 6) | u32::from(val);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xff) as u8);
        }
    }

    Ok(out)
}

/// Attempts to extract and decode an inline Base64 `sourceMappingURL=data:...` comment on `line`,
/// matching `convert-source-map`'s `commentRegex` + `fromComment`.
pub fn parse_inline_source_map_comment(line: &str) -> Result<Option<RawSourceMap>, SourceMapParseError> {
    let trimmed = line.trim();
    let body = extract_source_mapping_url_value(trimmed);
    let Some(url) = body else {
        return Ok(None);
    };

    let lower = url.to_ascii_lowercase();
    if !(lower.starts_with("data:application/json;") || lower.starts_with("data:text/json;")) {
        return Ok(None);
    }
    let Some(b64_marker_idx) = lower.find("base64,") else {
        return Ok(None);
    };
    let b64_payload = &url[b64_marker_idx + "base64,".len()..];
    let decoded_bytes = base64_decode(b64_payload)?;
    let json_str = String::from_utf8(decoded_bytes)
        .map_err(|e| SourceMapParseError::InvalidBase64(e.to_string()))?;
    RawSourceMap::from_json(&json_str).map(Some)
}

/// Attempts to extract an external file path from a `sourceMappingURL=<file>` comment on `line`,
/// matching `convert-source-map`'s `mapFileCommentRegex`.
pub fn parse_external_source_map_comment(line: &str) -> Option<&str> {
    let trimmed = line.trim();
    let url = extract_source_mapping_url_value(trimmed)?;
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("data:") {
        return None;
    }
    if url.is_empty() || url.bytes().any(|b| b.is_ascii_whitespace() || matches!(b, b'\'' | b'"' | b'`'))
    {
        return None;
    }
    Some(url)
}

/// Returns `true` if `line` is solely an inline or external `sourceMappingURL=...` comment.
pub fn is_source_map_comment_line(line: &str) -> bool {
    let trimmed = line.trim_end_matches('\r').trim();
    extract_source_mapping_url_value(trimmed).is_some()
}

fn extract_source_mapping_url_value(trimmed: &str) -> Option<&str> {
    if let Some(rest) = trimmed
        .strip_prefix("//#")
        .or_else(|| trimmed.strip_prefix("//@"))
    {
        let rest = rest.trim_start_matches([' ', '\t']);
        let val = rest.strip_prefix("sourceMappingURL=")?;
        return Some(val.trim_end_matches([' ', '\t']));
    }
    if let Some(rest) = trimmed
        .strip_prefix("/*#")
        .or_else(|| trimmed.strip_prefix("/*@"))
    {
        let inner = rest.strip_suffix("*/")?.trim_matches([' ', '\t']);
        let val = inner.strip_prefix("sourceMappingURL=")?;
        return Some(val.trim_end_matches([' ', '\t']));
    }
    None
}

// ============================================================================
// Serde Wire Types for Fast RawSourceMap JSON Parsing & Serialization
// ============================================================================

const fn default_sourcemap_version() -> u32 {
    3
}

fn deserialize_sourcemap_version<'de, D>(deserializer: D) -> Result<u32, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum VersionRepr {
        U32(u32),
        F64(f64),
        Str(String),
        Other(serde::de::IgnoredAny),
    }

    match Option::<VersionRepr>::deserialize(deserializer)? {
        None => Ok(3),
        Some(VersionRepr::Other(ignored)) => {
            let _ = ignored;
            Ok(3)
        }
        Some(VersionRepr::U32(v)) => Ok(v),
        Some(VersionRepr::F64(n)) => Ok(n as u32),
        Some(VersionRepr::Str(s)) => s
            .parse::<u32>()
            .map_err(|_| serde::de::Error::custom(format!("invalid version `{s}`"))),
    }
}

fn deserialize_nullable_string_vec<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let opt = Option::<Vec<Option<String>>>::deserialize(deserializer)?;
    Ok(opt.map_or_else(Vec::new, |arr| {
        arr.into_iter().map(Option::unwrap_or_default).collect()
    }))
}

#[derive(Deserialize)]
struct RawSourceMapDe {
    #[serde(
        default = "default_sourcemap_version",
        deserialize_with = "deserialize_sourcemap_version"
    )]
    version: u32,
    #[serde(default)]
    file: Option<String>,
    #[serde(default, rename = "sourceRoot")]
    source_root: Option<String>,
    #[serde(default, deserialize_with = "deserialize_nullable_string_vec")]
    sources: Vec<String>,
    #[serde(default)]
    names: Vec<String>,
    #[serde(default, rename = "sourcesContent")]
    sources_content: Option<Vec<Option<String>>>,
    #[serde(default)]
    mappings: String,
}

#[derive(Serialize)]
struct RawSourceMapSer<'a> {
    version: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    file: Option<&'a str>,
    #[serde(rename = "sourceRoot", skip_serializing_if = "Option::is_none")]
    source_root: Option<&'a str>,
    sources: &'a [String],
    names: &'a [String],
    #[serde(rename = "sourcesContent", skip_serializing_if = "Option::is_none")]
    sources_content: Option<&'a [Option<String>]>,
    mappings: &'a str,
}

// ============================================================================
// Zero-Copy RawValue + Flat-Arena 2-Hop SourceMap Streamer & Splicer
// ============================================================================

/// Synthesized segment emitted inside a spliced replacement snippet, mapping `(out_line, out_col)`
/// in the final linked `.mjs` file back to `orig_mjs_pos` (UTF-16 offset) in the input `.mjs` file.
#[derive(Debug, Clone, Copy)]
pub struct SynthSpliceSeg {
    pub out_line: u32,
    pub out_col: u32,
    pub orig_mjs_pos: u32,
}

/// Coordinates of a single spliced replacement or insertion in an `.mjs` file, used to stream
/// untouched `.mjs.map` segments directly in `O(1)` without re-printing or re-mapping unchanged code.
#[derive(Debug, Clone)]
pub struct SpliceMapRegion {
    pub orig_start_line: u32,
    pub orig_start_col: u32,
    pub orig_end_line: u32,
    pub orig_end_col: u32,
    pub out_end_line: u32,
    pub out_end_col: u32,
    pub synth_segments: Vec<SynthSpliceSeg>,
}

#[derive(Debug, Clone, Copy)]
struct FlatBcSeg {
    mjs_line: u32,
    mjs_col: u32,
    mjs_pos: u32,
    src_idx: u32,
    src_line: u32,
    src_col: u32,
    name_idx: u32,
}

#[derive(Debug, Clone, Copy)]
struct FlatAbSeg {
    a_line: u32,
    a_col: u32,
    a_pos: u32,
    b_pos: u32,
}

#[derive(Deserialize)]
struct BorrowedRawSourceMap<'a> {
    #[serde(
        default = "default_sourcemap_version",
        deserialize_with = "deserialize_sourcemap_version"
    )]
    #[allow(dead_code)]
    version: u32,
    #[serde(default)]
    #[allow(dead_code)]
    file: Option<serde::de::IgnoredAny>,
    #[serde(default, rename = "sourceRoot")]
    source_root: Option<String>,
    #[serde(default, deserialize_with = "deserialize_nullable_string_vec")]
    sources: Vec<String>,
    #[serde(default, borrow)]
    names: Vec<&'a RawValue>,
    #[serde(default, rename = "sourcesContent", borrow)]
    sources_content: Option<Vec<Option<&'a RawValue>>>,
    #[serde(default, borrow)]
    mappings: Cow<'a, str>,
}

#[derive(Serialize)]
struct RawSourceMapFastSer<'a> {
    version: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    file: Option<&'a str>,
    sources: &'a [String],
    names: &'a [&'a RawValue],
    #[serde(rename = "sourcesContent", skip_serializing_if = "Option::is_none")]
    sources_content: Option<&'a [Option<&'a RawValue>]>,
    mappings: &'a str,
}

struct StreamingVlqEncoder {
    out: String,
    cur_line: usize,
    prev_gen_col: i64,
    prev_source_idx: i64,
    prev_source_line: i64,
    prev_source_col: i64,
    prev_name_idx: i64,
    has_seg_on_line: bool,
}

impl StreamingVlqEncoder {
    fn with_capacity(cap: usize) -> Self {
        Self {
            out: String::with_capacity(cap),
            cur_line: 0,
            prev_gen_col: 0,
            prev_source_idx: 0,
            prev_source_line: 0,
            prev_source_col: 0,
            prev_name_idx: 0,
            has_seg_on_line: false,
        }
    }

    #[inline]
    fn emit_mapped(
        &mut self,
        line: usize,
        gen_col: usize,
        src_idx: usize,
        src_line: usize,
        src_col: usize,
        name_idx: Option<usize>,
    ) {
        if line > self.cur_line {
            let diff_lines = line - self.cur_line;
            for _ in 0..diff_lines {
                self.out.push(';');
            }
            self.cur_line = line;
            self.prev_gen_col = 0;
            self.has_seg_on_line = false;
        } else if line < self.cur_line {
            return;
        }

        if self.has_seg_on_line {
            self.out.push(',');
        } else {
            self.has_seg_on_line = true;
        }

        let gen_col_i = gen_col as i64;
        encode_vlq_value(&mut self.out, gen_col_i - self.prev_gen_col);
        self.prev_gen_col = gen_col_i;

        let src_idx_i = src_idx as i64;
        encode_vlq_value(&mut self.out, src_idx_i - self.prev_source_idx);
        self.prev_source_idx = src_idx_i;

        let src_line_i = src_line as i64;
        encode_vlq_value(&mut self.out, src_line_i - self.prev_source_line);
        self.prev_source_line = src_line_i;

        let src_col_i = src_col as i64;
        encode_vlq_value(&mut self.out, src_col_i - self.prev_source_col);
        self.prev_source_col = src_col_i;

        if let Some(n_idx) = name_idx {
            let n_idx_i = n_idx as i64;
            encode_vlq_value(&mut self.out, n_idx_i - self.prev_name_idx);
            self.prev_name_idx = n_idx_i;
        }
    }

    fn finish(self) -> String {
        self.out
    }
}

fn has_leading_url_scheme(path: &str) -> bool {
    let Some(idx) = path.find("://") else {
        return false;
    };
    if idx == 0 {
        return false;
    }
    let bytes = &path.as_bytes()[..idx];
    bytes[0].is_ascii_alphabetic()
        && bytes[1..]
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || *b == b'.' || *b == b'-')
}

fn decode_bc_flat(
    mappings: &str,
    mjs_line_starts: &[usize],
    num_sources: usize,
    num_names: usize,
) -> Result<Vec<FlatBcSeg>, SourceMapParseError> {
    if mappings.is_empty() {
        return Ok(Vec::new());
    }
    let bytes = mappings.as_bytes();
    let len = bytes.len();
    let mut pos = 0usize;
    let mut out = Vec::with_capacity(len / 4 + 8);

    let mut line: usize = 0;
    let mut gen_col: i64 = 0;
    let mut source_idx: i64 = 0;
    let mut source_line: i64 = 0;
    let mut source_col: i64 = 0;
    let mut name_idx: i64 = 0;
    let fallback_line_start = mjs_line_starts.last().copied().unwrap_or(0);

    while pos < len {
        match bytes[pos] {
            b';' => {
                line += 1;
                gen_col = 0;
                pos += 1;
            }
            b',' => {
                pos += 1;
            }
            _ => {
                gen_col += decode_vlq_value(bytes, &mut pos)?;
                let g_col = gen_col.max(0) as usize;
                if pos >= len || bytes[pos] == b',' || bytes[pos] == b';' {
                    continue;
                }
                source_idx += decode_vlq_value(bytes, &mut pos)?;
                source_line += decode_vlq_value(bytes, &mut pos)?;
                source_col += decode_vlq_value(bytes, &mut pos)?;
                let n_idx = if pos < len && bytes[pos] != b',' && bytes[pos] != b';' {
                    name_idx += decode_vlq_value(bytes, &mut pos)?;
                    let ni = name_idx.max(0) as usize;
                    if ni < num_names { ni as u32 } else { u32::MAX }
                } else {
                    u32::MAX
                };
                let s_idx = source_idx.max(0) as usize;
                if s_idx >= num_sources {
                    continue;
                }
                let line_start = mjs_line_starts
                    .get(line)
                    .copied()
                    .unwrap_or(fallback_line_start);
                out.push(FlatBcSeg {
                    mjs_line: line as u32,
                    mjs_col: g_col as u32,
                    mjs_pos: (line_start + g_col) as u32,
                    src_idx: s_idx as u32,
                    src_line: source_line.max(0) as u32,
                    src_col: source_col.max(0) as u32,
                    name_idx: n_idx,
                });
            }
        }
    }

    Ok(out)
}

fn decode_ab_flat(
    mappings: &str,
    gen_line_starts: &[usize],
    mjs_line_starts: &[usize],
) -> Result<Vec<FlatAbSeg>, SourceMapParseError> {
    if mappings.is_empty() {
        return Ok(Vec::new());
    }
    let bytes = mappings.as_bytes();
    let len = bytes.len();
    let mut pos = 0usize;
    let mut out = Vec::with_capacity(len / 4 + 8);

    let mut a_line: usize = 0;
    let mut a_col: i64 = 0;
    let mut source_idx: i64 = 0;
    let mut b_line: i64 = 0;
    let mut b_col: i64 = 0;
    let mut name_idx: i64 = 0;
    let fallback_a_start = gen_line_starts.last().copied().unwrap_or(0);
    let fallback_b_start = mjs_line_starts.last().copied().unwrap_or(0);

    while pos < len {
        match bytes[pos] {
            b';' => {
                a_line += 1;
                a_col = 0;
                pos += 1;
            }
            b',' => {
                pos += 1;
            }
            _ => {
                a_col += decode_vlq_value(bytes, &mut pos)?;
                let ac = a_col.max(0) as usize;
                if pos >= len || bytes[pos] == b',' || bytes[pos] == b';' {
                    continue;
                }
                source_idx += decode_vlq_value(bytes, &mut pos)?;
                b_line += decode_vlq_value(bytes, &mut pos)?;
                b_col += decode_vlq_value(bytes, &mut pos)?;
                if pos < len && bytes[pos] != b',' && bytes[pos] != b';' {
                    name_idx += decode_vlq_value(bytes, &mut pos)?;
                    let _ = name_idx;
                }
                if source_idx != 0 {
                    continue;
                }
                let bl = b_line.max(0) as usize;
                let bc = b_col.max(0) as usize;
                let a_start = gen_line_starts.get(a_line).copied().unwrap_or(fallback_a_start);
                let b_start = mjs_line_starts.get(bl).copied().unwrap_or(fallback_b_start);
                out.push(FlatAbSeg {
                    a_line: a_line as u32,
                    a_col: ac as u32,
                    a_pos: (a_start + ac) as u32,
                    b_pos: (b_start + bc) as u32,
                });
            }
        }
    }

    Ok(out)
}

#[inline]
fn find_last_bc_before(
    bc_segs: &[FlatBcSeg],
    target_pos: u32,
    exclusive: bool,
    lower_index: usize,
    hint: &mut usize,
) -> Option<usize> {
    if bc_segs.is_empty() || lower_index >= bc_segs.len() {
        return None;
    }
    let satisfies = |seg_pos: u32| -> bool {
        if exclusive {
            seg_pos < target_pos
        } else {
            seg_pos <= target_pos
        }
    };
    if !satisfies(bc_segs[lower_index].mjs_pos) {
        return None;
    }

    // Fast O(1) cursor hit when mappings advance monotonically along `.mjs`
    let h = (*hint).max(lower_index).min(bc_segs.len() - 1);
    if satisfies(bc_segs[h].mjs_pos) {
        if h + 1 == bc_segs.len() || !satisfies(bc_segs[h + 1].mjs_pos) {
            *hint = h;
            return Some(h);
        }
        // Small forward step scan (covers 95%+ of consecutive statements/tokens)
        let scan_end = (h + 8).min(bc_segs.len());
        for (idx, seg) in bc_segs.iter().enumerate().take(scan_end).skip(h + 1) {
            if !satisfies(seg.mjs_pos) {
                *hint = idx - 1;
                return Some(idx - 1);
            }
        }
        if scan_end == bc_segs.len() {
            *hint = bc_segs.len() - 1;
            return Some(bc_segs.len() - 1);
        }
    }

    let mut low = lower_index;
    let mut high = bc_segs.len() - 1;
    let mut matching = lower_index;
    while low <= high {
        let mid = low + ((high - low) >> 1);
        if satisfies(bc_segs[mid].mjs_pos) {
            matching = mid;
            low = mid + 1;
        } else if mid == 0 {
            break;
        } else {
            high = mid - 1;
        }
    }
    *hint = matching;
    Some(matching)
}

#[inline]
fn remap_used_index<T: Copy>(
    orig_idx: u32,
    remap_table: &mut [u32],
    orig_items: &[T],
    out_items: &mut Vec<T>,
) -> u32 {
    let slot = &mut remap_table[orig_idx as usize];
    if *slot == u32::MAX {
        let new_idx = out_items.len() as u32;
        *slot = new_idx;
        out_items.push(orig_items[orig_idx as usize]);
        new_idx
    } else {
        *slot
    }
}

fn prepare_upstream_sources<'a>(
    borrowed: &BorrowedRawSourceMap<'a>,
    source_dir: &str,
    map_dir: &str,
    fs: &dyn PathManipulation,
) -> Option<(Vec<String>, Vec<Option<&'a RawValue>>)> {
    // Bail out to full `SourceFileLoader` if any source uses URL schemes or lacks inline content
    // (e.g. external disk-only `.ts` that might carry its own upstream `.map`), or if any
    // `sourcesContent` entry contains a nested `sourceMappingURL=` comment.
    let raw_sc = borrowed.sources_content.as_ref()?;
    if raw_sc.len() < borrowed.sources.len() {
        return None;
    }
    let root_raw = borrowed.source_root.as_deref().unwrap_or("");
    if has_leading_url_scheme(root_raw) {
        return None;
    }
    let source_root = fs.resolve(&[map_dir, root_raw]);

    let mut rel_sources = Vec::with_capacity(borrowed.sources.len());
    let mut aligned_sc = Vec::with_capacity(borrowed.sources.len());
    let mut path_dedup: rustc_hash::FxHashMap<String, usize> = rustc_hash::FxHashMap::default();

    for (idx, src) in borrowed.sources.iter().enumerate() {
        if has_leading_url_scheme(src) {
            return None;
        }
        let sc_entry = raw_sc.get(idx).and_then(|opt| *opt)?;
        if sc_entry.get().len() <= 2 || sc_entry.get().contains("sourceMappingURL=") {
            return None;
        }
        let abs_src = fs.resolve(&[source_root.as_str(), src.as_str()]);
        let rel = fs.relative_str(source_dir, abs_src.as_str()).into_string();
        if path_dedup.insert(rel.clone(), idx).is_some() {
            // Rare duplicate source path in upstream map -> let full SourceFileLoader deduplicate
            return None;
        }
        rel_sources.push(rel);
        aligned_sc.push(Some(sc_entry));
    }

    Some((rel_sources, aligned_sc))
}

fn serialize_fast_map<'a>(
    out_file_basename: &str,
    used_sources: &[String],
    used_names: &[&'a RawValue],
    used_sc: &[Option<&'a RawValue>],
    out_mappings: &str,
    upstream_json_len: usize,
) -> String {
    let mut buf = Vec::with_capacity(upstream_json_len + 4096);
    let ser = RawSourceMapFastSer {
        version: 3,
        file: (!out_file_basename.is_empty()).then_some(out_file_basename),
        sources: used_sources,
        names: used_names,
        sources_content: Some(used_sc),
        mappings: out_mappings,
    };
    serde_json::to_writer(&mut buf, &ser).expect("RawSourceMapFastSer JSON cannot fail");
    // SAFETY: `serde_json::to_writer` always writes valid UTF-8 bytes.
    unsafe { String::from_utf8_unchecked(buf) }
}

fn offset_in_lazy_source(
    src_idx: usize,
    orig_line: u32,
    orig_col: u32,
    delta: isize,
    aligned_sc: &[Option<&RawValue>],
    lazy_line_starts: &mut [Option<Vec<usize>>],
) -> (usize, usize) {
    if delta == 0 {
        return (orig_line as usize, orig_col as usize);
    }
    let starts = lazy_line_starts[src_idx].get_or_insert_with(|| {
        let raw_json_str = aligned_sc[src_idx].map_or("\"\"", RawValue::get);
        let unescaped: String = serde_json::from_str(raw_json_str).unwrap_or_default();
        compute_start_of_line_positions(&unescaped)
    });
    let base_line = orig_line as usize;
    let base_col = orig_col as usize;
    let base_pos = starts
        .get(base_line)
        .copied()
        .unwrap_or_else(|| starts.last().copied().unwrap_or(0))
        + base_col;
    let marker = SegmentMarker::new(base_line, base_col, base_pos);
    let shifted = offset_segment(starts, &marker, delta);
    (shifted.line, shifted.column)
}

/// Streams a flattened V3 SourceMap JSON string directly from `splices` + `upstream_map_json`
/// without unescaping/re-escaping `sourcesContent` or running `tsrs_sourcemap` on untouched `.mjs`
/// regions. Returns `None` if `upstream_map_json` requires multi-hop `SourceFileLoader` handling.
#[allow(clippy::too_many_arguments)]
pub fn merge_spliced_upstream_map_to_json(
    splices: &[SpliceMapRegion],
    mjs_code: &str,
    upstream_map_json: &str,
    out_file_basename: &str,
    source_dir: &str,
    map_dir: &str,
    fs: &dyn PathManipulation,
) -> Option<String> {
    let borrowed: BorrowedRawSourceMap<'_> = serde_json::from_str(upstream_map_json).ok()?;
    let (rel_sources, aligned_sc) = prepare_upstream_sources(&borrowed, source_dir, map_dir, fs)?;
    let mjs_line_starts = compute_start_of_line_positions(mjs_code);
    let bc_segs = decode_bc_flat(
        &borrowed.mappings,
        &mjs_line_starts,
        rel_sources.len(),
        borrowed.names.len(),
    )
    .ok()?;
    if bc_segs.is_empty() {
        return None;
    }

    let mut src_remap = vec![u32::MAX; rel_sources.len()];
    let mut name_remap = vec![u32::MAX; borrowed.names.len()];
    let mut used_sources: Vec<String> = Vec::with_capacity(rel_sources.len());
    let mut used_sc: Vec<Option<&RawValue>> = Vec::with_capacity(rel_sources.len());
    let mut used_names: Vec<&RawValue> = Vec::with_capacity(borrowed.names.len().min(256));
    let mut lazy_c_starts: Vec<Option<Vec<usize>>> = vec![None; rel_sources.len()];

    let mut enc = StreamingVlqEncoder::with_capacity(borrowed.mappings.len() + 4096);
    let mut bc_idx = 0usize;
    let mut bc_hint = 0usize;
    let mut prev_orig_end_line: u32 = 0;
    let mut prev_orig_end_col: u32 = 0;
    let mut prev_out_end_line: u32 = 0;
    let mut prev_out_end_col: u32 = 0;

    let mut emit_bc_at = |enc: &mut StreamingVlqEncoder,
                          out_line: usize,
                          out_col: usize,
                          orig_src_idx: u32,
                          src_line: usize,
                          src_col: usize,
                          orig_name_idx: u32| {
        let s_slot = &mut src_remap[orig_src_idx as usize];
        let mapped_src = if *s_slot == u32::MAX {
            let n = used_sources.len() as u32;
            *s_slot = n;
            used_sources.push(rel_sources[orig_src_idx as usize].clone());
            used_sc.push(aligned_sc[orig_src_idx as usize]);
            n as usize
        } else {
            *s_slot as usize
        };
        let mapped_name = (orig_name_idx != u32::MAX).then(|| {
            remap_used_index(orig_name_idx, &mut name_remap, &borrowed.names, &mut used_names)
                as usize
        });
        enc.emit_mapped(out_line, out_col, mapped_src, src_line, src_col, mapped_name);
    };

    for splice in splices {
        // 1. Copy untouched `.mjs.map` segments strictly before `(splice.orig_start_line, splice.orig_start_col)`
        while bc_idx < bc_segs.len() {
            let bc = bc_segs[bc_idx];
            if (bc.mjs_line, bc.mjs_col) >= (splice.orig_start_line, splice.orig_start_col) {
                break;
            }
            let (out_line, out_col) = if bc.mjs_line == prev_orig_end_line {
                (
                    prev_out_end_line as usize,
                    (prev_out_end_col + bc.mjs_col.saturating_sub(prev_orig_end_col)) as usize,
                )
            } else {
                (
                    (prev_out_end_line + (bc.mjs_line - prev_orig_end_line)) as usize,
                    bc.mjs_col as usize,
                )
            };
            emit_bc_at(
                &mut enc,
                out_line,
                out_col,
                bc.src_idx,
                bc.src_line as usize,
                bc.src_col as usize,
                bc.name_idx,
            );
            bc_idx += 1;
        }

        // 2. Skip original `.mjs.map` segments replaced by `[orig_start .. orig_end)`
        while bc_idx < bc_segs.len()
            && (bc_segs[bc_idx].mjs_line, bc_segs[bc_idx].mjs_col)
                < (splice.orig_end_line, splice.orig_end_col)
        {
            bc_idx += 1;
        }

        // 3. Emit synthesized AST segments inside this splice mapped through `bc_segs`
        for synth in &splice.synth_segments {
            let found_idx =
                find_last_bc_before(&bc_segs, synth.orig_mjs_pos, false, 0, &mut bc_hint)
                    .unwrap_or(0);
            let bc = bc_segs[found_idx];
            let delta = (synth.orig_mjs_pos as isize) - (bc.mjs_pos as isize);
            let (src_line, src_col) = offset_in_lazy_source(
                bc.src_idx as usize,
                bc.src_line,
                bc.src_col,
                delta,
                &aligned_sc,
                &mut lazy_c_starts,
            );
            emit_bc_at(
                &mut enc,
                synth.out_line as usize,
                synth.out_col as usize,
                bc.src_idx,
                src_line,
                src_col,
                bc.name_idx,
            );
        }

        prev_orig_end_line = splice.orig_end_line;
        prev_orig_end_col = splice.orig_end_col;
        prev_out_end_line = splice.out_end_line;
        prev_out_end_col = splice.out_end_col;
    }

    // 4. Copy untouched tail `.mjs.map` segments after the final splice
    while bc_idx < bc_segs.len() {
        let bc = bc_segs[bc_idx];
        let (out_line, out_col) = if bc.mjs_line == prev_orig_end_line {
            (
                prev_out_end_line as usize,
                (prev_out_end_col + bc.mjs_col.saturating_sub(prev_orig_end_col)) as usize,
            )
        } else {
            (
                (prev_out_end_line + (bc.mjs_line - prev_orig_end_line)) as usize,
                bc.mjs_col as usize,
            )
        };
        emit_bc_at(
            &mut enc,
            out_line,
            out_col,
            bc.src_idx,
            bc.src_line as usize,
            bc.src_col as usize,
            bc.name_idx,
        );
        bc_idx += 1;
    }

    if used_sources.is_empty() {
        return None;
    }

    let out_mappings = enc.finish();
    Some(serialize_fast_map(
        out_file_basename,
        &used_sources,
        &used_names,
        &used_sc,
        &out_mappings,
        upstream_map_json.len(),
    ))
}

/// Fast 2-hop flattener (`generated_js -> mjs_code -> upstream .ts`) for full-AST emit modes
/// (such as `optimize_for_bundling: true`), preserving zero-copy `&RawValue` `sourcesContent` and
/// flat-arena VLQ streaming.
#[allow(clippy::too_many_arguments)]
pub fn merge_immediate_and_upstream_map_to_json(
    immediate_vlq: &str,
    generated_js: &str,
    mjs_code: &str,
    upstream_map_json: &str,
    out_file_basename: &str,
    source_dir: &str,
    map_dir: &str,
    fs: &dyn PathManipulation,
) -> Option<String> {
    let borrowed: BorrowedRawSourceMap<'_> = serde_json::from_str(upstream_map_json).ok()?;
    let (rel_sources, aligned_sc) = prepare_upstream_sources(&borrowed, source_dir, map_dir, fs)?;
    let gen_line_starts = compute_start_of_line_positions(generated_js);
    let mjs_line_starts = compute_start_of_line_positions(mjs_code);
    let bc_segs = decode_bc_flat(
        &borrowed.mappings,
        &mjs_line_starts,
        rel_sources.len(),
        borrowed.names.len(),
    )
    .ok()?;
    if bc_segs.is_empty() {
        return None;
    }
    let ab_segs = decode_ab_flat(immediate_vlq, &gen_line_starts, &mjs_line_starts).ok()?;
    if ab_segs.is_empty() {
        return None;
    }

    // Build `next_in_b` links sorted by `b_pos` (mirroring `flatten_mappings_internal`)
    let mut next_b_pos: Vec<u32> = vec![u32::MAX; ab_segs.len()];
    {
        let mut order: Vec<u32> = (0..ab_segs.len() as u32).collect();
        order.sort_by_key(|&i| ab_segs[i as usize].b_pos);
        for pair in order.windows(2) {
            next_b_pos[pair[0] as usize] = ab_segs[pair[1] as usize].b_pos;
        }
    }

    let mut src_remap = vec![u32::MAX; rel_sources.len()];
    let mut name_remap = vec![u32::MAX; borrowed.names.len()];
    let mut used_sources: Vec<String> = Vec::with_capacity(rel_sources.len());
    let mut used_sc: Vec<Option<&RawValue>> = Vec::with_capacity(rel_sources.len());
    let mut used_names: Vec<&RawValue> = Vec::with_capacity(borrowed.names.len().min(256));
    let mut lazy_c_starts: Vec<Option<Vec<usize>>> = vec![None; rel_sources.len()];

    let mut enc = StreamingVlqEncoder::with_capacity(borrowed.mappings.len() + 4096);
    let mut bc_hint = 0usize;

    for (idx, ab) in ab_segs.iter().enumerate() {
        let out_start_idx =
            find_last_bc_before(&bc_segs, ab.b_pos, false, 0, &mut bc_hint).unwrap_or(0);
        let end_b = next_b_pos[idx];
        let out_end_idx = if end_b != u32::MAX {
            let Some(ei) = find_last_bc_before(&bc_segs, end_b, true, out_start_idx, &mut bc_hint)
            else {
                continue;
            };
            ei
        } else {
            bc_segs.len() - 1
        };

        for bc in &bc_segs[out_start_idx..=out_end_idx] {
            let diff = (bc.mjs_pos as isize) - (ab.b_pos as isize);
            let (gen_line, gen_col, src_line, src_col) = if diff > 0 {
                let base = SegmentMarker::new(ab.a_line as usize, ab.a_col as usize, ab.a_pos as usize);
                let shifted = offset_segment(&gen_line_starts, &base, diff);
                (
                    shifted.line,
                    shifted.column,
                    bc.src_line as usize,
                    bc.src_col as usize,
                )
            } else {
                let (sl, sc) = offset_in_lazy_source(
                    bc.src_idx as usize,
                    bc.src_line,
                    bc.src_col,
                    -diff,
                    &aligned_sc,
                    &mut lazy_c_starts,
                );
                (ab.a_line as usize, ab.a_col as usize, sl, sc)
            };

            let s_slot = &mut src_remap[bc.src_idx as usize];
            let mapped_src = if *s_slot == u32::MAX {
                let n = used_sources.len() as u32;
                *s_slot = n;
                used_sources.push(rel_sources[bc.src_idx as usize].clone());
                used_sc.push(aligned_sc[bc.src_idx as usize]);
                n as usize
            } else {
                *s_slot as usize
            };
            let mapped_name = (bc.name_idx != u32::MAX).then(|| {
                remap_used_index(bc.name_idx, &mut name_remap, &borrowed.names, &mut used_names)
                    as usize
            });
            enc.emit_mapped(gen_line, gen_col, mapped_src, src_line, src_col, mapped_name);
        }
    }

    if used_sources.is_empty() {
        return None;
    }

    let out_mappings = enc.finish();
    Some(serialize_fast_map(
        out_file_basename,
        &used_sources,
        &used_names,
        &used_sc,
        &out_mappings,
        upstream_map_json.len(),
    ))
}
