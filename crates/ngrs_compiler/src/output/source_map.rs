//! Port of `@angular/compiler/src/output/source_map.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/output/source_map.ts`

use std::fmt::{self, Write as _};

use indexmap::IndexMap;

use crate::util::utf8_encode;

const VERSION: u32 = 3;
const JS_B64_PREFIX: &str = "# sourceMappingURL=data:application/json;base64,";
const B64_DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Error returned when adding invalid mappings to [`SourceMapGenerator`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SourceMapError {
    #[error("A line must be added before mappings can be added")]
    NoCurrentLine,
    #[error("Unknown source file \"{0}\"")]
    UnknownSourceFile(String),
    #[error("The column in the generated code must be provided")]
    MissingColumn,
    #[error("Mapping should be added in output order")]
    MappingOutOfOrder,
    #[error("The source location must be provided when a source url is provided")]
    MissingSourceLocation,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Segment {
    col0: usize,
    source_url: Option<String>,
    source_line0: Option<usize>,
    source_col0: Option<usize>,
}

/// Source Map v3 payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceMap {
    pub version: u32,
    pub file: String,
    pub source_root: String,
    pub sources: Vec<String>,
    pub sources_content: Vec<Option<String>>,
    pub mappings: String,
}

impl SourceMap {
    /// Serializes this [`SourceMap`] to a compact JSON string matching `JSON.stringify` key order.
    pub fn to_json_string(&self) -> String {
        let mut out = String::new();
        out.push_str("{\"file\":");
        write_json_string(&mut out, &self.file);
        let _ = write!(out, ",\"version\":{},\"sourceRoot\":", self.version);
        write_json_string(&mut out, &self.source_root);
        out.push_str(",\"sources\":[");
        for (i, src) in self.sources.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            write_json_string(&mut out, src);
        }
        out.push_str("],\"sourcesContent\":[");
        for (i, content) in self.sources_content.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            match content {
                Some(c) => write_json_string(&mut out, c),
                None => out.push_str("null"),
            }
        }
        out.push_str("],\"mappings\":");
        write_json_string(&mut out, &self.mappings);
        out.push('}');
        out
    }
}

impl fmt::Display for SourceMap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_json_string())
    }
}

