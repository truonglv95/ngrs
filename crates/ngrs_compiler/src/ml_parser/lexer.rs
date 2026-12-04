//! Port of `@angular/compiler/src/ml_parser/lexer.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/ml_parser/lexer.ts`

use std::sync::Arc;

use crate::ml_parser::entities::decode_entity;
use crate::ml_parser::tags::{TagContentType, TagDefinition};
use crate::ml_parser::tokens::{Token, TokenType};
use crate::util::{ParseError, ParseLocation, ParseSourceFile, ParseSourceSpan};

/// Result of tokenization.
#[derive(Debug, Clone)]
pub struct TokenizeResult {
    pub tokens: Vec<Token>,
    pub errors: Vec<ParseError>,
    pub non_normalized_icu_expressions: Vec<Token>,
}

impl TokenizeResult {
    pub fn new(
        tokens: Vec<Token>,
        errors: Vec<ParseError>,
        non_normalized_icu_expressions: Vec<Token>,
    ) -> Self {
        Self {
            tokens,
            errors,
            non_normalized_icu_expressions,
        }
    }
}

/// Range within a source string for the lexer.
#[derive(Debug, Clone, Copy)]
pub struct LexerRange {
    pub start_pos: usize,
    pub start_line: usize,
    pub start_col: usize,
    pub end_pos: usize,
}

/// Custom interpolation delimiters (e.g., `{{` / `}}`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterpolationConfig {
    pub start: String,
    pub end: String,
}

impl InterpolationConfig {
    pub fn new(start: impl Into<String>, end: impl Into<String>) -> Self {
        Self {
            start: start.into(),
            end: end.into(),
        }
    }
}

impl Default for InterpolationConfig {
    fn default() -> Self {
        Self {
            start: "{{".to_string(),
            end: "}}".to_string(),
        }
    }
}

/// Options that modify how the text is tokenized.
#[derive(Debug, Clone, Default)]
pub struct TokenizeOptions {
    /// Whether to tokenize ICU messages (considered as text nodes when false).
    pub tokenize_expansion_forms: Option<bool>,
    /// The start and end point of the text to parse within the source string.
    pub range: Option<LexerRange>,
    /// Whether the source is a JavaScript escaped string.
    pub escaped_string: Option<bool>,
    /// Whether to normalize line endings in ICU expressions.
    pub i18n_normalize_line_endings_in_icus: Option<bool>,
    /// Characters considered as leading trivia.
    pub leading_trivia_chars: Option<Vec<char>>,
    /// Whether to preserve line endings (don't convert CRLF to LF).
    pub preserve_line_endings: Option<bool>,
    /// Whether to tokenize `@block` syntax (defaults to `true`).
    pub tokenize_blocks: Option<bool>,
    /// Whether to tokenize `@let` syntax (defaults to `true`).
    pub tokenize_let: Option<bool>,
    /// Custom interpolation delimiters (defaults to `{{` / `}}`).
    pub interpolation_config: Option<InterpolationConfig>,
    /// Optional pre-allocated shared [`ParseSourceFile`] (avoids cloning large host files per template).
    pub source_file: Option<Arc<ParseSourceFile>>,
}

/// Tokenize the given source text using the provided tag definition resolver.
pub fn tokenize(
    source: &str,
    url: &str,
    get_tag_definition: &dyn Fn(&str) -> &dyn TagDefinition,
    options: &TokenizeOptions,
) -> TokenizeResult {
    let file = options
        .source_file
        .clone()
        .unwrap_or_else(|| Arc::new(ParseSourceFile::new(source.to_string(), url.to_string())));
    let mut tokenizer = Tokenizer::new(&file, get_tag_definition, options);
    tokenizer.tokenize();
    TokenizeResult::new(
        merge_text_tokens(tokenizer.tokens),
        tokenizer.errors,
        tokenizer.non_normalized_icu_expressions,
    )
}

// ============================================================================
// Character Constants & Helpers (port of `../chars.ts`)
// ============================================================================

const CH_EOF: u32 = 0;
const CH_BSPACE: u32 = 8;
const CH_TAB: u32 = 9;
const CH_LF: u32 = 10;
const CH_VTAB: u32 = 11;
const CH_FF: u32 = 12;
const CH_CR: u32 = 13;
const CH_SPACE: u32 = 32;
const CH_BANG: u32 = 33;
const CH_DQ: u32 = 34;
const CH_HASH: u32 = 35;
const CH_DOLLAR: u32 = 36;
const CH_AMPERSAND: u32 = 38;
const CH_SQ: u32 = 39;
const CH_LPAREN: u32 = 40;
const CH_RPAREN: u32 = 41;
const CH_STAR: u32 = 42;
const CH_COMMA: u32 = 44;
const CH_MINUS: u32 = 45;
const CH_SLASH: u32 = 47;
const CH_0: u32 = 48;
const CH_7: u32 = 55;
const CH_9: u32 = 57;
const CH_COLON: u32 = 58;
const CH_SEMICOLON: u32 = 59;
const CH_LT: u32 = 60;
const CH_EQ: u32 = 61;
const CH_GT: u32 = 62;
const CH_QUESTION: u32 = 63;
const CH_AT: u32 = 64;
const CH_UPPER_A: u32 = 65;
const CH_UPPER_F: u32 = 70;
const CH_UPPER_X: u32 = 88;
const CH_UPPER_Z: u32 = 90;
const CH_LBRACKET: u32 = 91;
const CH_BACKSLASH: u32 = 92;
const CH_RBRACKET: u32 = 93;
const CH_UNDERSCORE: u32 = 95;
const CH_BT: u32 = 96;
const CH_LOWER_A: u32 = 97;
const CH_LOWER_B: u32 = 98;
const CH_LOWER_F: u32 = 102;
const CH_LOWER_N: u32 = 110;
const CH_LOWER_R: u32 = 114;
const CH_LOWER_T: u32 = 116;
const CH_LOWER_U: u32 = 117;
const CH_LOWER_V: u32 = 118;
const CH_LOWER_X: u32 = 120;
const CH_LOWER_Z: u32 = 122;
const CH_LBRACE: u32 = 123;
const CH_RBRACE: u32 = 125;
const CH_NBSP: u32 = 160;

#[inline]
fn is_whitespace(code: u32) -> bool {
    (CH_TAB..=CH_SPACE).contains(&code) || code == CH_NBSP
}

#[inline]
fn is_new_line(code: u32) -> bool {
    code == CH_LF || code == CH_CR
}

#[inline]
fn is_digit(code: u32) -> bool {
    (CH_0..=CH_9).contains(&code)
}

#[inline]
fn is_ascii_letter(code: u32) -> bool {
    (CH_LOWER_A..=CH_LOWER_Z).contains(&code) || (CH_UPPER_A..=CH_UPPER_Z).contains(&code)
}

#[inline]
fn is_ascii_hex_digit(code: u32) -> bool {
    (CH_LOWER_A..=CH_LOWER_F).contains(&code)
        || (CH_UPPER_A..=CH_UPPER_F).contains(&code)
        || is_digit(code)
}

#[inline]
fn is_octal_digit(code: u32) -> bool {
    (CH_0..=CH_7).contains(&code)
}

#[inline]
fn is_quote(code: u32) -> bool {
    code == CH_SQ || code == CH_DQ || code == CH_BT
}

#[inline]
fn is_not_whitespace(code: u32) -> bool {
    !is_whitespace(code) || code == CH_EOF
}

#[inline]
fn is_name_end(code: u32) -> bool {
    is_whitespace(code)
        || code == CH_GT
        || code == CH_LT
        || code == CH_SLASH
        || code == CH_SQ
        || code == CH_DQ
        || code == CH_EQ
        || code == CH_EOF
}

#[inline]
fn is_prefix_end(code: u32) -> bool {
    !is_ascii_letter(code) && !is_digit(code)
}

#[inline]
fn is_digit_entity_end(code: u32) -> bool {
    code == CH_SEMICOLON || code == CH_EOF || !is_ascii_hex_digit(code)
}

#[inline]
fn is_named_entity_end(code: u32) -> bool {
    code == CH_SEMICOLON || code == CH_EOF || !(is_ascii_letter(code) || is_digit(code))
}

#[inline]
fn is_expansion_case_start(peek: u32) -> bool {
    peek != CH_RBRACE
}

#[inline]
fn to_upper_case_char_code(code: u32) -> u32 {
    if (CH_LOWER_A..=CH_LOWER_Z).contains(&code) {
        code - CH_LOWER_A + CH_UPPER_A
    } else {
        code
    }
}

#[inline]
fn compare_char_code_case_insensitive(code1: u32, code2: u32) -> bool {
    to_upper_case_char_code(code1) == to_upper_case_char_code(code2)
}

#[inline]
fn is_block_name_char(code: u32) -> bool {
    is_ascii_letter(code) || is_digit(code) || code == CH_UNDERSCORE
}

#[inline]
fn is_block_parameter_char(code: u32) -> bool {
    code != CH_SEMICOLON && is_not_whitespace(code)
}

#[inline]
fn is_attribute_terminator(code: u32) -> bool {
    code == CH_SLASH || code == CH_GT || code == CH_LT || code == CH_EOF
}

