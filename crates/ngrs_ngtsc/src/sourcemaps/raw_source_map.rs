//! Raw Source Map v3 representation, Base64 VLQ codec, Base64 data-URI helpers, and lightweight
//! RFC 8259 JSON parser/serializer.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/sourcemaps/src/raw_source_map.ts` plus VLQ & comment
//! codecs matching `@jridgewell/sourcemap-codec` and `convert-source-map`.

use serde::{Deserialize, Deserializer, Serialize};

use super::content_origin::ContentOrigin;
use crate::file_system::AbsoluteFsPath;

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

    let est_lines = bytes.iter().filter(|&&b| b == b';').count() + 1;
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
