//! Raw Source Map v3 representation, Base64 VLQ codec, Base64 data-URI helpers, and lightweight
//! RFC 8259 JSON parser/serializer.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/sourcemaps/src/raw_source_map.ts` plus VLQ & comment
//! codecs matching `@jridgewell/sourcemap-codec` and `convert-source-map`.

use std::fmt::Write as _;

use super::content_origin::ContentOrigin;
use crate::file_system::AbsoluteFsPath;

const B64_CHARS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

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
        let mut parser = JsonParser::new(json);
        let value = parser.parse_value()?;
        parser.skip_ws();
        if !parser.is_eof() {
            return Err(SourceMapParseError::InvalidJson(
                "trailing characters after JSON root".to_owned(),
            ));
        }

        let JsonVal::Object(entries) = value else {
            return Err(SourceMapParseError::InvalidJson(
                "expected JSON object for RawSourceMap".to_owned(),
            ));
        };

        let mut version: u32 = 3;
        let mut file: Option<String> = None;
        let mut source_root: Option<String> = None;
        let mut sources: Vec<String> = Vec::new();
        let mut names: Vec<String> = Vec::new();
        let mut sources_content: Option<Vec<Option<String>>> = None;
        let mut mappings = String::new();

        for (key, val) in entries {
            match key.as_str() {
                "version" => match val {
                    JsonVal::Number(n) => version = n as u32,
                    JsonVal::String(s) => {
                        version = s.parse::<u32>().map_err(|_| {
                            SourceMapParseError::InvalidJson(format!("invalid version `{s}`"))
                        })?;
                    }
                    _ => {}
                },
                "file" => {
                    if let JsonVal::String(s) = val {
                        file = Some(s);
                    }
                }
                "sourceRoot" => {
                    if let JsonVal::String(s) = val {
                        source_root = Some(s);
                    }
                }
                "sources" => {
                    if let JsonVal::Array(arr) = val {
                        sources = arr
                            .into_iter()
                            .map(|v| match v {
                                JsonVal::String(s) => Ok(s),
                                JsonVal::Null => Ok(String::new()),
                                _ => Err(SourceMapParseError::InvalidJson(
                                    "`sources` elements must be strings".to_owned(),
                                )),
                            })
                            .collect::<Result<Vec<_>, _>>()?;
                    }
                }
                "names" => {
                    if let JsonVal::Array(arr) = val {
                        names = arr
                            .into_iter()
                            .map(|v| match v {
                                JsonVal::String(s) => Ok(s),
                                _ => Err(SourceMapParseError::InvalidJson(
                                    "`names` elements must be strings".to_owned(),
                                )),
                            })
                            .collect::<Result<Vec<_>, _>>()?;
                    }
                }
                "sourcesContent" => {
                    if let JsonVal::Array(arr) = val {
                        let parsed = arr
                            .into_iter()
                            .map(|v| match v {
                                JsonVal::String(s) => Ok(Some(s)),
                                JsonVal::Null => Ok(None),
                                _ => Err(SourceMapParseError::InvalidJson(
                                    "`sourcesContent` elements must be string or null".to_owned(),
                                )),
                            })
                            .collect::<Result<Vec<_>, _>>()?;
                        sources_content = Some(parsed);
                    }
                }
                "mappings" => {
                    if let JsonVal::String(s) = val {
                        mappings = s;
                    }
                }
                _ => {}
            }
        }

        Ok(Self {
            version,
            file,
            source_root,
            sources,
            names,
            sources_content,
            mappings,
        })
    }

    /// Serializes this [`RawSourceMap`] to compact JSON.
    pub fn to_json(&self) -> String {
        let mut out = String::from("{");
        let _ = write!(out, "\"version\":{}", self.version);
        if let Some(file) = &self.file {
            out.push_str(",\"file\":");
            write_json_str(&mut out, file);
        }
        if let Some(root) = &self.source_root {
            out.push_str(",\"sourceRoot\":");
            write_json_str(&mut out, root);
        }
        out.push_str(",\"sources\":[");
        for (i, s) in self.sources.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            write_json_str(&mut out, s);
        }
        out.push_str("],\"names\":[");
        for (i, n) in self.names.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            write_json_str(&mut out, n);
        }
        out.push(']');
        if let Some(sc) = &self.sources_content {
            out.push_str(",\"sourcesContent\":[");
            for (i, item) in sc.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                match item {
                    Some(s) => write_json_str(&mut out, s),
                    None => out.push_str("null"),
                }
            }
            out.push(']');
        }
        out.push_str(",\"mappings\":");
        write_json_str(&mut out, &self.mappings);
        out.push('}');
        out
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
    let mut out = String::new();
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

    let mut lines: SourceMapMappings = Vec::new();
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