#[inline]
fn code_point_to_char(code: u32) -> char {
    char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER)
}

fn unexpected_character_error_msg(char_code: u32) -> String {
    if char_code == CH_EOF {
        "Unexpected character \"EOF\"".to_string()
    } else {
        format!("Unexpected character \"{}\"", code_point_to_char(char_code))
    }
}

fn unknown_entity_error_msg(entity_src: &str) -> String {
    format!(
        "Unknown entity \"{entity_src}\" - use the \"&#<decimal>;\" or  \"&#x<hex>;\" syntax"
    )
}

#[derive(Debug, Clone, Copy)]
enum CharacterReferenceType {
    Hex,
    Dec,
}

impl CharacterReferenceType {
    fn as_str(self) -> &'static str {
        match self {
            Self::Hex => "hexadecimal",
            Self::Dec => "decimal",
        }
    }
}

fn unparsable_entity_error_msg(ref_type: CharacterReferenceType, entity_str: &str) -> String {
    format!(
        "Unable to parse entity \"{}\" - {} character reference entities must end with \";\"",
        entity_str,
        ref_type.as_str()
    )
}

const SUPPORTED_BLOCKS: &[&str] = &[
    "@if",
    "@else", // Covers `@else if` as well
    "@for",
    "@switch",
    "@case",
    "@default",
    "@empty",
    "@defer",
    "@placeholder",
    "@loading",
    "@boundary",
    "@error",
    "@content",
];

/// Matches `/^first[^\S\r\n]+second/` (horizontal whitespace between two keywords).
fn matches_horizontal_ws_pair(s: &str, first: &str, second: &str) -> bool {
    let Some(rest) = s.strip_prefix(first) else {
        return false;
    };
    let is_horiz_ws = |c: char| (c.is_whitespace() || c == '\u{FEFF}') && c != '\r' && c != '\n';
    let trimmed = rest.trim_start_matches(is_horiz_ws);
    if trimmed.len() == rest.len() {
        // Require at least one horizontal whitespace char
        return false;
    }
    trimmed.starts_with(second)
}

/// Parses leading digits in `radix` like JS `parseInt(str, radix)`.
/// Returns `None` if there are no leading valid digits or if the value exceeds `0x10FFFF`.
fn js_parse_code_point(s: &str, radix: u32) -> Option<u32> {
    let trimmed = s.trim_start();
    let valid_end = trimmed
        .char_indices()
        .find(|&(_, c)| !c.is_digit(radix))
        .map_or(trimmed.len(), |(idx, _)| idx);
    if valid_end == 0 {
        return None;
    }
    let val = u32::from_str_radix(&trimmed[..valid_end], radix).ok()?;
    if val > 0x0010_FFFF {
        return None;
    }
    Some(val)
}

// ============================================================================
// Errors
// ============================================================================

#[derive(Debug, Clone)]
enum LexerError<'a> {
    Parse(ParseError),
    Cursor { msg: String, cursor: Cursor<'a> },
}

// ============================================================================
// Character Cursors
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CursorState {
    peek: u32,
    offset: usize,
    line: usize,
    column: usize,
}

#[derive(Debug, Clone, Copy)]
struct PlainCharacterCursor<'a> {
    file: &'a Arc<ParseSourceFile>,
    input: &'a str,
    end: usize,
    state: CursorState,
}

impl<'a> PlainCharacterCursor<'a> {
    fn new(file: &'a Arc<ParseSourceFile>, range: LexerRange) -> Self {
        let input = file.content.as_str();
        let end = range.end_pos.min(input.len());
        let start_pos = range.start_pos.min(end);
        Self {
            file,
            input,
            end,
            state: CursorState {
                peek: u32::MAX,
                offset: start_pos,
                line: range.start_line,
                column: range.start_col,
            },
        }
    }

    #[inline]
    fn peek(&self) -> u32 {
        self.state.peek
    }

    #[inline]
    fn chars_left(&self) -> usize {
        self.end.saturating_sub(self.state.offset)
    }

    #[inline]
    fn diff(&self, other: &Self) -> isize {
        self.state.offset as isize - other.state.offset as isize
    }

    fn init(&mut self) {
        let mut state = self.state;
        self.update_peek(&mut state);
        self.state = state;
    }

    fn advance(&mut self) -> Result<(), LexerError<'a>> {
        let mut state = self.state;
        let res = self.advance_state(&mut state);
        self.state = state;
        res
    }

    fn get_chars(&self, start: &Self) -> String {
        self.input[start.state.offset..self.state.offset].to_string()
    }

    #[inline]
    fn char_at(&self, pos: usize) -> (u32, usize) {
        if pos >= self.end {
            return (CH_EOF, 0);
        }
        let b = self.input.as_bytes()[pos];
        if b < 0x80 {
            return (b as u32, 1);
        }
        if let Some(ch) = self.input[pos..self.end].chars().next() {
            (ch as u32, ch.len_utf8())
        } else {
            (CH_EOF, 0)
        }
    }

    #[inline]
    fn advance_state(&mut self, state: &mut CursorState) -> Result<(), LexerError<'a>> {
        if state.offset >= self.end {
            self.state = *state;
            return Err(LexerError::Cursor {
                msg: "Unexpected character \"EOF\"".to_string(),
                cursor: Cursor::Plain(*self),
            });
        }
        let b = self.input.as_bytes()[state.offset];
        let (current_char, char_len) = if b < 0x80 {
            (b as u32, 1)
        } else {
            self.char_at(state.offset)
        };
        if current_char == CH_LF {
            state.line += 1;
            state.column = 0;
        } else if !is_new_line(current_char) {
            state.column += 1;
        }
        state.offset += char_len;
        self.update_peek(state);
        Ok(())
    }

    #[inline]
    fn update_peek(&self, state: &mut CursorState) {
        if state.offset >= self.end {
            state.peek = CH_EOF;
        } else {
            let b = self.input.as_bytes()[state.offset];
            if b < 0x80 {
                state.peek = b as u32;
            } else {
                state.peek = self.char_at(state.offset).0;
            }
        }
    }

    fn location_from_cursor(&self, cursor: &Self) -> ParseLocation {
        ParseLocation::new(
            Arc::clone(cursor.file),
            cursor.state.offset,
            cursor.state.line,
            cursor.state.column,
        )
    }
}

#[derive(Debug, Clone, Copy)]
struct EscapedCharacterCursor<'a> {
    base: PlainCharacterCursor<'a>,
    internal_state: CursorState,
}

impl<'a> EscapedCharacterCursor<'a> {
    fn new(file: &'a Arc<ParseSourceFile>, range: LexerRange) -> Self {
        let base = PlainCharacterCursor::new(file, range);
        let internal_state = base.state;
        Self {
            base,
            internal_state,
        }
    }

    #[inline]
    fn peek(&self) -> u32 {
        self.base.state.peek
    }

    #[inline]
    fn chars_left(&self) -> usize {
        self.base.chars_left()
    }

    #[inline]
    fn diff(&self, other: &Self) -> isize {
        self.base.diff(&other.base)
    }

