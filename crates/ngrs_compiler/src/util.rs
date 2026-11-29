//! Port of `@angular/compiler/src/parse_util.ts` and `@angular/compiler/src/util.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/parse_util.ts`
//! Reference: `_submodules/angular/packages/compiler/src/util.ts`

use std::fmt;
use std::sync::Arc;

#[allow(unused_imports)]
use crate::chars;

// ============================================================================
// parse_util.ts
// ============================================================================

/// Represents a source file being parsed.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ParseSourceFile {
    pub content: String,
    pub url: String,
}

impl ParseSourceFile {
    /// Creates a new [`ParseSourceFile`] from source content and URL.
    pub fn new(content: impl Into<String>, url: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            url: url.into(),
        }
    }
}

/// Source code context around a [`ParseLocation`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseContext {
    pub before: String,
    pub after: String,
}

/// A 0-based position (byte offset, line, and column) within a [`ParseSourceFile`].
#[derive(Debug, Clone)]
pub struct ParseLocation {
    pub file: Arc<ParseSourceFile>,
    pub offset: usize,
    pub line: u32,
    pub col: u32,
}

impl PartialEq for ParseLocation {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.offset == other.offset
            && self.line == other.line
            && self.col == other.col
            && (Arc::ptr_eq(&self.file, &other.file) || *self.file == *other.file)
    }
}

impl Eq for ParseLocation {}

impl std::hash::Hash for ParseLocation {
    #[inline]
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.offset.hash(state);
        self.line.hash(state);
        self.col.hash(state);
        self.file.content.len().hash(state);
        self.file.url.len().hash(state);
    }
}

impl ParseLocation {
    /// Creates a new [`ParseLocation`].
    #[inline]
    pub fn new(file: Arc<ParseSourceFile>, offset: usize, line: usize, col: usize) -> Self {
        Self {
            file,
            offset,
            line: line as u32,
            col: col as u32,
        }
    }

    /// Returns a new [`ParseLocation`] shifted by `delta` bytes, updating `line` and `col`.
    #[must_use]
    pub fn move_by(&self, mut delta: isize) -> Self {
        let bytes = self.file.content.as_bytes();
        let len = bytes.len();
        let mut offset = self.offset.min(len);
        let mut line = self.line as usize;
        let mut col = self.col as usize;

        while offset > 0 && delta < 0 {
            offset -= 1;
            delta += 1;
            if bytes[offset] == b'\n' {
                line = line.saturating_sub(1);
                let prior_line = bytes[..offset.saturating_sub(1)]
                    .iter()
                    .rposition(|&b| b == b'\n');
                col = match prior_line {
                    Some(pos) if pos > 0 => offset - pos,
                    _ => offset,
                };
            } else {
                col = col.saturating_sub(1);
            }
        }

        while offset < len && delta > 0 {
            let ch = bytes[offset];
            offset += 1;
            delta -= 1;
            if ch == b'\n' {
                line += 1;
                col = 0;
            } else {
                col += 1;
            }
        }

        Self::new(Arc::clone(&self.file), offset, line, col)
    }