fn decode_b64_digit(byte: u8) -> Option<u8> {
    match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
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

fn write_json_str(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

// ============================================================================
// Minimal RFC 8259 JSON parser for RawSourceMap
// ============================================================================

enum JsonVal {
    Null,
    Bool,
    Number(f64),
    String(String),
    Array(Vec<JsonVal>),
    Object(Vec<(String, JsonVal)>),
}

struct JsonParser<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
        }
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len()
            && matches!(self.bytes[self.pos], b' ' | b'\t' | b'\n' | b'\r')
        {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_value(&mut self) -> Result<JsonVal, SourceMapParseError> {
        self.skip_ws();
        match self.peek() {
            Some(b'{') => self.parse_object(),
            Some(b'[') => self.parse_array(),
            Some(b'"') => self.parse_string().map(JsonVal::String),
            Some(b't') => self.expect_literal(b"true", JsonVal::Bool),
            Some(b'f') => self.expect_literal(b"false", JsonVal::Bool),
            Some(b'n') => self.expect_literal(b"null", JsonVal::Null),
            Some(b'-' | b'0'..=b'9') => self.parse_number(),
            Some(c) => Err(SourceMapParseError::InvalidJson(format!(
                "unexpected character `{}` at byte {}",
                c as char, self.pos
            ))),
            None => Err(SourceMapParseError::InvalidJson(
                "unexpected EOF".to_owned(),
            )),
        }
    }

    fn expect_literal(&mut self, lit: &[u8], val: JsonVal) -> Result<JsonVal, SourceMapParseError> {
        if self.bytes.get(self.pos..self.pos + lit.len()) == Some(lit) {
            self.pos += lit.len();
            Ok(val)
        } else {
            Err(SourceMapParseError::InvalidJson(format!(
                "invalid literal at byte {}",
                self.pos
            )))
        }
    }

    fn parse_number(&mut self) -> Result<JsonVal, SourceMapParseError> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        while let Some(b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-') = self.peek() {
            self.pos += 1;
        }
        let num_str = &self.src[start..self.pos];
        let parsed = num_str.parse::<f64>().map_err(|_| {
            SourceMapParseError::InvalidJson(format!("invalid number `{num_str}`"))
        })?;
        Ok(JsonVal::Number(parsed))
    }

    fn parse_string(&mut self) -> Result<String, SourceMapParseError> {
        if self.peek() != Some(b'"') {
            return Err(SourceMapParseError::InvalidJson(
                "expected `\"`".to_owned(),
            ));
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'"' {
                self.pos += 1;
                return Ok(out);
            }
            if b == b'\\' {
                self.pos += 1;
                if self.pos >= self.bytes.len() {
                    return Err(SourceMapParseError::InvalidJson(
                        "unterminated string escape".to_owned(),
                    ));
                }
                let esc = self.bytes[self.pos];
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\x08'),
                    b'f' => out.push('\x0c'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let code_unit = self.read_hex4()?;
                        if (0xD800..=0xDBFF).contains(&code_unit) {
                            if self.bytes.get(self.pos..self.pos + 2) == Some(b"\\u") {
                                self.pos += 2;
                                let low = self.read_hex4()?;
                                if (0xDC00..=0xDFFF).contains(&low) {
                                    let combined = 0x10000
                                        + ((u32::from(code_unit - 0xD800)) << 10)
                                        + u32::from(low - 0xDC00);
                                    if let Some(ch) = char::from_u32(combined) {
                                        out.push(ch);
                                        continue;
                                    }
                                }
                            }
                            out.push(char::REPLACEMENT_CHARACTER);
                        } else if let Some(ch) = char::from_u32(u32::from(code_unit)) {
                            out.push(ch);
                        } else {
                            out.push(char::REPLACEMENT_CHARACTER);
                        }
                    }
                    other => {
                        return Err(SourceMapParseError::InvalidJson(format!(
                            "invalid escape `\\{}`",
                            other as char
                        )));
                    }
                }
            } else {
                let ch = self.src[self.pos..]
                    .chars()
                    .next()
                    .ok_or_else(|| SourceMapParseError::InvalidJson("invalid UTF-8".to_owned()))?;
                self.pos += ch.len_utf8();
                out.push(ch);
            }
        }
        Err(SourceMapParseError::InvalidJson(
            "unterminated string literal".to_owned(),
        ))
    }

    fn read_hex4(&mut self) -> Result<u16, SourceMapParseError> {
        let Some(slice) = self.src.get(self.pos..self.pos + 4) else {
            return Err(SourceMapParseError::InvalidJson(
                "incomplete \\uXXXX escape".to_owned(),
            ));
        };
        let val = u16::from_str_radix(slice, 16).map_err(|_| {
            SourceMapParseError::InvalidJson(format!("invalid \\u{slice} escape"))
        })?;
        self.pos += 4;
        Ok(val)
    }

    fn parse_array(&mut self) -> Result<JsonVal, SourceMapParseError> {
        self.pos += 1; // '['
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonVal::Array(items));
        }
        loop {
            items.push(self.parse_value()?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonVal::Array(items));
                }
                _ => {
                    return Err(SourceMapParseError::InvalidJson(
                        "expected `,` or `]` in array".to_owned(),
                    ));
                }
            }
        }
    }

    fn parse_object(&mut self) -> Result<JsonVal, SourceMapParseError> {
        self.pos += 1; // '{'
        let mut entries = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonVal::Object(entries));
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err(SourceMapParseError::InvalidJson(
                    "expected `:` after object key".to_owned(),
                ));
            }
            self.pos += 1;
            let val = self.parse_value()?;
            entries.push((key, val));
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonVal::Object(entries));
                }
                _ => {
                    return Err(SourceMapParseError::InvalidJson(
                        "expected `,` or `}` in object".to_owned(),
                    ));
                }
            }
        }
    }
}