    fn init(&mut self) -> Result<(), LexerError<'a>> {
        self.base.init();
        self.internal_state = self.base.state;
        self.process_escape_sequence()
    }

    fn advance(&mut self) -> Result<(), LexerError<'a>> {
        self.base.state = self.internal_state;
        if let Err(err) = self.base.advance() {
            self.internal_state = self.base.state;
            if let LexerError::Cursor { msg, .. } = err {
                return Err(LexerError::Cursor {
                    msg,
                    cursor: Cursor::Escaped(*self),
                });
            }
            return Err(err);
        }
        self.internal_state = self.base.state;
        self.process_escape_sequence()
    }

    fn advance_internal(&mut self) -> Result<(), LexerError<'a>> {
        let mut internal = self.internal_state;
        if internal.offset >= self.base.end {
            self.base.state = internal;
            self.internal_state = internal;
            return Err(LexerError::Cursor {
                msg: "Unexpected character \"EOF\"".to_string(),
                cursor: Cursor::Escaped(*self),
            });
        }
        let _ = self.base.advance_state(&mut internal);
        self.internal_state = internal;
        Ok(())
    }

    fn get_chars(&self, start: &Self) -> String {
        let mut cursor = *start;
        let mut out = String::new();
        while cursor.internal_state.offset < self.internal_state.offset {
            out.push(code_point_to_char(cursor.peek()));
            if cursor.advance().is_err() {
                break;
            }
        }
        out
    }

    fn process_escape_sequence(&mut self) -> Result<(), LexerError<'a>> {
        while self.internal_state.peek == CH_BACKSLASH {
            // Internal state becomes independent of external state
            self.internal_state = self.base.state;

            // Move past the backslash
            self.advance_internal()?;

            let p = self.internal_state.peek;
            if p == CH_LOWER_N {
                self.base.state.peek = CH_LF;
                break;
            } else if p == CH_LOWER_R {
                self.base.state.peek = CH_CR;
                break;
            } else if p == CH_LOWER_V {
                self.base.state.peek = CH_VTAB;
                break;
            } else if p == CH_LOWER_T {
                self.base.state.peek = CH_TAB;
                break;
            } else if p == CH_LOWER_B {
                self.base.state.peek = CH_BSPACE;
                break;
            } else if p == CH_LOWER_F {
                self.base.state.peek = CH_FF;
                break;
            } else if p == CH_LOWER_U {
                // Unicode code-point sequence
                self.advance_internal()?; // advance past `u`
                if self.internal_state.peek == CH_LBRACE {
                    // Variable length Unicode, e.g. `\u{123}`
                    self.advance_internal()?; // advance past `{`
                    let digit_start = *self;
                    let mut length = 0usize;
                    while self.internal_state.peek != CH_RBRACE {
                        self.advance_internal()?;
                        length += 1;
                    }
                    self.base.state.peek = self.decode_hex_digits(digit_start, length)?;
                } else {
                    // Fixed length Unicode, e.g. `\u1234`
                    let digit_start = *self;
                    self.advance_internal()?;
                    self.advance_internal()?;
                    self.advance_internal()?;
                    let code = self.decode_hex_digits(digit_start, 4)?;
                    // Combine UTF-16 surrogate pairs like `\uD83D\uDE00` into a single scalar
                    if (0xD800..=0xDBFF).contains(&code) {
                        let saved = self.internal_state;
                        if let Some(combined) = self.try_consume_low_surrogate(code) {
                            self.base.state.peek = combined;
                            break;
                        }
                        self.internal_state = saved;
                    }
                    self.base.state.peek = code;
                }
                break;
            } else if p == CH_LOWER_X {
                // Hex char code, e.g. `\x2F`
                self.advance_internal()?; // advance past `x`
                let digit_start = *self;
                self.advance_internal()?;
                self.base.state.peek = self.decode_hex_digits(digit_start, 2)?;
                break;
            } else if is_octal_digit(p) {
                // Octal char code, e.g. `\012`
                let mut octal = String::new();
                let mut length = 0usize;
                let mut previous = *self;
                while is_octal_digit(self.internal_state.peek) && length < 3 {
                    previous = *self;
                    octal.push(code_point_to_char(self.internal_state.peek));
                    self.advance_internal()?;
                    length += 1;
                }
                self.base.state.peek = u32::from_str_radix(&octal, 8).unwrap_or(0);
                self.internal_state = previous.internal_state;
                break;
            } else if is_new_line(p) {
                // Line continuation `\` followed by a newline (`\n` or `\r\n` or `\r`)
                self.advance_internal()?;
                if p == CH_CR && self.internal_state.peek == CH_LF {
                    self.advance_internal()?;
                }
                self.base.state = self.internal_state;
                // Loop in case the next character is also an escape sequence
                continue;
            }
            // Escaped normal character
            self.base.state.peek = self.internal_state.peek;
            break;
        }
        Ok(())
    }

    fn try_consume_low_surrogate(&mut self, high: u32) -> Option<u32> {
        self.advance_internal().ok()?;
        if self.internal_state.peek != CH_BACKSLASH {
            return None;
        }
        self.advance_internal().ok()?;
        if self.internal_state.peek != CH_LOWER_U {
            return None;
        }
        self.advance_internal().ok()?;
        let digit_start = *self;
        self.advance_internal().ok()?;
        self.advance_internal().ok()?;
        self.advance_internal().ok()?;
        let low = self.decode_hex_digits(digit_start, 4).ok()?;
        if (0xDC00..=0xDFFF).contains(&low) {
            Some(0x10000 + ((high - 0xD800) << 10) + (low - 0xDC00))
        } else {
            None
        }
    }

    fn decode_hex_digits(
        &self,
        mut start: EscapedCharacterCursor<'a>,
        length: usize,
    ) -> Result<u32, LexerError<'a>> {
        let slice = &self.base.input[start.internal_state.offset..self.base.end];
        let hex: String = slice.chars().take(length).collect();
        if let Some(code) = js_parse_code_point(&hex, 16) {
            Ok(code)
        } else {
            start.base.state = start.internal_state;
            Err(LexerError::Cursor {
                msg: "Invalid hexadecimal escape sequence".to_string(),
                cursor: Cursor::Escaped(start),
            })
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum Cursor<'a> {
    Plain(PlainCharacterCursor<'a>),
    Escaped(EscapedCharacterCursor<'a>),
}

impl<'a> Cursor<'a> {
    fn init(&mut self) -> Result<(), LexerError<'a>> {
        match self {
            Self::Plain(c) => {
                c.init();
                Ok(())
            }
            Self::Escaped(c) => c.init(),
        }
    }

    #[inline]
    fn peek(&self) -> u32 {
        match self {
            Self::Plain(c) => c.peek(),
            Self::Escaped(c) => c.peek(),
        }
    }

    #[inline]
    fn advance(&mut self) -> Result<(), LexerError<'a>> {
        match self {
            Self::Plain(c) => c.advance(),
            Self::Escaped(c) => c.advance(),
        }
    }

    #[inline]
    fn chars_left(&self) -> usize {
        match self {
            Self::Plain(c) => c.chars_left(),
            Self::Escaped(c) => c.chars_left(),
        }
    }

    #[inline]
    fn diff(&self, other: &Self) -> isize {
        match (self, other) {
            (Self::Plain(a), Self::Plain(b)) => a.diff(b),
            (Self::Escaped(a), Self::Escaped(b)) => a.diff(b),
            _ => 0,
        }
    }

    fn get_chars(&self, start: &Self) -> String {
        match (self, start) {
            (Self::Plain(a), Self::Plain(b)) => a.get_chars(b),
            (Self::Escaped(a), Self::Escaped(b)) => a.get_chars(b),
            _ => String::new(),
        }
    }

    fn location(&self) -> ParseLocation {
        match self {
            Self::Plain(c) => c.location_from_cursor(c),
            Self::Escaped(c) => c.base.location_from_cursor(&c.base),
        }
    }

    fn get_span(
        &self,
        start: Option<&Self>,
        leading_trivia: &LeadingTrivia,
    ) -> ParseSourceSpan {
        let orig_start = start.copied().unwrap_or(*self);
        if leading_trivia.is_active() && leading_trivia.contains(orig_start.peek()) {
            let mut trimmed_start = orig_start;
            let mut advanced = false;
            while self.diff(&trimmed_start) > 0 && leading_trivia.contains(trimmed_start.peek()) {
                if trimmed_start.advance().is_err() {
                    break;
                }
                advanced = true;
            }
            if advanced {
                return ParseSourceSpan::with_full_start(
                    trimmed_start.location(),
                    self.location(),
                    orig_start.location(),
                    None,
                );
            }
        }
        ParseSourceSpan::new(orig_start.location(), self.location())
    }
}

enum LeadingTrivia {
    None,
    DefaultWs,
    Custom(Vec<u32>),
}

impl LeadingTrivia {
    #[inline]
    fn contains(&self, code: u32) -> bool {
        match self {
            Self::None => false,
            Self::DefaultWs => matches!(code, CH_SPACE | CH_LF | CH_CR | CH_TAB),
            Self::Custom(v) => v.contains(&code),
        }
    }

    #[inline]
    fn is_active(&self) -> bool {
        !matches!(self, Self::None)
    }
}

struct Tokenizer<'a, 'b, F: ?Sized> {
    cursor: Cursor<'a>,
    get_tag_definition: &'b F,
    tokenize_icu: bool,
    leading_trivia: LeadingTrivia,
    current_token_start: Option<Cursor<'a>>,
    current_token_type: Option<TokenType>,
    expansion_case_stack: Vec<TokenType>,
    in_interpolation: bool,
    preserve_line_endings: bool,
    i18n_normalize_line_endings_in_icus: bool,
    tokenize_blocks: bool,
    tokenize_let: bool,
    interpolation_config: InterpolationConfig,
    interp_start_first: u32,
    interp_end_first: u32,
    interp_is_default: bool,
    tokens: Vec<Token>,
    errors: Vec<ParseError>,
    non_normalized_icu_expressions: Vec<Token>,
}