    /// Returns the source around this location, up to `max_chars` characters or `max_lines`
    /// newlines on each side.
    pub fn get_context(&self, max_chars: usize, max_lines: usize) -> Option<ParseContext> {
        let content = &self.file.content;
        if content.is_empty() {
            return Some(ParseContext {
                before: String::new(),
                after: String::new(),
            });
        }

        let len = content.len();
        let clamped_offset = clamp_to_char_boundary(content, self.offset.min(len));
        let last_char_start = content
            .char_indices()
            .next_back()
            .map_or(0, |(idx, _)| idx);

        let mut start_offset = if clamped_offset >= len {
            last_char_start
        } else {
            clamped_offset
        };
        let mut end_offset = start_offset;

        let mut ctx_chars = 0;
        let mut ctx_lines = 0;
        while ctx_chars < max_chars && start_offset > 0 {
            if let Some((prev_idx, ch)) = content[..start_offset].char_indices().next_back() {
                start_offset = prev_idx;
                ctx_chars += 1;
                if ch == '\n' {
                    ctx_lines += 1;
                    if ctx_lines == max_lines {
                        break;
                    }
                }
            } else {
                break;
            }
        }

        ctx_chars = 0;
        ctx_lines = 0;
        while ctx_chars < max_chars && end_offset < last_char_start {
            let mut iter = content[end_offset..].char_indices();
            let _ = iter.next();
            if let Some((rel_next, next_ch)) = iter.next() {
                end_offset += rel_next;
                ctx_chars += 1;
                if next_ch == '\n' {
                    ctx_lines += 1;
                    if ctx_lines == max_lines {
                        break;
                    }
                }
            } else {
                break;
            }
        }

        let after_end = end_offset
            + content[end_offset..]
                .chars()
                .next()
                .map_or(0, char::len_utf8);

        Some(ParseContext {
            before: content[start_offset..clamped_offset].to_string(),
            after: content[clamped_offset..after_end].to_string(),
        })
    }
}

fn clamp_to_char_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

impl fmt::Display for ParseLocation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}@{}:{}", self.file.url, self.line, self.col)
    }
}

/// Inner payload of [`ParseSourceSpan`], heap-shared via [`Arc`] so `ParseSourceSpan` and
/// `Option<ParseSourceSpan>` occupy 8 bytes instead of 120 bytes across all AST and IR nodes.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ParseSourceSpanInner {
    /// The location of the start of the span (having skipped leading trivia).
    pub start: ParseLocation,
    /// The location of the end of the span.
    pub end: ParseLocation,
    /// The start of the token without skipping the leading trivia.
    pub full_start: ParseLocation,
    /// Additional information (such as identifier names) associated with the span.
    pub details: Option<String>,
}

/// Holds information about spans of tokens/nodes captured during lexing/parsing of text.
#[derive(Clone)]
pub struct ParseSourceSpan(Arc<ParseSourceSpanInner>);

impl std::ops::Deref for ParseSourceSpan {
    type Target = ParseSourceSpanInner;

    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::ops::DerefMut for ParseSourceSpan {
    #[inline]
    fn deref_mut(&mut self) -> &mut Self::Target {
        Arc::make_mut(&mut self.0)
    }
}

impl fmt::Debug for ParseSourceSpan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&*self.0, f)
    }
}

impl PartialEq for ParseSourceSpan {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || *self.0 == *other.0
    }
}

impl Eq for ParseSourceSpan {}

impl std::hash::Hash for ParseSourceSpan {
    #[inline]
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.start.offset.hash(state);
        self.0.end.offset.hash(state);
        self.0.full_start.offset.hash(state);
        self.0.start.file.content.len().hash(state);
        self.0.details.hash(state);
    }
}

impl ParseSourceSpan {
    /// Creates a new [`ParseSourceSpan`] with `full_start` defaulting to `start` and `details`
    /// set to `None`.
    #[inline]
    pub fn new(start: ParseLocation, end: ParseLocation) -> Self {
        let full_start = start.clone();
        Self(Arc::new(ParseSourceSpanInner {
            start,
            end,
            full_start,
            details: None,
        }))
    }

    /// Creates a new [`ParseSourceSpan`] with explicit `full_start` and `details`.
    #[inline]
    pub fn with_full_start(
        start: ParseLocation,
        end: ParseLocation,
        full_start: ParseLocation,
        details: Option<String>,
    ) -> Self {
        Self(Arc::new(ParseSourceSpanInner {
            start,
            end,
            full_start,
            details,
        }))
    }

