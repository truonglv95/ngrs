//! 1:1 port of `@angular/compiler/test/output/source_map_util.ts`
//!
//! Provides Base64 / Base64-VLQ decoding, `original_position_for` (matching Mozilla `source-map`'s
//! `SourceMapConsumer.originalPositionFor`), and `extract_source_map`.

use ngrs_compiler::output::SourceMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceLocation {
    pub line: Option<usize>,
    pub column: Option<usize>,
    pub source: Option<String>,
}

impl SourceLocation {
    pub const fn unmapped() -> Self {
        Self {
            line: None,
            column: None,
            source: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GenPosition {
    /// 1-based line number in generated output.
    pub line: usize,
    /// 0-based column number in generated output.
    pub column: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DecodedSegment {
    gen_col0: usize,
    source: Option<(usize, usize, usize)>,
}

/// Maps a generated `{ line (1-based), column (0-based) }` position back to its original
/// `{ line (1-based), column (0-based), source }` location using greatest-lower-bound segment
/// lookup within the generated line, matching `SourceMapConsumer.originalPositionFor`.
pub fn original_position_for(source_map: &SourceMap, gen_position: GenPosition) -> SourceLocation {
    if gen_position.line == 0 {
        return SourceLocation::unmapped();
    }

    let decoded_lines = decode_mappings(&source_map.mappings);
    let Some(segments) = decoded_lines.get(gen_position.line - 1) else {
        return SourceLocation::unmapped();
    };

    let Some(segment) = segments
        .iter()
        .rfind(|seg| seg.gen_col0 <= gen_position.column)
    else {
        return SourceLocation::unmapped();
    };

    let Some((src_idx, src_line0, src_col0)) = segment.source else {
        return SourceLocation::unmapped();
    };

    let Some(raw_source) = source_map.sources.get(src_idx) else {
        return SourceLocation::unmapped();
    };

    let resolved_source = if source_map.source_root.is_empty() {
        raw_source.clone()
    } else if source_map.source_root.ends_with('/') || raw_source.starts_with('/') {
        format!("{}{raw_source}", source_map.source_root)
    } else {
        format!("{}/{raw_source}", source_map.source_root)
    };

    SourceLocation {
        line: Some(src_line0 + 1),
        column: Some(src_col0),
        source: Some(resolved_source),
    }
}

/// Extracts and parses an inline Base64-encoded `SourceMap` from a trailing `//# sourceMappingURL=`
/// comment in `source`, matching `extractSourceMap` in `source_map_util.ts`.
pub fn extract_source_map(source: &str) -> Option<SourceMap> {
    let idx = source.rfind("\n//#")?;
    let sm_comment = source[idx..].split('\n').nth(1)?.trim();
    let sm_b64 = sm_comment
        .split_once("sourceMappingURL=data:application/json;base64,")?
        .1;
    if sm_b64.is_empty() {
        return None;
    }
    let decoded_bytes = from_base64_bytes(sm_b64)?;
    let json_str = String::from_utf8(decoded_bytes).ok()?;
    parse_source_map_json(&json_str)
}

fn decode_mappings(mappings: &str) -> Vec<Vec<DecodedSegment>> {
    if mappings.is_empty() {
        return Vec::new();
    }

    let mut lines_out = Vec::new();
    let mut src_idx: isize = 0;
    let mut src_line0: isize = 0;
    let mut src_col0: isize = 0;
    let mut name_idx: isize = 0;

    for line_str in mappings.split(';') {
        let mut line_segments = Vec::new();
        let mut gen_col0: isize = 0;

        if !line_str.is_empty() {
            for seg_str in line_str.split(',') {
                if seg_str.is_empty() {
                    continue;
                }
                let fields = decode_vlq_segment(seg_str);
                if fields.is_empty() {
                    continue;
                }
                gen_col0 += fields[0];
                let source = if fields.len() >= 4 {
                    src_idx += fields[1];
                    src_line0 += fields[2];
                    src_col0 += fields[3];
                    if fields.len() >= 5 {
                        name_idx += fields[4];
                    }
                    let _ = name_idx;
                    Some((src_idx as usize, src_line0 as usize, src_col0 as usize))
                } else {
                    None
                };
                line_segments.push(DecodedSegment {
                    gen_col0: gen_col0 as usize,
                    source,
                });
            }
        }
        // Ensure segments are ordered by generated column for greatest-lower-bound lookup.
        line_segments.sort_by_key(|s| s.gen_col0);
        lines_out.push(line_segments);
    }

    lines_out
}

fn decode_vlq_segment(seg: &str) -> Vec<isize> {
    let bytes = seg.as_bytes();
    let mut idx = 0;
    let mut values = Vec::with_capacity(4);

    while idx < bytes.len() {
        let mut vlq: usize = 0;
        let mut shift: usize = 0;
        loop {
            assert!(idx < bytes.len(), "Unexpected end of Base64 VLQ segment");
            let digit = from_base64_digit(bytes[idx]).expect("Invalid Base64 VLQ digit") as usize;
            idx += 1;
            let continuation = (digit & 32) != 0;
            vlq |= (digit & 31) << shift;
            shift += 5;
            if !continuation {
                break;
            }
        }
        let is_negative = (vlq & 1) == 1;
        let magnitude = (vlq >> 1) as isize;
        values.push(if is_negative { -magnitude } else { magnitude });
    }

    values
}

fn from_base64_digit(byte: u8) -> Option<u8> {
    match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

fn from_base64_bytes(b64: &str) -> Option<Vec<u8>> {
    let clean: Vec<u8> = b64
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if clean.is_empty() {
        return Some(Vec::new());
    }
    if !clean.len().is_multiple_of(4) {
        return None;
    }

    let mut out = Vec::with_capacity((clean.len() / 4) * 3);
    for chunk in clean.as_chunks::<4>().0 {
        let d0 = from_base64_digit(chunk[0])?;
        let d1 = from_base64_digit(chunk[1])?;
        out.push((d0 << 2) | (d1 >> 4));

        if chunk[2] != b'=' {
            let d2 = from_base64_digit(chunk[2])?;
            out.push(((d1 & 0x0f) << 4) | (d2 >> 2));
            if chunk[3] != b'=' {
                let d3 = from_base64_digit(chunk[3])?;
                out.push(((d2 & 0x03) << 6) | d3);
            }
        }
    }
    Some(out)
}

// ============================================================================
// Minimal RFC 8259 JSON parser for SourceMap v3 objects
// ============================================================================

struct JsonCursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonCursor<'a> {
    const fn new(s: &'a str) -> Self {
        Self {
            bytes: s.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }

    fn expect_byte(&mut self, expected: u8) -> Option<()> {
        self.skip_ws();
        if self.bytes.get(self.pos).copied() == Some(expected) {
            self.pos += 1;
            Some(())
        } else {
            None
        }
    }

    fn parse_string(&mut self) -> Option<String> {
        self.expect_byte(b'"')?;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            self.pos += 1;
            match b {
                b'"' => return Some(out),
                b'\\' => {
                    let esc = *self.bytes.get(self.pos)?;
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
                            let hex = std::str::from_utf8(self.bytes.get(self.pos..self.pos + 4)?)
                                .ok()?;
                            self.pos += 4;
                            let cp = u32::from_str_radix(hex, 16).ok()?;
                            out.push(char::from_u32(cp)?);
                        }
                        _ => return None,
                    }
                }
                _ => {
                    // Rewind 1 byte and read full UTF-8 char
                    let start = self.pos - 1;
                    let rest = std::str::from_utf8(&self.bytes[start..]).ok()?;
                    let ch = rest.chars().next()?;
                    self.pos = start + ch.len_utf8();
                    out.push(ch);
                }
            }
        }
        None
    }

    fn parse_u32(&mut self) -> Option<u32> {
        self.skip_ws();
        let start = self.pos;
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
            self.pos += 1;
        }
        if self.pos == start {
            return None;
        }
        std::str::from_utf8(&self.bytes[start..self.pos])
            .ok()?
            .parse::<u32>()
            .ok()
    }

    fn parse_nullable_string(&mut self) -> Result<Option<String>, ()> {
        if self.peek().ok_or(())? == b'n' {
            if self.bytes.get(self.pos..self.pos + 4) == Some(b"null") {
                self.pos += 4;
                return Ok(None);
            }
            return Err(());
        }
        self.parse_string().map(Some).ok_or(())
    }

    fn parse_string_array(&mut self) -> Option<Vec<String>> {
        self.expect_byte(b'[')?;
        let mut items = Vec::new();
        if self.peek()? == b']' {
            self.pos += 1;
            return Some(items);
        }
        loop {
            items.push(self.parse_string()?);
            match self.peek()? {
                b',' => self.pos += 1,
                b']' => {
                    self.pos += 1;
                    return Some(items);
                }
                _ => return None,
            }
        }
    }

    fn parse_nullable_string_array(&mut self) -> Option<Vec<Option<String>>> {
        self.expect_byte(b'[')?;
        let mut items = Vec::new();
        if self.peek()? == b']' {
            self.pos += 1;
            return Some(items);
        }
        loop {
            items.push(self.parse_nullable_string().ok()?);
            match self.peek()? {
                b',' => self.pos += 1,
                b']' => {
                    self.pos += 1;
                    return Some(items);
                }
                _ => return None,
            }
        }
    }
}

fn parse_source_map_json(json: &str) -> Option<SourceMap> {
    let mut cur = JsonCursor::new(json);
    cur.expect_byte(b'{')?;

    let mut version = 3;
    let mut file = String::new();
    let mut source_root = String::new();
    let mut sources = Vec::new();
    let mut sources_content = Vec::new();
    let mut mappings = String::new();

    if cur.peek()? != b'}' {
        loop {
            let key = cur.parse_string()?;
            cur.expect_byte(b':')?;
            match key.as_str() {
                "version" => version = cur.parse_u32()?,
                "file" => file = cur.parse_string()?,
                "sourceRoot" => source_root = cur.parse_string()?,
                "sources" => sources = cur.parse_string_array()?,
                "sourcesContent" => sources_content = cur.parse_nullable_string_array()?,
                "mappings" => mappings = cur.parse_string()?,
                _ => return None,
            }
            match cur.peek()? {
                b',' => cur.pos += 1,
                b'}' => {
                    break;
                }
                _ => return None,
            }
        }
    }

    Some(SourceMap {
        version,
        file,
        source_root,
        sources,
        sources_content,
        mappings,
    })
}