fn write_json_string(out: &mut String, s: &str) {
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

/// Incremental Source Map v3 builder.
#[derive(Debug, Clone, Default)]
pub struct SourceMapGenerator {
    file: Option<String>,
    sources_content: IndexMap<String, Option<String>>,
    lines: Vec<Vec<Segment>>,
    last_col0: usize,
    has_mappings: bool,
}

impl SourceMapGenerator {
    pub fn new(file: Option<impl Into<String>>) -> Self {
        Self {
            file: file.map(Into::into),
            sources_content: IndexMap::new(),
            lines: Vec::new(),
            last_col0: 0,
            has_mappings: false,
        }
    }

    /// Registers a source file URL and optional inline content (`None` when loaded via URL).
    pub fn add_source(&mut self, url: impl Into<String>, content: Option<String>) -> &mut Self {
        let url = url.into();
        self.sources_content.entry(url).or_insert(content);
        self
    }

    /// Appends a new generated line.
    pub fn add_line(&mut self) -> &mut Self {
        self.lines.push(Vec::new());
        self.last_col0 = 0;
        self
    }

    /// Adds a source mapping segment to the current generated line.
    pub fn add_mapping(
        &mut self,
        col0: impl Into<Option<usize>>,
        source_url: Option<&str>,
        source_line0: Option<usize>,
        source_col0: Option<usize>,
    ) -> Result<&mut Self, SourceMapError> {
        if self.lines.is_empty() {
            return Err(SourceMapError::NoCurrentLine);
        }
        if let Some(url) = source_url
            && !self.sources_content.contains_key(url)
        {
            return Err(SourceMapError::UnknownSourceFile(url.to_string()));
        }
        let Some(col0) = col0.into() else {
            return Err(SourceMapError::MissingColumn);
        };
        if col0 < self.last_col0 {
            return Err(SourceMapError::MappingOutOfOrder);
        }
        if let Some(url) = source_url
            && !url.is_empty()
            && (source_line0.is_none() || source_col0.is_none())
        {
            return Err(SourceMapError::MissingSourceLocation);
        }

        self.has_mappings = true;
        self.last_col0 = col0;
        if let Some(current_line) = self.lines.last_mut() {
            current_line.push(Segment {
                col0,
                source_url: source_url.map(str::to_owned),
                source_line0,
                source_col0,
            });
        }
        Ok(self)
    }

    /// Materializes the [`SourceMap`] object, or returns `None` if no mappings were recorded.
    pub fn to_json(&self) -> Option<SourceMap> {
        if !self.has_mappings {
            return None;
        }

        let mut sources_index = IndexMap::with_capacity(self.sources_content.len());
        let mut sources = Vec::with_capacity(self.sources_content.len());
        let mut sources_content = Vec::with_capacity(self.sources_content.len());

        for (i, (url, content)) in self.sources_content.iter().enumerate() {
            sources_index.insert(url.as_str(), i);
            sources.push(url.clone());
            // Match JS `this.sourcesContent.get(url) || null`
            sources_content.push(content.as_deref().filter(|s| !s.is_empty()).map(str::to_owned));
        }

        let mut mappings = String::new();
        let mut last_source_index: isize = 0;
        let mut last_source_line0: isize = 0;
        let mut last_source_col0: isize = 0;

        for (line_idx, segments) in self.lines.iter().enumerate() {
            if line_idx > 0 {
                mappings.push(';');
            }
            let mut last_col0: isize = 0;

            for (seg_idx, segment) in segments.iter().enumerate() {
                if seg_idx > 0 {
                    mappings.push(',');
                }
                let col0 = segment.col0 as isize;
                mappings.push_str(&to_base64_vlq(col0 - last_col0));
                last_col0 = col0;

                if let Some(url) = segment.source_url.as_deref() {
                    let src_idx = sources_index[url] as isize;
                    mappings.push_str(&to_base64_vlq(src_idx - last_source_index));
                    last_source_index = src_idx;

                    let src_line0 = segment.source_line0.unwrap_or(0) as isize;
                    mappings.push_str(&to_base64_vlq(src_line0 - last_source_line0));
                    last_source_line0 = src_line0;

                    let src_col0 = segment.source_col0.unwrap_or(0) as isize;
                    mappings.push_str(&to_base64_vlq(src_col0 - last_source_col0));
                    last_source_col0 = src_col0;
                }
            }
        }

        Some(SourceMap {
            file: self.file.clone().unwrap_or_default(),
            version: VERSION,
            source_root: String::new(),
            sources,
            sources_content,
            mappings,
        })
    }

    /// Formats the source map as an inline `//# sourceMappingURL=data:application/json;base64,...`
    /// comment, or returns an empty string if no mappings were recorded.
    pub fn to_js_comment(&self) -> String {
        match self.to_json() {
            Some(sm) => format!("//{JS_B64_PREFIX}{}", to_base64_string(&sm.to_json_string())),
            None => String::new(),
        }
    }
}

/// Encodes `value` as a UTF-8 Base64 string.
pub fn to_base64_string(value: &str) -> String {
    let encoded = utf8_encode(value);
    let mut b64 = String::with_capacity(encoded.len().div_ceil(3) * 4);
    let mut i = 0;
    while i < encoded.len() {
        let i1 = encoded[i];
        i += 1;
        let i2 = if i < encoded.len() {
            let b = encoded[i];
            i += 1;
            Some(b)
        } else {
            None
        };
        let i3 = if i < encoded.len() {
            let b = encoded[i];
            i += 1;
            Some(b)
        } else {
            None
        };

        b64.push(to_base64_digit((i1 >> 2) as usize));
        b64.push(to_base64_digit(
            (((i1 & 3) << 4) | i2.map_or(0, |b| b >> 4)) as usize,
        ));
        match i2 {
            None => b64.push('='),
            Some(b2) => {
                b64.push(to_base64_digit(
                    (((b2 & 15) << 2) | i3.map_or(0, |b| b >> 6)) as usize,
                ));
            }
        }
        match (i2, i3) {
            (Some(_), Some(b3)) => b64.push(to_base64_digit((b3 & 63) as usize)),
            _ => b64.push('='),
        }
    }
    b64
}

/// Encodes a signed integer as a Base64 VLQ string according to the Source Map v3 specification.
pub fn to_base64_vlq(value: isize) -> String {
    let mut vlq: usize = if value < 0 {
        ((value.unsigned_abs()) << 1) + 1
    } else {
        (value as usize) << 1
    };

    let mut out = String::new();
    loop {
        let mut digit = vlq & 31;
        vlq >>= 5;
        if vlq > 0 {
            digit |= 32;
        }
        out.push(to_base64_digit(digit));
        if vlq == 0 {
            break;
        }
    }
    out
}

fn to_base64_digit(value: usize) -> char {
    assert!(value < 64, "Can only encode value in the range [0, 63]");
    B64_DIGITS[value] as char
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_valid_source_map_mappings_matching_angular_spec() {
        let mut map = SourceMapGenerator::new(Some("out.js"));
        map.add_source("a.js", None)
            .add_line()
            .add_mapping(0, Some("a.js"), Some(0), Some(0))
            .unwrap()
            .add_mapping(4, Some("a.js"), Some(0), Some(6))
            .unwrap()
            .add_mapping(5, Some("a.js"), Some(0), Some(7))
            .unwrap()
            .add_mapping(8, Some("a.js"), Some(0), Some(22))
            .unwrap()
            .add_mapping(9, Some("a.js"), Some(0), Some(23))
            .unwrap()
            .add_mapping(10, Some("a.js"), Some(0), Some(24))
            .unwrap()
            .add_line()
            .add_mapping(0, Some("a.js"), Some(1), Some(0))
            .unwrap()
            .add_mapping(4, Some("a.js"), Some(1), Some(6))
            .unwrap()
            .add_mapping(5, Some("a.js"), Some(1), Some(7))
            .unwrap()
            .add_mapping(8, Some("a.js"), Some(1), Some(10))
            .unwrap()
            .add_mapping(9, Some("a.js"), Some(1), Some(11))
            .unwrap()
            .add_mapping(10, Some("a.js"), Some(1), Some(12))
            .unwrap()
            .add_line()
            .add_mapping(0, Some("a.js"), Some(3), Some(0))
            .unwrap()
            .add_mapping(2, Some("a.js"), Some(3), Some(2))
            .unwrap()
            .add_mapping(3, Some("a.js"), Some(3), Some(3))
            .unwrap()
            .add_mapping(10, Some("a.js"), Some(3), Some(10))
            .unwrap()
            .add_mapping(11, Some("a.js"), Some(3), Some(11))
            .unwrap()
            .add_mapping(21, Some("a.js"), Some(3), Some(11))
            .unwrap()
            .add_mapping(22, Some("a.js"), Some(3), Some(12))
            .unwrap()
            .add_line()
            .add_mapping(4, Some("a.js"), Some(4), Some(4))
            .unwrap()
            .add_mapping(11, Some("a.js"), Some(4), Some(11))
            .unwrap()
            .add_mapping(12, Some("a.js"), Some(4), Some(12))
            .unwrap()
            .add_mapping(15, Some("a.js"), Some(4), Some(15))
            .unwrap()
            .add_mapping(16, Some("a.js"), Some(4), Some(16))
            .unwrap()
            .add_mapping(21, Some("a.js"), Some(4), Some(21))
            .unwrap()
            .add_mapping(22, Some("a.js"), Some(4), Some(22))
            .unwrap()
            .add_mapping(23, Some("a.js"), Some(4), Some(23))
            .unwrap()
            .add_line()
            .add_mapping(0, Some("a.js"), Some(5), Some(0))
            .unwrap()
            .add_mapping(1, Some("a.js"), Some(5), Some(1))
            .unwrap()
            .add_mapping(2, Some("a.js"), Some(5), Some(2))
            .unwrap()
            .add_mapping(3, Some("a.js"), Some(5), Some(2))
            .unwrap();

        let json = map.to_json().expect("source map should exist");
        assert_eq!(
            json.mappings,
            "AAAA,IAAM,CAAC,GAAe,CAAC,CAAC;AACxB,IAAM,CAAC,GAAG,CAAC,CAAC;AAEZ,EAAE,CAAC,OAAO,CAAC,UAAA,CAAC;IACR,OAAO,CAAC,GAAG,CAAC,KAAK,CAAC,CAAC;AACvB,CAAC,CAAC,CAAA"
        );
    }

    #[test]
    fn includes_files_deduped_and_inline_js_comment() {
        let mut smg = SourceMapGenerator::new(Some("out.js"));
        smg.add_source("inline.ts", Some("inline".to_string()))
            .add_source("inline.ts", Some("ignored".to_string()))
            .add_source("url.ts", None)
            .add_line()
            .add_mapping(0, Some("inline.ts"), Some(0), Some(0))
            .unwrap();

        let sm = smg.to_json().expect("source map should exist");
        assert_eq!(sm.file, "out.js");
        assert_eq!(sm.version, 3);
        assert_eq!(sm.sources, vec!["inline.ts", "url.ts"]);
        assert_eq!(
            sm.sources_content,
            vec![Some("inline".to_string()), None]
        );

        let comment = smg.to_js_comment();
        let expected_b64 = to_base64_string(&sm.to_json_string());
        assert_eq!(
            comment,
            format!("//# sourceMappingURL=data:application/json;base64,{expected_b64}")
        );
    }

    #[test]
    fn returns_none_and_empty_comment_when_no_mappings() {
        let mut smg = SourceMapGenerator::new(Some("out.js"));
        smg.add_source("inline.ts", Some("inline".to_string()))
            .add_line();
        assert_eq!(smg.to_json(), None);
        assert_eq!(smg.to_js_comment(), "");
    }

    #[test]
    fn encodes_base64_and_vlq_values() {
        let cases = [
            ("", ""),
            ("a", "YQ=="),
            ("Foo", "Rm9v"),
            ("Foo1", "Rm9vMQ=="),
            ("Foo12", "Rm9vMTI="),
            ("Foo123", "Rm9vMTIz"),
        ];
        for (src, expected) in cases {
            assert_eq!(to_base64_string(src), expected);
        }

        assert_eq!(to_base64_vlq(0), "A");
        assert_eq!(to_base64_vlq(1), "C");
        assert_eq!(to_base64_vlq(-1), "D");
        assert_eq!(to_base64_vlq(15), "e");
        assert_eq!(to_base64_vlq(-15), "f");
        assert_eq!(to_base64_vlq(16), "gB");
    }

    #[test]
    fn validates_mapping_errors() {
        let mut g1 = SourceMapGenerator::new(Some("out.js"));
        g1.add_source("in.js", None).add_line();
        g1.add_mapping(10, Some("in.js"), Some(0), Some(0)).unwrap();
        assert_eq!(
            g1.add_mapping(0, Some("in.js"), Some(0), Some(0))
                .unwrap_err(),
            SourceMapError::MappingOutOfOrder
        );

        let mut g2 = SourceMapGenerator::new(Some("out.js"));
        g2.add_source("in.js", None);
        assert_eq!(
            g2.add_mapping(0, Some("in.js"), Some(0), Some(0))
                .unwrap_err(),
            SourceMapError::NoCurrentLine
        );

        let mut g3 = SourceMapGenerator::new(Some("out.js"));
        g3.add_source("in.js", None).add_line();
        assert_eq!(
            g3.add_mapping(0, Some("in_.js"), Some(0), Some(0))
                .unwrap_err(),
            SourceMapError::UnknownSourceFile("in_.js".to_string())
        );

        let mut g4 = SourceMapGenerator::new(Some("out.js"));
        g4.add_source("in.js", None).add_line();
        assert_eq!(
            g4.add_mapping(0, Some("in.js"), None, None).unwrap_err(),
            SourceMapError::MissingSourceLocation
        );
        assert_eq!(
            g4.add_mapping(0, Some("in.js"), Some(0), None).unwrap_err(),
            SourceMapError::MissingSourceLocation
        );
    }
}