    /// Returns a shared empty synthetic [`ParseSourceSpan`] without allocating a new
    /// [`ParseSourceFile`] on every call.
    pub fn empty() -> Self {
        static EMPTY: std::sync::OnceLock<ParseSourceSpan> = std::sync::OnceLock::new();
        EMPTY
            .get_or_init(|| {
                let file = Arc::new(ParseSourceFile::new(String::new(), String::new()));
                let loc = ParseLocation::new(file, 0, 0, 0);
                Self::new(loc.clone(), loc)
            })
            .clone()
    }
}

impl fmt::Display for ParseSourceSpan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let content = &self.start.file.content;
        let start = clamp_to_char_boundary(content, self.start.offset);
        let end = clamp_to_char_boundary(content, self.end.offset);
        if start <= end {
            f.write_str(&content[start..end])
        } else {
            Ok(())
        }
    }
}

/// Severity level of a [`ParseError`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ParseErrorLevel {
    Warning,
    #[default]
    Error,
}

impl fmt::Display for ParseErrorLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Warning => f.write_str("WARNING"),
            Self::Error => f.write_str("ERROR"),
        }
    }
}

/// Error produced during lexing or parsing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    /// Location of the error.
    pub span: ParseSourceSpan,
    /// Error message.
    pub msg: String,
    /// Severity level of the error.
    pub level: ParseErrorLevel,
    /// Optional underlying error description that caused this error to surface.
    pub related_error: Option<String>,
}

impl ParseError {
    /// Creates a new [`ParseError`] with [`ParseErrorLevel::Error`].
    pub fn new(span: ParseSourceSpan, msg: impl Into<String>) -> Self {
        Self {
            span,
            msg: msg.into(),
            level: ParseErrorLevel::Error,
            related_error: None,
        }
    }

    /// Creates a new [`ParseError`] with an explicit [`ParseErrorLevel`].
    pub fn with_level(
        span: ParseSourceSpan,
        msg: impl Into<String>,
        level: ParseErrorLevel,
    ) -> Self {
        Self {
            span,
            msg: msg.into(),
            level,
            related_error: None,
        }
    }

    /// Creates a new [`ParseError`] with an explicit level and related error message.
    pub fn with_related_error(
        span: ParseSourceSpan,
        msg: impl Into<String>,
        level: ParseErrorLevel,
        related_error: Option<String>,
    ) -> Self {
        Self {
            span,
            msg: msg.into(),
            level,
            related_error,
        }
    }

    /// Formats the error message along with surrounding source context.
    pub fn contextual_message(&self) -> String {
        match self.span.start.get_context(100, 3) {
            Some(ctx) => format!(
                "{} (\"{}[{} ->]{}\")",
                self.msg, ctx.before, self.level, ctx.after
            ),
            None => self.msg.clone(),
        }
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ctx_msg = self.contextual_message();
        match &self.span.details {
            Some(details) if !details.is_empty() => {
                write!(f, "{ctx_msg}: {}, {details}", self.span.start)
            }
            _ => write!(f, "{ctx_msg}: {}", self.span.start),
        }
    }
}

impl std::error::Error for ParseError {}

/// Generates a [`ParseSourceSpan`] object for a given R3 type in JIT mode.
pub fn r3_jit_type_source_span(
    kind: &str,
    type_name: &str,
    source_url: &str,
) -> ParseSourceSpan {
    let source_file_name = format!("in {kind} {type_name} in {source_url}");
    let source_file = Arc::new(ParseSourceFile::new(String::new(), source_file_name));
    ParseSourceSpan::new(
        ParseLocation::new(Arc::clone(&source_file), 0, 0, 0),
        ParseLocation::new(source_file, 0, 0, 0),
    )
}