impl<'a, 'b, F> Tokenizer<'a, 'b, F>
where
    F: ?Sized + Fn(&str) -> &dyn TagDefinition,
{
    fn new(
        file: &'a Arc<ParseSourceFile>,
        get_tag_definition: &'b F,
        options: &TokenizeOptions,
    ) -> Self {
        let tokenize_icu = options.tokenize_expansion_forms.unwrap_or(false);
        let leading_trivia = match options.leading_trivia_chars.as_deref() {
            None | Some([]) => LeadingTrivia::None,
            Some([' ', '\n', '\r', '\t']) => LeadingTrivia::DefaultWs,
            Some(chars) => LeadingTrivia::Custom(chars.iter().map(|&c| c as u32).collect()),
        };
        let range = options.range.unwrap_or(LexerRange {
            start_pos: 0,
            start_line: 0,
            start_col: 0,
            end_pos: file.content.len(),
        });
        let cursor = if options.escaped_string.unwrap_or(false) {
            Cursor::Escaped(EscapedCharacterCursor::new(file, range))
        } else {
            Cursor::Plain(PlainCharacterCursor::new(file, range))
        };
        let interpolation_config = options.interpolation_config.clone().unwrap_or_default();
        let interp_start_first = interpolation_config
            .start
            .chars()
            .next()
            .map_or(u32::MAX, |c| c as u32);
        let interp_end_first = interpolation_config
            .end
            .chars()
            .next()
            .map_or(u32::MAX, |c| c as u32);
        let interp_is_default =
            interpolation_config.start == "{{" && interpolation_config.end == "}}";
        let est_tokens = (range.end_pos.saturating_sub(range.start_pos) / 10).max(16);

        let mut tokenizer = Self {
            cursor,
            get_tag_definition,
            tokenize_icu,
            leading_trivia,
            current_token_start: None,
            current_token_type: None,
            expansion_case_stack: Vec::new(),
            in_interpolation: false,
            preserve_line_endings: options.preserve_line_endings.unwrap_or(false),
            i18n_normalize_line_endings_in_icus: options
                .i18n_normalize_line_endings_in_icus
                .unwrap_or(false),
            tokenize_blocks: options.tokenize_blocks.unwrap_or(true),
            tokenize_let: options.tokenize_let.unwrap_or(true),
            interpolation_config,
            interp_start_first,
            interp_end_first,
            interp_is_default,
            tokens: Vec::with_capacity(est_tokens),
            errors: Vec::new(),
            non_normalized_icu_expressions: Vec::new(),
        };

        let mut cursor_copy = tokenizer.cursor;
        if let Err(err) = cursor_copy.init() {
            tokenizer.cursor = cursor_copy;
            tokenizer.handle_error(err);
        } else {
            tokenizer.cursor = cursor_copy;
        }

        tokenizer
    }

    #[inline]
    fn process_carriage_returns_owned(&self, content: String) -> String {
        if self.preserve_line_endings || !content.contains('\r') {
            return content;
        }
        self.process_carriage_returns(&content)
    }

    fn process_carriage_returns(&self, content: &str) -> String {
        if self.preserve_line_endings || !content.contains('\r') {
            return content.to_string();
        }
        let mut out = String::with_capacity(content.len());
        let mut chars = content.chars().peekable();
        while let Some(ch) = chars.next() {
            if ch == '\r' {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push('\n');
            } else {
                out.push(ch);
            }
        }
        out
    }

    fn tokenize(&mut self) {
        while self.cursor.peek() != CH_EOF {
            let start = self.cursor;
            let step_result = self.tokenize_step(start);
            if let Err(err) = step_result {
                self.handle_error(err);
            }
        }
        self.begin_token(TokenType::Eof, None);
        let _ = self.end_token(vec![], None);
    }

    fn tokenize_step(&mut self, start: Cursor<'a>) -> Result<(), LexerError<'a>> {
        if self.attempt_char_code(CH_LT)? {
            if self.attempt_char_code(CH_BANG)? {
                if self.attempt_char_code(CH_LBRACKET)? {
                    self.consume_cdata(start)?;
                } else if self.attempt_char_code(CH_MINUS)? {
                    self.consume_comment(start)?;
                } else {
                    self.consume_doc_type(start)?;
                }
            } else if self.attempt_char_code(CH_SLASH)? {
                self.consume_tag_close(start)?;
            } else if self.attempt_char_code(CH_QUESTION)? {
                self.consume_processing_instruction(start)?;
            } else {
                self.consume_tag_open(start)?;
            }
        } else if self.tokenize_let
            && self.cursor.peek() == CH_AT
            && !self.in_interpolation
            && self.is_let_start()
        {
            self.consume_let_declaration(start)?;
        } else if self.tokenize_blocks && self.is_block_start() {
            self.consume_block_start(start)?;
        } else if self.tokenize_blocks
            && !self.in_interpolation
            && !self.is_in_expansion_case()
            && !self.is_in_expansion_form()
            && self.attempt_char_code(CH_RBRACE)?
        {
            self.consume_block_end(start)?;
        } else if !(self.tokenize_icu && self.tokenize_expansion_form()?) {
            self.consume_with_interpolation(
                TokenType::Text,
                TokenType::Interpolation,
                Tokenizer::is_text_end,
                |this| this.is_tag_start(),
            )?;
        }
        Ok(())
    }

    fn get_block_name(&mut self) -> Result<String, LexerError<'a>> {
        let mut spaces_in_name_allowed = false;
        let name_cursor = self.cursor;

        self.attempt_char_code_until_fn(|code| {
            if is_whitespace(code) {
                return !spaces_in_name_allowed;
            }
            if is_block_name_char(code) {
                spaces_in_name_allowed = true;
                return false;
            }
            true
        })?;

        let raw = self.cursor.get_chars(&name_cursor);
        let mut result = raw
            .trim_matches(|c: char| c.is_whitespace() || c == '\u{FEFF}')
            .to_string();

        if matches_horizontal_ws_pair(&result, "else", "if") {
            result = "else if".to_string();
        } else if matches_horizontal_ws_pair(&result, "default", "never") {
            result = "default never".to_string();
        }

        Ok(result)
    }

    fn consume_block_start(&mut self, start: Cursor<'a>) -> Result<(), LexerError<'a>> {
        self.require_char_code(CH_AT)?;
        self.begin_token(TokenType::BlockOpenStart, Some(start));
        let block_name = self.get_block_name()?;
        let start_token_idx = self.end_token(vec![block_name], None)?;

        if self.cursor.peek() == CH_LPAREN {
            // Advance past the opening paren.
            self.cursor.advance()?;
            // Capture the parameters.
            self.consume_block_parameters()?;
            // Allow spaces before the closing paren.
            self.attempt_char_code_until_fn(is_not_whitespace)?;

            if self.attempt_char_code(CH_RPAREN)? {
                // Allow spaces after the paren.
                self.attempt_char_code_until_fn(is_not_whitespace)?;
            } else {
                self.tokens[start_token_idx].token_type = TokenType::IncompleteBlockOpen;
                return Ok(());
            }
        }

        let part0 = self.tokens[start_token_idx].parts[0].clone();

        if part0 == "default never" && self.attempt_char_code(CH_SEMICOLON)? {
            self.begin_token(TokenType::BlockOpenEnd, None);
            self.end_token(vec![], None)?;
            self.begin_token(TokenType::BlockClose, None);
            self.end_token(vec![], None)?;
            return Ok(());
        }

        if self.attempt_char_code(CH_LBRACE)? {
            self.begin_token(TokenType::BlockOpenEnd, None);
            self.end_token(vec![], None)?;
        } else if self.is_block_start() && (part0 == "case" || part0 == "default") {
            // We only allow @case statements to be consecutive without a block in between.
            self.begin_token(TokenType::BlockOpenEnd, None);
            self.end_token(vec![], None)?;
            self.begin_token(TokenType::BlockClose, None);
            self.end_token(vec![], None)?;
        } else {
            self.tokens[start_token_idx].token_type = TokenType::IncompleteBlockOpen;
        }

        Ok(())
    }

    fn consume_block_end(&mut self, start: Cursor<'a>) -> Result<(), LexerError<'a>> {
        self.begin_token(TokenType::BlockClose, Some(start));
        self.end_token(vec![], None)?;
        Ok(())
    }

    fn consume_block_parameters(&mut self) -> Result<(), LexerError<'a>> {
        // Trim the whitespace until the first parameter.
        self.attempt_char_code_until_fn(is_block_parameter_char)?;

        while self.cursor.peek() != CH_RPAREN && self.cursor.peek() != CH_EOF {
            self.begin_token(TokenType::BlockParameter, None);
            let start = self.cursor;
            let mut in_quote: Option<u32> = None;
            let mut open_parens: usize = 0;

            while (self.cursor.peek() != CH_SEMICOLON && self.cursor.peek() != CH_EOF)
                || in_quote.is_some()
            {
                let ch = self.cursor.peek();

                if ch == CH_BACKSLASH {
                    self.cursor.advance()?;
                } else if Some(ch) == in_quote {
                    in_quote = None;
                } else if in_quote.is_none() && is_quote(ch) {
                    in_quote = Some(ch);
                } else if ch == CH_LPAREN && in_quote.is_none() {
                    open_parens += 1;
                } else if ch == CH_RPAREN && in_quote.is_none() {
                    if open_parens == 0 {
                        break;
                    }
                    open_parens -= 1;
                }

                self.cursor.advance()?;
            }

            let param_str = self.cursor.get_chars(&start);
            self.end_token(vec![param_str], None)?;

            // Skip to the next parameter.
            self.attempt_char_code_until_fn(is_block_parameter_char)?;
        }

        Ok(())
    }

    fn consume_let_declaration(&mut self, start: Cursor<'a>) -> Result<(), LexerError<'a>> {
        self.require_str("@let")?;
        self.begin_token(TokenType::LetStart, Some(start));

        // Require at least one white space after the `@let`.
        if is_whitespace(self.cursor.peek()) {
            self.attempt_char_code_until_fn(is_not_whitespace)?;
        } else {
            let chars = self.cursor.get_chars(&start);
            let idx = self.end_token(vec![chars], None)?;
            self.tokens[idx].token_type = TokenType::IncompleteLet;
            return Ok(());
        }

        let name = self.get_let_declaration_name()?;
        let start_token_idx = self.end_token(vec![name], None)?;

        // Skip over white space before the equals character.
        self.attempt_char_code_until_fn(is_not_whitespace)?;

        // Expect an equals sign.
        if !self.attempt_char_code(CH_EQ)? {
            self.tokens[start_token_idx].token_type = TokenType::IncompleteLet;
            return Ok(());
        }

        // Skip spaces after the equals.
        self.attempt_char_code_until_fn(|code| is_not_whitespace(code) && !is_new_line(code))?;
        self.consume_let_declaration_value()?;

        // Terminate the `@let` with a semicolon.
        let end_char = self.cursor.peek();
        if end_char == CH_SEMICOLON {
            self.begin_token(TokenType::LetEnd, None);
            self.cursor.advance()?;
            self.end_token(vec![], None)?;
        } else {
            self.tokens[start_token_idx].token_type = TokenType::IncompleteLet;
            self.tokens[start_token_idx].source_span =
                self.cursor.get_span(Some(&start), &LeadingTrivia::None);
        }

        Ok(())
    }

    fn get_let_declaration_name(&mut self) -> Result<String, LexerError<'a>> {
        let name_cursor = self.cursor;
        let mut allow_digit = false;

        self.attempt_char_code_until_fn(|code| {
            if is_ascii_letter(code)
                || code == CH_DOLLAR
                || code == CH_UNDERSCORE
                || (allow_digit && is_digit(code))
            {
                allow_digit = true;
                return false;
            }
            true
        })?;

        Ok(self
            .cursor
            .get_chars(&name_cursor)
            .trim_matches(|c: char| c.is_whitespace() || c == '\u{FEFF}')
            .to_string())
    }

    fn consume_let_declaration_value(&mut self) -> Result<(), LexerError<'a>> {
        let start = self.cursor;
        self.begin_token(TokenType::LetValue, Some(start));
        self.attempt_until_ignore_quotes(|ch| ch == CH_SEMICOLON)?;
        let val = self.cursor.get_chars(&start);
        self.end_token(vec![val], None)?;
        Ok(())
    }

    fn tokenize_expansion_form(&mut self) -> Result<bool, LexerError<'a>> {
        if self.is_expansion_form_start() {
            self.consume_expansion_form_start()?;
            return Ok(true);
        }

        if is_expansion_case_start(self.cursor.peek()) && self.is_in_expansion_form() {
            self.consume_expansion_case_start()?;
            return Ok(true);
        }

        if self.cursor.peek() == CH_RBRACE {
            if self.is_in_expansion_case() {
                self.consume_expansion_case_end()?;
                return Ok(true);
            }

            if self.is_in_expansion_form() {
                self.consume_expansion_form_end()?;
                return Ok(true);
            }
        }

        Ok(false)
    }

    fn begin_token(&mut self, token_type: TokenType, start: Option<Cursor<'a>>) {
        self.current_token_start = Some(start.unwrap_or(self.cursor));
        self.current_token_type = Some(token_type);
    }

    fn end_token(
        &mut self,
        parts: Vec<String>,
        end: Option<Cursor<'a>>,
    ) -> Result<usize, LexerError<'a>> {
        let Some(token_start) = self.current_token_start else {
            let span = self.cursor.get_span(end.as_ref(), &LeadingTrivia::None);
            return Err(LexerError::Parse(ParseError::new(
                span,
                "Programming error - attempted to end a token when there was no start to the token"
                    .to_string(),
            )));
        };
        let Some(token_type) = self.current_token_type else {
            let span = self
                .cursor
                .get_span(Some(&token_start), &LeadingTrivia::None);
            return Err(LexerError::Parse(ParseError::new(
                span,
                "Programming error - attempted to end a token which has no token type".to_string(),
            )));
        };

        let end_cursor = end.unwrap_or(self.cursor);
        let source_span = end_cursor.get_span(Some(&token_start), &self.leading_trivia);
        let token = Token::new(token_type, parts, source_span);
        self.tokens.push(token);
        self.current_token_start = None;
        self.current_token_type = None;
        Ok(self.tokens.len() - 1)
    }

    fn create_error(&mut self, mut msg: String, span: ParseSourceSpan) -> ParseError {
        if self.is_in_expansion_form() {
            msg.push_str(
                " (Do you have an unescaped \"{\" in your template? Use \"{{ '{' }}\") to escape it.)",
            );
        }
        self.current_token_start = None;
        self.current_token_type = None;
        ParseError::new(span, msg)
    }

    fn handle_error(&mut self, err: LexerError<'a>) {
        match err {
            LexerError::Cursor { msg, cursor } => {
                let span = self.cursor.get_span(Some(&cursor), &LeadingTrivia::None);
                let parse_err = self.create_error(msg, span);
                self.errors.push(parse_err);
            }
            LexerError::Parse(parse_err) => {
                self.errors.push(parse_err);
            }
        }
    }

    fn attempt_char_code(&mut self, char_code: u32) -> Result<bool, LexerError<'a>> {
        if self.cursor.peek() == char_code {
            self.cursor.advance()?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    fn attempt_char_code_case_insensitive(
        &mut self,
        char_code: u32,
    ) -> Result<bool, LexerError<'a>> {
        if compare_char_code_case_insensitive(self.cursor.peek(), char_code) {
            self.cursor.advance()?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    fn require_char_code(&mut self, char_code: u32) -> Result<(), LexerError<'a>> {
        let location = self.cursor;
        if !self.attempt_char_code(char_code)? {
            let msg = unexpected_character_error_msg(self.cursor.peek());
            let span = self.cursor.get_span(Some(&location), &LeadingTrivia::None);
            return Err(LexerError::Parse(self.create_error(msg, span)));
        }
        Ok(())
    }

    fn attempt_str(&mut self, chars: &str) -> Result<bool, LexerError<'a>> {
        if self.cursor.chars_left() < chars.len() {
            return Ok(false);
        }
        let initial_position = self.cursor;
        for ch in chars.chars() {
            if !self.attempt_char_code(ch as u32)? {
                self.cursor = initial_position;
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn attempt_str_case_insensitive(&mut self, chars: &str) -> Result<bool, LexerError<'a>> {
        for ch in chars.chars() {
            if !self.attempt_char_code_case_insensitive(ch as u32)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn require_str(&mut self, chars: &str) -> Result<(), LexerError<'a>> {
        let location = self.cursor;
        if !self.attempt_str(chars)? {
            let msg = unexpected_character_error_msg(self.cursor.peek());
            let span = self.cursor.get_span(Some(&location), &LeadingTrivia::None);
            return Err(LexerError::Parse(self.create_error(msg, span)));
        }
        Ok(())
    }

    fn attempt_char_code_until_fn(
        &mut self,
        mut predicate: impl FnMut(u32) -> bool,
    ) -> Result<(), LexerError<'a>> {
        while !predicate(self.cursor.peek()) {
            self.cursor.advance()?;
        }
        Ok(())
    }

    fn require_char_code_until_fn(
        &mut self,
        predicate: impl FnMut(u32) -> bool,
        len: isize,
    ) -> Result<(), LexerError<'a>> {
        let start = self.cursor;
        self.attempt_char_code_until_fn(predicate)?;
        if self.cursor.diff(&start) < len {
            let msg = unexpected_character_error_msg(self.cursor.peek());
            let span = self.cursor.get_span(Some(&start), &LeadingTrivia::None);
            return Err(LexerError::Parse(self.create_error(msg, span)));
        }
        Ok(())
    }

    fn attempt_until_char(&mut self, ch: u32) -> Result<(), LexerError<'a>> {
        while self.cursor.peek() != ch {
            self.cursor.advance()?;
        }
        Ok(())
    }

    fn attempt_until_ignore_quotes(
        &mut self,
        predicate: impl Fn(u32) -> bool,
    ) -> Result<(), LexerError<'a>> {
        while self.cursor.peek() != CH_EOF {
            let ch = self.cursor.peek();

            if predicate(ch) {
                break;
            }

            if is_quote(ch) {
                self.cursor.advance()?;
                loop {
                    let inner = self.cursor.peek();
                    if inner == CH_BACKSLASH {
                        self.cursor.advance()?;
                    } else if inner == ch {
                        break;
                    }
                    self.cursor.advance()?;
                }
            }

            self.cursor.advance()?;
        }
        Ok(())
    }

    fn read_char(&mut self) -> Result<char, LexerError<'a>> {
        let code = self.cursor.peek();
        self.cursor.advance()?;
        Ok(code_point_to_char(code))
    }

    fn peek_str(&self, chars: &str) -> bool {
        if self.cursor.chars_left() < chars.len() {
            return false;
        }
        let mut cursor = self.cursor;
        for ch in chars.chars() {
            if cursor.peek() != ch as u32 {
                return false;
            }
            if cursor.advance().is_err() {
                return false;
            }
        }
        true
    }

    fn is_block_start(&self) -> bool {
        self.cursor.peek() == CH_AT && SUPPORTED_BLOCKS.iter().any(|b| self.peek_str(b))
    }

    fn is_let_start(&self) -> bool {
        self.cursor.peek() == CH_AT && self.peek_str("@let")
    }

    fn consume_entity(&mut self, text_token_type: TokenType) -> Result<(), LexerError<'a>> {
        self.begin_token(TokenType::EncodedEntity, None);
        let start = self.cursor;
        self.cursor.advance()?;
        if self.attempt_char_code(CH_HASH)? {
            let is_hex =
                self.attempt_char_code(CH_LOWER_X)? || self.attempt_char_code(CH_UPPER_X)?;
            let code_start = self.cursor;
            self.attempt_char_code_until_fn(is_digit_entity_end)?;
            if self.cursor.peek() != CH_SEMICOLON {
                self.cursor.advance()?;
                let entity_type = if is_hex {
                    CharacterReferenceType::Hex
                } else {
                    CharacterReferenceType::Dec
                };
                let entity_str = self.cursor.get_chars(&start);
                let span = self.cursor.get_span(None, &LeadingTrivia::None);
                return Err(LexerError::Parse(
                    self.create_error(unparsable_entity_error_msg(entity_type, &entity_str), span),
                ));
            }
            let str_num = self.cursor.get_chars(&code_start);
            self.cursor.advance()?;
            let radix = if is_hex { 16 } else { 10 };
            if let Some(code_point) = js_parse_code_point(&str_num, radix) {
                let decoded = code_point_to_char(code_point).to_string();
                let encoded = self.cursor.get_chars(&start);
                self.end_token(vec![decoded, encoded], None)?;
            } else {
                let entity_src = self.cursor.get_chars(&start);
                let span = self.cursor.get_span(None, &LeadingTrivia::None);
                return Err(LexerError::Parse(
                    self.create_error(unknown_entity_error_msg(&entity_src), span),
                ));
            }
        } else {
            let name_start = self.cursor;
            self.attempt_char_code_until_fn(is_named_entity_end)?;
            if self.cursor.peek() != CH_SEMICOLON {
                // No semicolon found: abort encoded entity and emit `&` as text token
                self.begin_token(text_token_type, Some(start));
                self.cursor = name_start;
                self.end_token(vec!["&".to_string()], None)?;
            } else {
                let name = self.cursor.get_chars(&name_start);
                self.cursor.advance()?;
                if let Some(decoded) = decode_entity(&name) {
                    self.end_token(vec![decoded.to_string(), format!("&{};", name)], None)?;
                } else {
                    let span = self.cursor.get_span(Some(&start), &LeadingTrivia::None);
                    return Err(LexerError::Parse(
                        self.create_error(unknown_entity_error_msg(&name), span),
                    ));
                }
            }
        }
        Ok(())
    }

    fn consume_raw_text(
        &mut self,
        consume_entities: bool,
        mut end_marker_predicate: impl FnMut(&mut Self) -> Result<bool, LexerError<'a>>,
    ) -> Result<(), LexerError<'a>> {
        let token_type = if consume_entities {
            TokenType::EscapableRawText
        } else {
            TokenType::RawText
        };
        self.begin_token(token_type, None);
        let mut buf = String::new();
        loop {
            let tag_close_start = self.cursor;
            let found_end_marker = end_marker_predicate(self)?;
            self.cursor = tag_close_start;
            if found_end_marker {
                break;
            }
            if consume_entities && self.cursor.peek() == CH_AMPERSAND {
                let processed = self.process_carriage_returns(&buf);
                self.end_token(vec![processed], None)?;
                buf.clear();
                self.consume_entity(TokenType::EscapableRawText)?;
                self.begin_token(TokenType::EscapableRawText, None);
            } else {
                buf.push(self.read_char()?);
            }
        }
        let processed = self.process_carriage_returns(&buf);
        self.end_token(vec![processed], None)?;
        Ok(())
    }

    fn consume_comment(&mut self, start: Cursor<'a>) -> Result<(), LexerError<'a>> {
        self.begin_token(TokenType::CommentStart, Some(start));
        self.require_char_code(CH_MINUS)?;
        self.end_token(vec![], None)?;
        self.consume_raw_text(false, |this| this.attempt_str("-->"))?;
        self.begin_token(TokenType::CommentEnd, None);
        self.require_str("-->")?;
        self.end_token(vec![], None)?;
        Ok(())
    }

    fn consume_cdata(&mut self, start: Cursor<'a>) -> Result<(), LexerError<'a>> {
        self.begin_token(TokenType::CdataStart, Some(start));
        self.require_str("CDATA[")?;
        self.end_token(vec![], None)?;
        self.consume_raw_text(false, |this| this.attempt_str("]]>"))?;
        self.begin_token(TokenType::CdataEnd, None);
        self.require_str("]]>")?;
        self.end_token(vec![], None)?;
        Ok(())
    }

    fn consume_doc_type(&mut self, start: Cursor<'a>) -> Result<(), LexerError<'a>> {
        self.begin_token(TokenType::DocType, Some(start));
        let content_start = self.cursor;
        self.attempt_until_char(CH_GT)?;
        let content = self.cursor.get_chars(&content_start);
        self.cursor.advance()?;
        self.end_token(vec![content], None)?;
        Ok(())
    }

    fn consume_processing_instruction(&mut self, start: Cursor<'a>) -> Result<(), LexerError<'a>> {
        self.begin_token(TokenType::ProcessingInstruction, Some(start));
        let content_start = self.cursor;
        self.attempt_until_ignore_quotes(|ch| ch == CH_QUESTION || ch == CH_GT)?;
        let end_char = self.cursor.peek();
        let content = self.cursor.get_chars(&content_start);
        self.cursor.advance()?;

        if end_char == CH_QUESTION {
            self.require_char_code(CH_GT)?;
        }

        self.end_token(vec![content], None)?;
        Ok(())
    }

    fn consume_prefix_and_name(
        &mut self,
        end_predicate: impl FnMut(u32) -> bool,
    ) -> Result<(String, String), LexerError<'a>> {
        let name_or_prefix_start = self.cursor;
        let mut prefix = String::new();
        while self.cursor.peek() != CH_COLON && !is_prefix_end(self.cursor.peek()) {
            self.cursor.advance()?;
        }
        let name_start = if self.cursor.peek() == CH_COLON
            && self.cursor.diff(&name_or_prefix_start) > 0
        {
            prefix = self.cursor.get_chars(&name_or_prefix_start);
            self.cursor.advance()?;
            self.cursor
        } else {
            name_or_prefix_start
        };
        let min_len = isize::from(!prefix.is_empty());
        self.require_char_code_until_fn(end_predicate, min_len)?;
        let name = self.cursor.get_chars(&name_start);
        Ok((prefix, name))
    }

    fn consume_single_line_comment(&mut self, start: Cursor<'a>) -> Result<(), LexerError<'a>> {
        let content_start = self.cursor;
        self.attempt_char_code_until_fn(|code| is_new_line(code) || code == CH_EOF)?;

        let span_end = self.cursor;
        let content = span_end.get_chars(&content_start);

        self.begin_token(TokenType::InElementComment, Some(start));
        self.end_token(vec![content, "single".to_string()], Some(span_end))?;

        self.attempt_char_code_until_fn(is_not_whitespace)?;
        Ok(())
    }

    fn consume_multi_line_comment(&mut self, start: Cursor<'a>) -> Result<(), LexerError<'a>> {
        let content_start = self.cursor;
        loop {
            let code = self.cursor.peek();
            if code == CH_EOF {
                break;
            }
            if code == CH_STAR {
                let mut next = self.cursor;
                if next.advance().is_ok() && next.peek() == CH_SLASH {
                    break;
                }
            }
            self.cursor.advance()?;
        }

        let content_end = self.cursor;
        let content = content_end.get_chars(&content_start);

        let mut span_end = content_end;
        if self.attempt_str("*/")? {
            span_end = self.cursor;
            self.attempt_char_code_until_fn(is_not_whitespace)?;
        }

        self.begin_token(TokenType::InElementComment, Some(start));
        self.end_token(vec![content, "multi".to_string()], Some(span_end))?;
        Ok(())
    }

    fn consume_tag_open(&mut self, start: Cursor<'a>) -> Result<(), LexerError<'a>> {
        let mut open_token_idx: Option<usize> = None;

        let inner_res: Result<usize, LexerError<'a>> = (|| {
            if !is_ascii_letter(self.cursor.peek()) {
                let msg = unexpected_character_error_msg(self.cursor.peek());
                let span = self.cursor.get_span(Some(&start), &LeadingTrivia::None);
                return Err(LexerError::Parse(self.create_error(msg, span)));
            }

            let idx = self.consume_tag_open_start(start)?;
            open_token_idx = Some(idx);
            self.attempt_char_code_until_fn(is_not_whitespace)?;

            loop {
                let comment_start = self.cursor;
                if self.attempt_str("//")? {
                    self.consume_single_line_comment(comment_start)?;
                    continue;
                }

                if self.attempt_str("/*")? {
                    self.consume_multi_line_comment(comment_start)?;
                    continue;
                }

                if is_attribute_terminator(self.cursor.peek()) {
                    break;
                }

                self.consume_attribute()?;
            }

            self.consume_tag_open_end()?;
            Ok(idx)
        })();

        let idx = match inner_res {
            Ok(val) => val,
            Err(LexerError::Parse(_)) => {
                if let Some(idx) = open_token_idx {
                    // Errored before closing the opening tag -> incomplete tag open
                    self.tokens[idx].token_type = TokenType::IncompleteTagOpen;
                } else {
                    // Invalid start tag -> treat `<` as text
                    self.begin_token(TokenType::Text, Some(start));
                    self.end_token(vec!["<".to_string()], None)?;
                }
                return Ok(());
            }
            Err(err) => return Err(err),
        };

        let content_token_type = {
            let prefix = &self.tokens[idx].parts[0];
            let tag_name = &self.tokens[idx].parts[1];
            let prefix_opt = if prefix.is_empty() {
                None
            } else {
                Some(prefix.as_str())
            };
            (self.get_tag_definition)(tag_name).get_content_type(prefix_opt)
        };

        if content_token_type == TagContentType::RawText {
            let parts = self.tokens[idx].parts.clone();
            let tag_name = parts[1].clone();
            self.consume_raw_text_with_tag_close(parts, &tag_name, false)?;
        } else if content_token_type == TagContentType::EscapableRawText {
            let parts = self.tokens[idx].parts.clone();
            let tag_name = parts[1].clone();
            self.consume_raw_text_with_tag_close(parts, &tag_name, true)?;
        }

        Ok(())
    }

    fn consume_raw_text_with_tag_close(
        &mut self,
        open_token_parts: Vec<String>,
        tag_name: &str,
        consume_entities: bool,
    ) -> Result<(), LexerError<'a>> {
        self.consume_raw_text(consume_entities, |this| {
            if !this.attempt_char_code(CH_LT)? {
                return Ok(false);
            }
            if !this.attempt_char_code(CH_SLASH)? {
                return Ok(false);
            }
            this.attempt_char_code_until_fn(is_not_whitespace)?;
            if !this.attempt_str_case_insensitive(tag_name)? {
                return Ok(false);
            }
            this.attempt_char_code_until_fn(is_not_whitespace)?;
            this.attempt_char_code(CH_GT)
        })?;
        self.begin_token(TokenType::TagClose, None);
        self.require_char_code_until_fn(|code| code == CH_GT, 3)?;
        self.cursor.advance()?; // Consume the `>`
        self.end_token(open_token_parts, None)?;
        Ok(())
    }

    fn consume_tag_open_start(&mut self, start: Cursor<'a>) -> Result<usize, LexerError<'a>> {
        self.begin_token(TokenType::TagOpenStart, Some(start));
        let (prefix, name) = self.consume_prefix_and_name(is_name_end)?;
        self.end_token(vec![prefix, name], None)
    }

    fn consume_attribute(&mut self) -> Result<(), LexerError<'a>> {
        self.consume_attribute_name()?;
        self.attempt_char_code_until_fn(is_not_whitespace)?;
        if self.attempt_char_code(CH_EQ)? {
            self.attempt_char_code_until_fn(is_not_whitespace)?;
            self.consume_attribute_value()?;
        }
        self.attempt_char_code_until_fn(is_not_whitespace)?;
        Ok(())
    }

    fn consume_attribute_name(&mut self) -> Result<(), LexerError<'a>> {
        let attr_name_start = self.cursor.peek();
        if attr_name_start == CH_SQ || attr_name_start == CH_DQ {
            let msg = unexpected_character_error_msg(attr_name_start);
            let span = self.cursor.get_span(None, &LeadingTrivia::None);
            return Err(LexerError::Parse(self.create_error(msg, span)));
        }
        self.begin_token(TokenType::AttrName, None);

        let (prefix, name) = if attr_name_start == CH_LBRACKET {
            let mut open_brackets: i32 = 0;
            self.consume_prefix_and_name(|code| {
                if code == CH_LBRACKET {
                    open_brackets += 1;
                } else if code == CH_RBRACKET {
                    open_brackets -= 1;
                }
                if open_brackets <= 0 {
                    is_name_end(code)
                } else {
                    is_new_line(code)
                }
            })?
        } else {
            self.consume_prefix_and_name(is_name_end)?
        };

        self.end_token(vec![prefix, name], None)?;
        Ok(())
    }

    fn consume_attribute_value(&mut self) -> Result<(), LexerError<'a>> {
        if self.cursor.peek() == CH_SQ || self.cursor.peek() == CH_DQ {
            let quote_char = self.cursor.peek();
            self.consume_quote(quote_char)?;
            self.consume_with_interpolation(
                TokenType::AttrValueText,
                TokenType::AttrValueInterpolation,
                |this| this.cursor.peek() == quote_char,
                |this| this.cursor.peek() == quote_char,
            )?;
            self.consume_quote(quote_char)?;
        } else {
            self.consume_with_interpolation(
                TokenType::AttrValueText,
                TokenType::AttrValueInterpolation,
                |this| is_name_end(this.cursor.peek()),
                |this| is_name_end(this.cursor.peek()),
            )?;
        }
        Ok(())
    }

    fn consume_quote(&mut self, quote_char: u32) -> Result<(), LexerError<'a>> {
        self.begin_token(TokenType::AttrQuote, None);
        self.require_char_code(quote_char)?;
        self.end_token(vec![code_point_to_char(quote_char).to_string()], None)?;
        Ok(())
    }

    fn consume_tag_open_end(&mut self) -> Result<(), LexerError<'a>> {
        let token_type = if self.attempt_char_code(CH_SLASH)? {
            TokenType::TagOpenEndVoid
        } else {
            TokenType::TagOpenEnd
        };
        self.begin_token(token_type, None);
        self.require_char_code(CH_GT)?;
        self.end_token(vec![], None)?;
        Ok(())
    }

    fn consume_tag_close(&mut self, start: Cursor<'a>) -> Result<(), LexerError<'a>> {
        self.begin_token(TokenType::TagClose, Some(start));
        self.attempt_char_code_until_fn(is_not_whitespace)?;
        let (prefix, name) = self.consume_prefix_and_name(is_name_end)?;
        self.attempt_char_code_until_fn(is_not_whitespace)?;
        self.require_char_code(CH_GT)?;
        self.end_token(vec![prefix, name], None)?;
        Ok(())
    }

    fn consume_expansion_form_start(&mut self) -> Result<(), LexerError<'a>> {
        self.begin_token(TokenType::ExpansionFormStart, None);
        self.require_char_code(CH_LBRACE)?;
        self.end_token(vec![], None)?;

        self.expansion_case_stack
            .push(TokenType::ExpansionFormStart);

        self.begin_token(TokenType::RawText, None);
        let condition = self.read_until(CH_COMMA)?;
        let normalized_condition = self.process_carriage_returns(&condition);
        if self.i18n_normalize_line_endings_in_icus {
            self.end_token(vec![normalized_condition], None)?;
        } else {
            let is_non_normalized = normalized_condition != condition;
            let idx = self.end_token(vec![condition], None)?;
            if is_non_normalized {
                self.non_normalized_icu_expressions
                    .push(self.tokens[idx].clone());
            }
        }
        self.require_char_code(CH_COMMA)?;
        self.attempt_char_code_until_fn(is_not_whitespace)?;

        self.begin_token(TokenType::RawText, None);
        let exp_type = self.read_until(CH_COMMA)?;
        self.end_token(vec![exp_type], None)?;
        self.require_char_code(CH_COMMA)?;
        self.attempt_char_code_until_fn(is_not_whitespace)?;
        Ok(())
    }

    fn consume_expansion_case_start(&mut self) -> Result<(), LexerError<'a>> {
        self.begin_token(TokenType::ExpansionCaseValue, None);
        let value = self
            .read_until(CH_LBRACE)?
            .trim_matches(|c: char| c.is_whitespace() || c == '\u{FEFF}')
            .to_string();
        self.end_token(vec![value], None)?;
        self.attempt_char_code_until_fn(is_not_whitespace)?;

        self.begin_token(TokenType::ExpansionCaseExpStart, None);
        self.require_char_code(CH_LBRACE)?;
        self.end_token(vec![], None)?;
        self.attempt_char_code_until_fn(is_not_whitespace)?;

        self.expansion_case_stack
            .push(TokenType::ExpansionCaseExpStart);
        Ok(())
    }

    fn consume_expansion_case_end(&mut self) -> Result<(), LexerError<'a>> {
        self.begin_token(TokenType::ExpansionCaseExpEnd, None);
        self.require_char_code(CH_RBRACE)?;
        self.end_token(vec![], None)?;
        self.attempt_char_code_until_fn(is_not_whitespace)?;

        self.expansion_case_stack.pop();
        Ok(())
    }

    fn consume_expansion_form_end(&mut self) -> Result<(), LexerError<'a>> {
        self.begin_token(TokenType::ExpansionFormEnd, None);
        self.require_char_code(CH_RBRACE)?;
        self.end_token(vec![], None)?;

        self.expansion_case_stack.pop();
        Ok(())
    }

    #[inline]
    fn attempt_interp_start(&mut self) -> Result<bool, LexerError<'a>> {
        if self.cursor.peek() != self.interp_start_first {
            return Ok(false);
        }
        if self.interp_is_default {
            if self.cursor.chars_left() < 2 {
                return Ok(false);
            }
            let initial = self.cursor;
            self.cursor.advance()?;
            if self.cursor.peek() == CH_LBRACE {
                self.cursor.advance()?;
                return Ok(true);
            }
            self.cursor = initial;
            return Ok(false);
        }
        let start = self.interpolation_config.start.clone();
        self.attempt_str(&start)
    }

    #[inline]
    fn attempt_interp_end(&mut self) -> Result<bool, LexerError<'a>> {
        if self.cursor.peek() != self.interp_end_first {
            return Ok(false);
        }
        if self.interp_is_default {
            if self.cursor.chars_left() < 2 {
                return Ok(false);
            }
            let initial = self.cursor;
            self.cursor.advance()?;
            if self.cursor.peek() == CH_RBRACE {
                self.cursor.advance()?;
                return Ok(true);
            }
            self.cursor = initial;
            return Ok(false);
        }
        let end = self.interpolation_config.end.clone();
        self.attempt_str(&end)
    }

    fn consume_with_interpolation(
        &mut self,
        text_token_type: TokenType,
        interpolation_token_type: TokenType,
        end_predicate: impl Fn(&mut Self) -> bool,
        end_interpolation: impl Fn(&mut Self) -> bool,
    ) -> Result<(), LexerError<'a>> {
        self.begin_token(text_token_type, None);
        let mut buf = String::new();

        while !end_predicate(self) {
            if let Cursor::Plain(ref mut plain) = self.cursor
                && self.interp_is_default
            {
                let bytes = plain.input.as_bytes();
                let start_off = plain.state.offset;
                let mut off = start_off;
                if text_token_type == TokenType::Text {
                    let mut line = plain.state.line;
                    let mut col = plain.state.column;
                    while off < plain.end {
                        let b = bytes[off];
                        if b >= 0x80
                            || matches!(
                                b,
                                b'<' | b'&' | b'{' | b'}' | b'@' | b'\r' | 0
                            )
                        {
                            break;
                        }
                        if b == b'\n' {
                            line += 1;
                            col = 0;
                        } else {
                            col += 1;
                        }
                        off += 1;
                    }
                    if off > start_off {
                        buf.push_str(&plain.input[start_off..off]);
                        let mut st = plain.state;
                        st.line = line;
                        st.column = col;
                        st.offset = off;
                        plain.update_peek(&mut st);
                        plain.state = st;
                        continue;
                    }
                } else {
                    while off < plain.end {
                        let b = bytes[off];
                        if b >= 0x80
                            || b <= 0x20
                            || matches!(
                                b,
                                b'<' | b'>'
                                    | b'&'
                                    | b'{'
                                    | b'}'
                                    | b'@'
                                    | b'\''
                                    | b'"'
                                    | b'/'
                                    | b'='
                            )
                        {
                            break;
                        }
                        off += 1;
                    }
                    if off > start_off {
                        buf.push_str(&plain.input[start_off..off]);
                        let mut st = plain.state;
                        st.column += off - start_off;
                        st.offset = off;
                        plain.update_peek(&mut st);
                        plain.state = st;
                        continue;
                    }
                }
            }

            let current = self.cursor;
            if self.attempt_interp_start()? {
                let processed = self.process_carriage_returns_owned(std::mem::take(&mut buf));
                self.end_token(vec![processed], Some(current))?;
                self.consume_interpolation(
                    interpolation_token_type,
                    current,
                    Some(&end_interpolation),
                )?;
                self.begin_token(text_token_type, None);
            } else if self.cursor.peek() == CH_AMPERSAND {
                let processed = self.process_carriage_returns_owned(std::mem::take(&mut buf));
                self.end_token(vec![processed], None)?;
                self.consume_entity(text_token_type)?;
                self.begin_token(text_token_type, None);
            } else {
                buf.push(self.read_char()?);
            }
        }

        self.in_interpolation = false;

        let processed = self.process_carriage_returns_owned(buf);
        self.end_token(vec![processed], None)?;
        Ok(())
    }

    fn consume_interpolation(
        &mut self,
        interpolation_token_type: TokenType,
        interpolation_start: Cursor<'a>,
        premature_end_predicate: Option<&dyn Fn(&mut Self) -> bool>,
    ) -> Result<(), LexerError<'a>> {
        let mut parts = Vec::with_capacity(3);
        self.begin_token(interpolation_token_type, Some(interpolation_start));
        parts.push(self.interpolation_config.start.clone());

        let expression_start = self.cursor;
        let mut in_quote: Option<u32> = None;
        let mut in_comment = false;

        while self.cursor.peek() != CH_EOF
            && premature_end_predicate.is_none_or(|pred| !pred(self))
        {
            let current = self.cursor;

            if self.is_tag_start() {
                // Reset cursor to before `<` and end the interpolation token prematurely.
                self.cursor = current;
                parts.push(self.get_processed_chars(&expression_start, &current));
                self.end_token(parts, None)?;
                return Ok(());
            }

            if in_quote.is_none() {
                if self.attempt_interp_end()? {
                    parts.push(self.get_processed_chars(&expression_start, &current));
                    parts.push(self.interpolation_config.end.clone());
                    self.end_token(parts, None)?;
                    return Ok(());
                } else if self.cursor.peek() == CH_SLASH && self.attempt_str("//")? {
                    in_comment = true;
                }
            }

            let ch = self.cursor.peek();
            self.cursor.advance()?;
            if ch == CH_BACKSLASH {
                self.cursor.advance()?;
            } else if Some(ch) == in_quote {
                in_quote = None;
            } else if !in_comment && in_quote.is_none() && is_quote(ch) {
                in_quote = Some(ch);
            }
        }

        // Hit EOF or premature end without finding closing interpolation marker
        let end_cursor = self.cursor;
        parts.push(self.get_processed_chars(&expression_start, &end_cursor));
        self.end_token(parts, None)?;
        Ok(())
    }

    fn get_processed_chars(&self, start: &Cursor<'a>, end: &Cursor<'a>) -> String {
        self.process_carriage_returns(&end.get_chars(start))
    }

    #[inline]
    fn is_text_end(&mut self) -> bool {
        let peek = self.cursor.peek();
        if peek == CH_EOF {
            return true;
        }
        if !matches!(peek, CH_LT | CH_LBRACE | CH_RBRACE | CH_AT) {
            return false;
        }
        if peek == CH_LT && self.is_tag_start() {
            return true;
        }

        if self.tokenize_icu && !self.in_interpolation {
            if peek == CH_LBRACE && self.is_expansion_form_start() {
                return true;
            }

            if peek == CH_RBRACE && self.is_in_expansion_case() {
                return true;
            }
        }

        if !self.in_interpolation && !self.is_in_expansion() {
            if self.tokenize_blocks
                && (peek == CH_RBRACE || (peek == CH_AT && self.is_block_start()))
            {
                return true;
            }
            if self.tokenize_let && peek == CH_AT && self.is_let_start() {
                return true;
            }
        }

        false
    }

    fn is_tag_start(&self) -> bool {
        if self.cursor.peek() == CH_LT {
            let mut tmp = self.cursor;
            if tmp.advance().is_ok() {
                let code = tmp.peek();
                if is_ascii_letter(code)
                    || code == CH_SLASH
                    || code == CH_BANG
                    || code == CH_QUESTION
                {
                    return true;
                }
            }
        }
        false
    }

    fn read_until(&mut self, ch: u32) -> Result<String, LexerError<'a>> {
        let start = self.cursor;
        self.attempt_until_char(ch)?;
        Ok(self.cursor.get_chars(&start))
    }

    fn is_in_expansion(&self) -> bool {
        self.is_in_expansion_case() || self.is_in_expansion_form()
    }

    fn is_in_expansion_case(&self) -> bool {
        self.expansion_case_stack.last() == Some(&TokenType::ExpansionCaseExpStart)
    }

    fn is_in_expansion_form(&self) -> bool {
        self.expansion_case_stack.last() == Some(&TokenType::ExpansionFormStart)
    }

    fn is_expansion_form_start(&mut self) -> bool {
        if self.cursor.peek() != CH_LBRACE {
            return false;
        }
        let start = self.cursor;
        let is_interpolation = self.attempt_interp_start().unwrap_or(false);
        self.cursor = start;
        !is_interpolation
    }
}

fn merge_text_tokens(src_tokens: Vec<Token>) -> Vec<Token> {
    let needs_merge = src_tokens.windows(2).any(|w| {
        (w[0].token_type == TokenType::Text && w[1].token_type == TokenType::Text)
            || (w[0].token_type == TokenType::AttrValueText
                && w[1].token_type == TokenType::AttrValueText)
    });
    if !needs_merge {
        return src_tokens;
    }
    let mut dst_tokens: Vec<Token> = Vec::with_capacity(src_tokens.len());
    for token in src_tokens {
        let should_merge = match dst_tokens.last() {
            Some(last) => {
                (last.token_type == TokenType::Text && token.token_type == TokenType::Text)
                    || (last.token_type == TokenType::AttrValueText
                        && token.token_type == TokenType::AttrValueText)
            }
            None => false,
        };
        if should_merge {
            let last = dst_tokens.last_mut().unwrap();
            if let (Some(dst_part), Some(src_part)) = (last.parts.first_mut(), token.parts.first())
            {
                dst_part.push_str(src_part);
            }
            last.source_span.end = token.source_span.end.clone();
        } else {
            dst_tokens.push(token);
        }
    }
    dst_tokens
}