/// Replaces all non-word characters (`\W`) with underscores (`_`).
pub fn sanitize_identifier(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

// ============================================================================
// util.ts
// ============================================================================

/// Converts a dash-case string (matching `/-+([a-z0-9])/g`) to camelCase.
pub fn dash_case_to_camel_case(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut dash_count = 0usize;

    for ch in input.chars() {
        if ch == '-' {
            dash_count += 1;
        } else if dash_count > 0 && (ch.is_ascii_lowercase() || ch.is_ascii_digit()) {
            out.push(ch.to_ascii_uppercase());
            dash_count = 0;
        } else {
            for _ in 0..dash_count {
                out.push('-');
            }
            dash_count = 0;
            out.push(ch);
        }
    }

    for _ in 0..dash_count {
        out.push('-');
    }

    out
}

/// Splits `input` at the first `:` character, trimming both halves, or returns `default_values`
/// if `:` is not present.
pub fn split_at_colon<'a>(
    input: &'a str,
    default_values: [Option<&'a str>; 2],
) -> [Option<&'a str>; 2] {
    split_at(input, ':', default_values)
}

/// Splits `input` at the first `.` character, trimming both halves, or returns `default_values`
/// if `.` is not present.
pub fn split_at_period<'a>(
    input: &'a str,
    default_values: [Option<&'a str>; 2],
) -> [Option<&'a str>; 2] {
    split_at(input, '.', default_values)
}

fn split_at<'a>(
    input: &'a str,
    character: char,
    default_values: [Option<&'a str>; 2],
) -> [Option<&'a str>; 2] {
    match input.find(character) {
        Some(idx) => {
            let (before, after) = input.split_at(idx);
            [
                Some(before.trim()),
                Some(after[character.len_utf8()..].trim()),
            ]
        }
        None => default_values,
    }
}

/// Identity helper corresponding to TypeScript's `noUndefined`.
#[inline]
pub fn no_undefined<T>(val: Option<T>) -> Option<T> {
    val
}

/// Escapes characters that have a special meaning in Regular Expressions.
pub fn escape_reg_exp(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if matches!(
            ch,
            '.' | '*'
                | '+'
                | '?'
                | '^'
                | '='
                | '!'
                | ':'
                | '$'
                | '{'
                | '}'
                | '('
                | ')'
                | '|'
                | '['
                | ']'
                | '/'
                | '\\'
        ) {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

/// A single UTF-8 byte.
pub type Byte = u8;

/// Encodes UTF-16 code units into WTF-8 / UTF-8 bytes, matching Angular's `utf8Encode`
/// (including unpaired high/low surrogate halves `0xD800..=0xDFFF`).
pub fn utf8_encode_utf16(units: &[u16]) -> Vec<Byte> {
    let mut encoded = Vec::with_capacity(units.len());
    let mut index = 0;
    while index < units.len() {
        let mut code_point = u32::from(units[index]);

        // Decode surrogate pair
        // see https://mathiasbynens.be/notes/javascript-encoding#surrogate-formulae
        if (0xD800..=0xDBFF).contains(&code_point) && index + 1 < units.len() {
            let low = u32::from(units[index + 1]);
            if (0xDC00..=0xDFFF).contains(&low) {
                index += 1;
                code_point = ((code_point - 0xD800) << 10) + low - 0xDC00 + 0x10000;
            }
        }

        if code_point <= 0x7F {
            encoded.push(code_point as Byte);
        } else if code_point <= 0x7FF {
            encoded.push((((code_point >> 6) & 0x1F) | 0xC0) as Byte);
            encoded.push(((code_point & 0x3F) | 0x80) as Byte);
        } else if code_point <= 0xFFFF {
            encoded.push(((code_point >> 12) | 0xE0) as Byte);
            encoded.push((((code_point >> 6) & 0x3F) | 0x80) as Byte);
            encoded.push(((code_point & 0x3F) | 0x80) as Byte);
        } else if code_point <= 0x1F_FFFF {
            encoded.push((((code_point >> 18) & 0x07) | 0xF0) as Byte);
            encoded.push((((code_point >> 12) & 0x3F) | 0x80) as Byte);
            encoded.push((((code_point >> 6) & 0x3F) | 0x80) as Byte);
            encoded.push(((code_point & 0x3F) | 0x80) as Byte);
        }

        index += 1;
    }

    encoded
}

/// Encodes a string as UTF-8 bytes.
pub fn utf8_encode(s: &str) -> Vec<Byte> {
    let units: Vec<u16> = s.encode_utf16().collect();
    utf8_encode_utf16(&units)
}

/// Converts a displayable token to a single-line string (truncating at the first newline, if any).
pub fn stringify<T: fmt::Display + ?Sized>(token: &T) -> String {
    let result = token.to_string();
    match result.find('\n') {
        Some(idx) => result[..idx].to_string(),
        None => result,
    }
}

/// Parsed semantic version string.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Version {
    pub full: String,
    pub major: String,
    pub minor: String,
    pub patch: String,
}

impl Version {
    /// Parses a version string such as `"19.0.0"` or `"0.0.0-PLACEHOLDER"`.
    pub fn new(full: impl Into<String>) -> Self {
        let full = full.into();
        let mut parts = full.splitn(3, '.');
        let major = parts.next().unwrap_or_default().to_string();
        let minor = parts.next().unwrap_or_default().to_string();
        let patch = parts.next().unwrap_or_default().to_string();
        Self {
            full,
            major,
            minor,
            patch,
        }
    }
}

/// Change detection strategy mirrored from `@angular/compiler/src/core.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum ChangeDetectionStrategy {
    OnPush = 0,
    #[default]
    Eager = 1,
}

impl ChangeDetectionStrategy {
    pub const DEFAULT: Self = Self::Eager;
}

fn matches_major_version_range(version: &str, min: u32, max: u32) -> bool {
    let Some((major_str, _)) = version.split_once('.') else {
        return false;
    };
    if major_str.is_empty()
        || major_str.starts_with('0')
        || !major_str.bytes().all(|b| b.is_ascii_digit())
    {
        return false;
    }
    major_str
        .parse::<u32>()
        .is_ok_and(|major| (min..=max).contains(&major))
}

/// Returns the default `standalone` flag for JIT compilation for the given Angular version.
pub fn get_jit_standalone_default_for_version(version: &str) -> bool {
    // Angular v2 - v18 default is false; v19+ default is true.
    !matches_major_version_range(version, 1, 18)
}

/// Returns the default [`ChangeDetectionStrategy`] for JIT compilation for the given Angular
/// version.
pub fn get_jit_change_detection_default_for_version(version: &str) -> ChangeDetectionStrategy {
    // Angular v2 - v21 default is Eager; v22+ default is OnPush.
    if matches_major_version_range(version, 1, 21) {
        ChangeDetectionStrategy::Eager
    } else {
        ChangeDetectionStrategy::OnPush
    }
}

/// Namespaces a CSS variable name starting with `--`.
pub fn namespace_css_variable(var_name: &str) -> String {
    if let Some(rest) = var_name.strip_prefix("--global--") {
        format!("--{rest}")
    } else if let Some(rest) = var_name.strip_prefix("--") {
        format!("--%NS%{rest}")
    } else {
        let rest: String = var_name.chars().skip(2).collect();
        format!("--%NS%{rest}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_location_move_by_forward_and_backward() {
        let file = Arc::new(ParseSourceFile::new("abc\ndef\nghi", "test.html"));
        let start = ParseLocation::new(Arc::clone(&file), 0, 0, 0);

        let moved = start.move_by(5);
        assert_eq!(moved.offset, 5);
        assert_eq!(moved.line, 1);
        assert_eq!(moved.col, 1);
        assert_eq!(moved.to_string(), "test.html@1:1");

        let back = moved.move_by(-2);
        assert_eq!(back.offset, 3);
        assert_eq!(back.line, 0);
        assert_eq!(back.col, 3);
    }

    #[test]
    fn parse_location_get_context() {
        let file = Arc::new(ParseSourceFile::new("line1\nline2\nline3", "app.html"));
        let loc = ParseLocation::new(file, 8, 1, 2); // 'n' in line2
        let ctx = loc.get_context(3, 2).expect("context should exist");
        assert_eq!(ctx.before, "\nli");
        assert_eq!(ctx.after, "ne2\n");
    }

    #[test]
    fn parse_location_get_context_empty_and_utf8() {
        let empty = Arc::new(ParseSourceFile::new("", "empty.html"));
        let loc = ParseLocation::new(empty, 0, 0, 0);
        let ctx = loc.get_context(10, 3).expect("context should exist");
        assert_eq!(ctx.before, "");
        assert_eq!(ctx.after, "");

        let utf8 = Arc::new(ParseSourceFile::new("héllo 😀 world", "utf8.html"));
        let offset = "héllo ".len();
        let loc_utf8 = ParseLocation::new(utf8, offset, 0, 6);
        let ctx_utf8 = loc_utf8.get_context(2, 1).expect("context should exist");
        assert_eq!(ctx_utf8.before, "o ");
        assert_eq!(ctx_utf8.after, "😀 w");
    }

    #[test]
    fn parse_source_span_and_error_formatting() {
        let file = Arc::new(ParseSourceFile::new("<div>bad</div>", "comp.html"));
        let start = ParseLocation::new(Arc::clone(&file), 5, 0, 5);
        let end = ParseLocation::new(file, 8, 0, 8);
        let span = ParseSourceSpan::new(start, end);
        assert_eq!(span.to_string(), "bad");

        let err = ParseError::with_level(span, "Unexpected token", ParseErrorLevel::Warning);
        assert_eq!(
            err.contextual_message(),
            "Unexpected token (\"<div>[WARNING ->]bad</div>\")"
        );
        assert_eq!(
            err.to_string(),
            "Unexpected token (\"<div>[WARNING ->]bad</div>\"): comp.html@0:5"
        );
        let _: &dyn std::error::Error = &err;
    }

    #[test]
    fn utility_functions() {
        assert_eq!(dash_case_to_camel_case("foo-bar-baz"), "fooBarBaz");
        assert_eq!(dash_case_to_camel_case("foo--bar"), "fooBar");
        assert_eq!(dash_case_to_camel_case("-webkit-flex"), "WebkitFlex");
        assert_eq!(dash_case_to_camel_case("foo-"), "foo-");
        assert_eq!(dash_case_to_camel_case("foo-1a"), "foo1a");

        assert_eq!(
            split_at_colon(" key : val ", [None, None]),
            [Some("key"), Some("val")]
        );
        assert_eq!(
            split_at_colon("no_colon", [None, Some("no_colon")]),
            [None, Some("no_colon")]
        );
        assert_eq!(
            split_at_period("attr.foo.bar", [None, None]),
            [Some("attr"), Some("foo.bar")]
        );

        assert_eq!(escape_reg_exp("a+b*(c)?[d]/\\"), "a\\+b\\*\\(c\\)\\?\\[d\\]\\/\\\\");
        assert_eq!(utf8_encode("aé"), vec![0x61, 0xc3, 0xa9]);
        assert_eq!(stringify("first\nsecond"), "first");

        let v = Version::new("19.1.2-rc.0");
        assert_eq!(v.major, "19");
        assert_eq!(v.minor, "1");
        assert_eq!(v.patch, "2-rc.0");

        assert!(!get_jit_standalone_default_for_version("18.2.0"));
        assert!(get_jit_standalone_default_for_version("19.0.0"));
        assert_eq!(
            get_jit_change_detection_default_for_version("21.0.0"),
            ChangeDetectionStrategy::Eager
        );
        assert_eq!(
            get_jit_change_detection_default_for_version("22.0.0"),
            ChangeDetectionStrategy::OnPush
        );

        assert_eq!(namespace_css_variable("--foo"), "--%NS%foo");
        assert_eq!(namespace_css_variable("--global--foo"), "--foo");
        assert_eq!(sanitize_identifier("foo-bar$1"), "foo_bar_1");
    }
}
