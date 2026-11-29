//! Port of `@angular/compiler/src/expression_parser/lexer.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/expression_parser/lexer.ts`

use std::borrow::Cow;
use std::fmt;

use crate::chars;
use crate::expression_parser::ast::format_js_number;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TokenType {
    Character,
    Identifier,
    PrivateIdentifier,
    Keyword,
    String,
    Operator,
    Number,
    RegExpBody,
    RegExpFlags,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StringTokenKind {
    Plain,
    TemplateLiteralPart,
    TemplateLiteralEnd,
}

#[inline]
fn match_keyword(s: &str) -> Option<&'static str> {
    match s {
        "var" => Some("var"),
        "let" => Some("let"),
        "as" => Some("as"),
        "null" => Some("null"),
        "undefined" => Some("undefined"),
        "true" => Some("true"),
        "false" => Some("false"),
        "if" => Some("if"),
        "else" => Some("else"),
        "this" => Some("this"),
        "typeof" => Some("typeof"),
        "void" => Some("void"),
        "in" => Some("in"),
        "instanceof" => Some("instanceof"),
        _ => None,
    }
}

#[inline]
fn match_common_identifier(s: &str) -> Option<&'static str> {
    match s {
        "$event" => Some("$event"),
        "$implicit" => Some("$implicit"),
        "$index" => Some("$index"),
        "$count" => Some("$count"),
        "$first" => Some("$first"),
        "$last" => Some("$last"),
        "$even" => Some("$even"),
        "$odd" => Some("$odd"),
        "id" => Some("id"),
        "name" => Some("name"),
        "value" => Some("value"),
        "item" => Some("item"),
        "type" => Some("type"),
        "title" => Some("title"),
        "label" => Some("label"),
        "disabled" => Some("disabled"),
        _ => None,
    }
}

const ASCII_TABLE: [u8; 128] = {
    let mut table = [0u8; 128];
    let mut i = 0;
    while i < 128 {
        table[i] = i as u8;
        i += 1;
    }
    table
};

#[inline]
fn ascii_char_str(code: u32) -> Option<&'static str> {
    if code < 128 {
        let idx = code as usize;
        std::str::from_utf8(&ASCII_TABLE[idx..idx + 1]).ok()
    } else {
        None
    }
}

#[derive(Debug, Clone, Default)]
pub struct Lexer;

impl Lexer {
    pub const fn new() -> Self {
        Self
    }

    pub fn tokenize(&self, text: &str) -> Vec<Token> {
        Scanner::new(text).scan()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub index: usize,
    pub end: usize,
    pub token_type: TokenType,
    pub num_value: f64,
    pub str_value: Cow<'static, str>,
    pub kind: Option<StringTokenKind>,
}

/// Sentinel end-of-file token mirroring `EOF` in `lexer.ts`.
pub static EOF: Token = Token {
    index: usize::MAX,
    end: usize::MAX,
    token_type: TokenType::Character,
    num_value: 0.0,
    str_value: Cow::Borrowed(""),
    kind: None,
};

impl Token {
    pub fn new(
        index: usize,
        end: usize,
        token_type: TokenType,
        num_value: f64,
        str_value: impl Into<Cow<'static, str>>,
    ) -> Self {
        Self {
            index,
            end,
            token_type,
            num_value,
            str_value: str_value.into(),
            kind: None,
        }
    }

    pub fn new_string(
        index: usize,
        end: usize,
        str_value: impl Into<Cow<'static, str>>,
        kind: StringTokenKind,
    ) -> Self {
        Self {
            index,
            end,
            token_type: TokenType::String,
            num_value: 0.0,
            str_value: str_value.into(),
            kind: Some(kind),
        }
    }

    pub fn is_eof(&self) -> bool {
        self.index == usize::MAX
            && self.end == usize::MAX
            && self.token_type == TokenType::Character
    }

    pub fn is_character(&self, code: u32) -> bool {
        self.token_type == TokenType::Character
            && !self.is_eof()
            && (self.num_value as u32) == code
    }

    pub fn is_number(&self) -> bool {
        self.token_type == TokenType::Number
    }

    pub fn is_string(&self) -> bool {
        self.token_type == TokenType::String
    }

    pub fn is_operator(&self, operator: &str) -> bool {
        self.token_type == TokenType::Operator && self.str_value == operator
    }

    pub fn is_identifier(&self) -> bool {
        self.token_type == TokenType::Identifier
    }

    pub fn is_private_identifier(&self) -> bool {
        self.token_type == TokenType::PrivateIdentifier
    }

    pub fn is_keyword(&self) -> bool {
        self.token_type == TokenType::Keyword
    }

    pub fn is_keyword_let(&self) -> bool {
        self.token_type == TokenType::Keyword && self.str_value == "let"
    }

    pub fn is_keyword_as(&self) -> bool {
        self.token_type == TokenType::Keyword && self.str_value == "as"
    }

    pub fn is_keyword_null(&self) -> bool {
        self.token_type == TokenType::Keyword && self.str_value == "null"
    }

    pub fn is_keyword_undefined(&self) -> bool {
        self.token_type == TokenType::Keyword && self.str_value == "undefined"
    }

    pub fn is_keyword_true(&self) -> bool {
        self.token_type == TokenType::Keyword && self.str_value == "true"
    }

    pub fn is_keyword_false(&self) -> bool {
        self.token_type == TokenType::Keyword && self.str_value == "false"
    }

    pub fn is_keyword_this(&self) -> bool {
        self.token_type == TokenType::Keyword && self.str_value == "this"
    }

    pub fn is_keyword_typeof(&self) -> bool {
        self.token_type == TokenType::Keyword && self.str_value == "typeof"
    }

    pub fn is_keyword_void(&self) -> bool {
        self.token_type == TokenType::Keyword && self.str_value == "void"
    }

    pub fn is_keyword_in(&self) -> bool {
        self.token_type == TokenType::Keyword && self.str_value == "in"
    }

    pub fn is_keyword_instance_of(&self) -> bool {
        self.token_type == TokenType::Keyword && self.str_value == "instanceof"
    }

    pub fn is_error(&self) -> bool {
        self.token_type == TokenType::Error
    }

    pub fn is_reg_exp_body(&self) -> bool {
        self.token_type == TokenType::RegExpBody
    }

    pub fn is_reg_exp_flags(&self) -> bool {
        self.token_type == TokenType::RegExpFlags
    }

    pub fn to_number(&self) -> f64 {
        if self.token_type == TokenType::Number {
            self.num_value
        } else {
            -1.0
        }
    }

    pub fn is_template_literal_part(&self) -> bool {
        self.is_string() && self.kind == Some(StringTokenKind::TemplateLiteralPart)
    }

    pub fn is_template_literal_end(&self) -> bool {
        self.is_string() && self.kind == Some(StringTokenKind::TemplateLiteralEnd)
    }

    pub fn is_template_literal_interpolation_start(&self) -> bool {
        self.is_operator("${")
    }
}

impl fmt::Display for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.token_type {
            TokenType::Character
            | TokenType::Identifier
            | TokenType::Keyword
            | TokenType::Operator
            | TokenType::PrivateIdentifier
            | TokenType::String
            | TokenType::Error
            | TokenType::RegExpBody
            | TokenType::RegExpFlags => f.write_str(&self.str_value),
            TokenType::Number => f.write_str(&format_js_number(self.num_value)),
        }
    }
}

#[inline]
fn new_character_token(index: usize, end: usize, code: u32) -> Token {
    if let Some(s) = ascii_char_str(code) {
        return Token::new(index, end, TokenType::Character, f64::from(code), Cow::Borrowed(s));
    }
    let ch = char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER);
    Token::new(
        index,
        end,
        TokenType::Character,
        f64::from(code),
        Cow::Owned(ch.to_string()),
    )
}

#[inline]
fn new_identifier_token(index: usize, end: usize, text: &str) -> Token {
    let val = match match_common_identifier(text) {
        Some(s) => Cow::Borrowed(s),
        None => Cow::Owned(text.to_owned()),
    };
    Token::new(index, end, TokenType::Identifier, 0.0, val)
}

fn new_private_identifier_token(index: usize, end: usize, text: &str) -> Token {
    Token::new(
        index,
        end,
        TokenType::PrivateIdentifier,
        0.0,
        Cow::Owned(text.to_owned()),
    )
}

#[inline]
fn new_keyword_token(index: usize, end: usize, text: &'static str) -> Token {
    Token::new(index, end, TokenType::Keyword, 0.0, Cow::Borrowed(text))
}

#[inline]
fn new_operator_token(index: usize, end: usize, text: &'static str) -> Token {
    Token::new(index, end, TokenType::Operator, 0.0, Cow::Borrowed(text))
}

#[inline]
fn new_number_token(index: usize, end: usize, n: f64) -> Token {
    Token::new(index, end, TokenType::Number, n, Cow::Borrowed(""))
}

fn new_error_token(index: usize, end: usize, message: String) -> Token {
    Token::new(index, end, TokenType::Error, 0.0, Cow::Owned(message))
}

fn new_reg_exp_body_token(index: usize, end: usize, text: &str) -> Token {
    Token::new(
        index,
        end,
        TokenType::RegExpBody,
        0.0,
        Cow::Owned(text.to_owned()),
    )
}

fn new_reg_exp_flags_token(index: usize, end: usize, text: &str) -> Token {
    Token::new(
        index,
        end,
        TokenType::RegExpFlags,
        0.0,
        Cow::Owned(text.to_owned()),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BraceKind {
    Interpolation,
    Expression,
}

struct Scanner<'a> {
    input: &'a str,
    bytes: &'a [u8],
    length: usize,
    tokens: Vec<Token>,
    peek: u32,
    index: usize,
    brace_stack: Vec<BraceKind>,
}

impl<'a> Scanner<'a> {
    fn new(input: &'a str) -> Self {
        let bytes = input.as_bytes();
        let length = bytes.len();
        let peek = if length == 0 {
            chars::EOF
        } else if bytes[0] < 0x80 {
            u32::from(bytes[0])
        } else {
            input.chars().next().map_or(chars::EOF, u32::from)
        };
        Self {
            input,
            bytes,
            length,
            tokens: Vec::with_capacity((length / 4).max(4)),
            peek,
            index: 0,
            brace_stack: Vec::new(),
        }
    }

    fn scan(mut self) -> Vec<Token> {
        while let Some(token) = self.scan_token() {
            self.tokens.push(token);
        }
        self.tokens
    }

    #[inline]
    fn at_eof(&self) -> bool {
        self.index >= self.length
    }

    #[inline]
    fn sync_peek(&mut self) {
        if self.index >= self.length {
            self.peek = chars::EOF;
        } else {
            let b = self.bytes[self.index];
            if b < 0x80 {
                self.peek = u32::from(b);
            } else {
                self.peek = self.input[self.index..]
                    .chars()
                    .next()
                    .map_or(chars::EOF, u32::from);
            }
        }
    }

    #[inline]
    fn advance(&mut self) {
        if self.index < self.length {
            let b = self.bytes[self.index];
            if b < 0x80 {
                self.index += 1;
            } else {
                let cur_len = self.input[self.index..]
                    .chars()
                    .next()
                    .map_or(1, char::len_utf8);
                self.index += cur_len;
            }
        }
        self.sync_peek();
    }

    fn prev_char_code(&self) -> u32 {
        if self.index == 0 {
            return chars::EOF;
        }
        let prev = self.bytes[self.index - 1];
        if prev < 0x80 {
            return u32::from(prev);
        }
        self.input[..self.index]
            .chars()
            .next_back()
            .map_or(chars::EOF, u32::from)
    }

    fn next_char_code(&self) -> u32 {
        if self.index >= self.length {
            return chars::EOF;
        }
        if self.bytes[self.index] < 0x80 {
            let next_idx = self.index + 1;
            if next_idx >= self.length {
                return chars::EOF;
            }
            if self.bytes[next_idx] < 0x80 {
                return u32::from(self.bytes[next_idx]);
            }
        }
        let mut iter = self.input[self.index..].chars();
        let _ = iter.next();
        iter.next().map_or(chars::EOF, u32::from)
    }

    fn prev_char_index(&self) -> usize {
        if self.index == 0 {
            return 0;
        }
        if self.bytes[self.index - 1] < 0x80 {
            return self.index - 1;
        }
        self.input[..self.index]
            .char_indices()
            .next_back()
            .map_or(0, |(idx, _)| idx)
    }

    fn scan_token(&mut self) -> Option<Token> {
        // Skip ASCII whitespace (`peek <= SPACE`) in a tight byte loop.
        if self.index < self.length && self.bytes[self.index] <= b' ' {
            self.index += 1;
            while self.index < self.length && self.bytes[self.index] <= b' ' {
                self.index += 1;
            }
            self.sync_peek();
        }

        if self.at_eof() {
            return None;
        }

        let peek = self.peek;
        let start = self.index;

        if is_identifier_start(peek) {
            return Some(self.scan_identifier());
        }

        if chars::is_digit(peek) {
            return Some(self.scan_number(start));
        }

        match peek {
            chars::PERIOD => {
                self.advance();
                if chars::is_digit(self.peek) {
                    return Some(self.scan_number(start));
                }
                if self.peek != chars::PERIOD {
                    return Some(new_character_token(start, self.index, chars::PERIOD));
                }
                self.advance();
                if self.peek == chars::PERIOD {
                    self.advance();
                    return Some(new_operator_token(start, self.index, "..."));
                }
                let ch = char::from_u32(peek).unwrap_or('.');
                return Some(self.error(&format!("Unexpected character [{ch}]"), 0));
            }
            chars::LPAREN
            | chars::RPAREN
            | chars::LBRACKET
            | chars::RBRACKET
            | chars::COMMA
            | chars::COLON
            | chars::SEMICOLON => return Some(self.scan_character(start, peek)),
            chars::LBRACE => return Some(self.scan_open_brace(start, peek)),
            chars::RBRACE => return Some(self.scan_close_brace(start, peek)),
            chars::SQ | chars::DQ => return Some(self.scan_string()),
            chars::BT => {
                self.advance();
                return Some(self.scan_template_literal_part(start));
            }
            chars::HASH => return Some(self.scan_private_identifier()),
            chars::PLUS | chars::MINUS => return Some(self.scan_plus_or_minus(start, peek)),
            chars::SLASH => {
                if self.is_start_of_regex() {
                    return Some(self.scan_regex(start));
                }
                return Some(self.scan_two_char_operator(start, "/", chars::EQ, "/="));
            }
            chars::PERCENT => {
                return Some(self.scan_two_char_operator(start, "%", chars::EQ, "%="));
            }
            chars::CARET => return Some(self.scan_operator(start, "^")),
            chars::STAR => return Some(self.scan_star(start)),
            chars::QUESTION => return Some(self.scan_question(start)),
            chars::LT => {
                return Some(self.scan_two_char_operator(start, "<", chars::EQ, "<="));
            }
            chars::GT => {
                return Some(self.scan_two_char_operator(start, ">", chars::EQ, ">="));
            }
            chars::BANG => {
                return Some(self.scan_three_char_operator(
                    start,
                    "!",
                    chars::EQ,
                    "!=",
                    chars::EQ,
                    "!==",
                ));
            }
            chars::EQ => return Some(self.scan_equals(start)),
            chars::AMPERSAND => {
                return Some(self.scan_three_char_operator(
                    start,
                    "&",
                    chars::AMPERSAND,
                    "&&",
                    chars::EQ,
                    "&&=",
                ));
            }
            chars::BAR => {
                return Some(self.scan_three_char_operator(
                    start,
                    "|",
                    chars::BAR,
                    "||",
                    chars::EQ,
                    "||=",
                ));
            }
            chars::NBSP => {
                while !self.at_eof() && chars::is_whitespace(self.peek) {
                    self.advance();
                }
                return self.scan_token();
            }
            _ => {}
        }

        let ch = char::from_u32(peek).unwrap_or(char::REPLACEMENT_CHARACTER);
        self.advance();
        Some(self.error(&format!("Unexpected character [{ch}]"), 0))
    }

    fn scan_character(&mut self, start: usize, code: u32) -> Token {
        self.advance();
        new_character_token(start, self.index, code)
    }

    fn scan_operator(&mut self, start: usize, op: &'static str) -> Token {
        self.advance();
        new_operator_token(start, self.index, op)
    }

    fn scan_open_brace(&mut self, start: usize, code: u32) -> Token {
        self.brace_stack.push(BraceKind::Expression);
        self.advance();
        new_character_token(start, self.index, code)
    }

    fn scan_close_brace(&mut self, start: usize, code: u32) -> Token {
        self.advance();
        if self.brace_stack.pop() == Some(BraceKind::Interpolation) {
            self.tokens
                .push(new_character_token(start, self.index, chars::RBRACE));
            return self.scan_template_literal_part(self.index);
        }
        new_character_token(start, self.index, code)
    }

    fn scan_two_char_operator(
        &mut self,
        start: usize,
        one: &'static str,
        two_code: u32,
        one_two: &'static str,
    ) -> Token {
        self.advance();
        if self.peek == two_code {
            self.advance();
            new_operator_token(start, self.index, one_two)
        } else {
            new_operator_token(start, self.index, one)
        }
    }

    fn scan_three_char_operator(
        &mut self,
        start: usize,
        one: &'static str,
        two_code: u32,
        one_two: &'static str,
        three_code: u32,
        one_two_three: &'static str,
    ) -> Token {
        self.advance();
        if self.peek == two_code {
            self.advance();
            if self.peek == three_code {
                self.advance();
                return new_operator_token(start, self.index, one_two_three);
            }
            return new_operator_token(start, self.index, one_two);
        }
        new_operator_token(start, self.index, one)
    }

    fn scan_equals(&mut self, start: usize) -> Token {
        self.advance();
        if self.peek == chars::EQ {
            self.advance();
            if self.peek == chars::EQ {
                self.advance();
                return new_operator_token(start, self.index, "===");
            }
            return new_operator_token(start, self.index, "==");
        }
        if self.peek == chars::GT {
            self.advance();
            return new_operator_token(start, self.index, "=>");
        }
        new_operator_token(start, self.index, "=")
    }

    fn scan_identifier(&mut self) -> Token {
        let start = self.index;
        self.index += 1;
        while self.index < self.length && is_identifier_part(u32::from(self.bytes[self.index])) {
            self.index += 1;
        }
        self.sync_peek();
        let s = &self.input[start..self.index];
        if let Some(kw) = match_keyword(s) {
            new_keyword_token(start, self.index, kw)
        } else {
            new_identifier_token(start, self.index, s)
        }
    }

    fn scan_private_identifier(&mut self) -> Token {
        let start = self.index;
        self.advance();
        if !is_identifier_start(self.peek) {
            return self.error("Invalid character [#]", -1);
        }
        while is_identifier_part(self.peek) {
            self.advance();
        }
        let identifier_name = &self.input[start..self.index];
        new_private_identifier_token(start, self.index, identifier_name)
    }

    fn scan_number(&mut self, start: usize) -> Token {
        let mut simple = self.index == start;
        let first_code = self.peek;
        let mut has_separators = false;
        self.advance(); // Skip initial digit.

        // Hexadecimal integer literal (`0x...` or `0X...`)
        if simple && first_code == chars::CHAR_0 && (self.peek == chars::x || self.peek == chars::X)
        {
            self.advance();
            if !chars::is_ascii_hex_digit(self.peek) {
                return self.error("Invalid hexadecimal number", -1);
            }
            while !self.at_eof() {
                if chars::is_ascii_hex_digit(self.peek) {
                    self.advance();
                } else if self.peek == chars::UNDERSCORE {
                    if !chars::is_ascii_hex_digit(self.prev_char_code())
                        || !chars::is_ascii_hex_digit(self.next_char_code())
                    {
                        return self.error("Invalid numeric separator", 0);
                    }
                    has_separators = true;
                    self.advance();
                } else {
                    break;
                }
            }
            let raw = &self.input[start + 2..self.index];
            let cleaned;
            let hex_str = if has_separators {
                cleaned = raw.replace('_', "");
                cleaned.as_str()
            } else {
                raw
            };
            let value = u128::from_str_radix(hex_str, 16).map_or(f64::NAN, |v| v as f64);
            return new_number_token(start, self.index, value);
        }

        loop {
            if chars::is_digit(self.peek) {
                // Keep scanning digits.
            } else if self.peek == chars::UNDERSCORE {
                if !chars::is_digit(self.prev_char_code())
                    || !chars::is_digit(self.next_char_code())
                {
                    return self.error("Invalid numeric separator", 0);
                }
                has_separators = true;
            } else if self.peek == chars::PERIOD {
                simple = false;
            } else if is_exponent_start(self.peek) {
                self.advance();
                if is_exponent_sign(self.peek) {
                    self.advance();
                }
                if !chars::is_digit(self.peek) {
                    return self.error("Invalid exponent", -1);
                }
                simple = false;
            } else {
                break;
            }
            self.advance();
        }

        let raw = &self.input[start..self.index];
        let cleaned;
        let num_str = if has_separators {
            cleaned = raw.replace('_', "");
            cleaned.as_str()
        } else {
            raw
        };
        let value = if simple {
            parse_int_auto_radix(num_str)
        } else {
            num_str.parse::<f64>().unwrap_or(f64::NAN)
        };
        new_number_token(start, self.index, value)
    }

    fn scan_string(&mut self) -> Token {
        let start = self.index;
        let quote = self.peek;
        self.advance(); // Skip initial quote.

        let mut buffer = String::new();
        let mut marker = self.index;

        while self.peek != quote {
            if self.peek == chars::BACKSLASH {
                match self.scan_string_backslash(buffer, marker) {
                    Ok(updated) => {
                        buffer = updated;
                        marker = self.index;
                    }
                    Err(err_tok) => return err_tok,
                }
            } else if self.at_eof() {
                return self.error("Unterminated quote", 0);
            } else {
                self.advance();
            }
        }

        buffer.push_str(&self.input[marker..self.index]);
        self.advance(); // Skip terminating quote.

        Token::new_string(start, self.index, buffer, StringTokenKind::Plain)
    }

    fn scan_question(&mut self, start: usize) -> Token {
        self.advance();
        if self.peek == chars::QUESTION {
            self.advance();
            if self.peek == chars::EQ {
                self.advance();
                return new_operator_token(start, self.index, "??=");
            }
            return new_operator_token(start, self.index, "??");
        }
        if self.peek == chars::PERIOD {
            self.advance();
            return new_operator_token(start, self.index, "?.");
        }
        new_operator_token(start, self.index, "?")
    }

    fn scan_template_literal_part(&mut self, start: usize) -> Token {
        let mut buffer = String::new();
        let mut marker = self.index;

        while self.peek != chars::BT {
            if self.peek == chars::BACKSLASH {
                match self.scan_string_backslash(buffer, marker) {
                    Ok(updated) => {
                        buffer = updated;
                        marker = self.index;
                    }
                    Err(err_tok) => return err_tok,
                }
            } else if self.peek == chars::DOLLAR {
                let dollar = self.index;
                self.advance();
                if self.peek == chars::LBRACE {
                    self.brace_stack.push(BraceKind::Interpolation);
                    buffer.push_str(&self.input[marker..dollar]);
                    self.tokens.push(Token::new_string(
                        start,
                        dollar,
                        buffer,
                        StringTokenKind::TemplateLiteralPart,
                    ));
                    self.advance();
                    return new_operator_token(dollar, self.index, "${");
                }
            } else if self.at_eof() {
                return self.error("Unterminated template literal", 0);
            } else {
                self.advance();
            }
        }

        buffer.push_str(&self.input[marker..self.index]);
        self.advance();
        Token::new_string(
            start,
            self.index,
            buffer,
            StringTokenKind::TemplateLiteralEnd,
        )
    }

    fn error(&self, message: &str, offset: isize) -> Token {
        let position = if offset < 0 {
            self.prev_char_index()
        } else {
            self.index.saturating_add(offset as usize)
        };
        new_error_token(
            position,
            self.index,
            format!(
                "Lexer Error: {message} at column {position} in expression [{}]",
                self.input
            ),
        )
    }

    fn scan_string_backslash(
        &mut self,
        mut buffer: String,
        marker: usize,
    ) -> Result<String, Token> {
        buffer.push_str(&self.input[marker..self.index]);
        self.advance();
        let unescaped_code = if self.peek == chars::u {
            let after_u = if self.index < self.length {
                &self.input[self.index + 1..]
            } else {
                ""
            };
            let hex: String = after_u.chars().take(4).collect();
            if hex.len() == 4 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                let code = u32::from_str_radix(&hex, 16).unwrap_or(0);
                for _ in 0..5 {
                    self.advance();
                }
                code
            } else {
                return Err(self.error(&format!("Invalid unicode escape [\\u{hex}]"), 0));
            }
        } else {
            let code = unescape(self.peek);
            self.advance();
            code
        };
        let ch = char::from_u32(unescaped_code).unwrap_or(char::REPLACEMENT_CHARACTER);
        buffer.push(ch);
        Ok(buffer)
    }

    fn scan_plus_or_minus(&mut self, start: usize, code: u32) -> Token {
        self.advance();
        if code == chars::PLUS {
            if self.peek == chars::PLUS {
                self.advance();
                return new_operator_token(start, self.index, "++");
            }
            if self.peek == chars::EQ {
                self.advance();
                return new_operator_token(start, self.index, "+=");
            }
            new_operator_token(start, self.index, "+")
        } else {
            if self.peek == chars::MINUS {
                self.advance();
                return new_operator_token(start, self.index, "--");
            }
            if self.peek == chars::EQ {
                self.advance();
                return new_operator_token(start, self.index, "-=");
            }
            new_operator_token(start, self.index, "-")
        }
    }

    fn scan_star(&mut self, start: usize) -> Token {
        self.advance();
        if self.peek == chars::STAR {
            self.advance();
            if self.peek == chars::EQ {
                self.advance();
                return new_operator_token(start, self.index, "**=");
            }
            return new_operator_token(start, self.index, "**");
        }
        if self.peek == chars::EQ {
            self.advance();
            return new_operator_token(start, self.index, "*=");
        }
        new_operator_token(start, self.index, "*")
    }

    fn is_start_of_regex(&self) -> bool {
        let Some(prev_token) = self.tokens.last() else {
            return true;
        };

        if prev_token.is_operator("!") {
            let before_prev = if self.tokens.len() > 1 {
                Some(&self.tokens[self.tokens.len() - 2])
            } else {
                None
            };
            return match before_prev {
                None => true,
                Some(tok) => {
                    tok.token_type != TokenType::Identifier
                        && !tok.is_character(chars::RPAREN)
                        && !tok.is_character(chars::RBRACKET)
                }
            };
        }

        prev_token.token_type == TokenType::Operator
            || prev_token.is_character(chars::LPAREN)
            || prev_token.is_character(chars::LBRACKET)
            || prev_token.is_character(chars::COMMA)
            || prev_token.is_character(chars::COLON)
    }

    fn scan_regex(&mut self, token_start: usize) -> Token {
        self.advance();
        let text_start = self.index;
        let mut in_escape = false;
        let mut in_character_class = false;

        loop {
            if self.at_eof() {
                return self.error("Unterminated regular expression", 0);
            }
            let peek = self.peek;
            if in_escape {
                in_escape = false;
            } else if peek == chars::BACKSLASH {
                in_escape = true;
            } else if peek == chars::LBRACKET {
                in_character_class = true;
            } else if peek == chars::RBRACKET {
                in_character_class = false;
            } else if peek == chars::SLASH && !in_character_class {
                break;
            }
            self.advance();
        }

        let value = &self.input[text_start..self.index];
        self.advance();
        let body_token = new_reg_exp_body_token(token_start, self.index, value);
        if let Some(flags_token) = self.scan_regex_flags(self.index) {
            self.tokens.push(body_token);
            return flags_token;
        }
        body_token
    }

    fn scan_regex_flags(&mut self, start: usize) -> Option<Token> {
        if !chars::is_ascii_letter(self.peek) {
            return None;
        }
        while chars::is_ascii_letter(self.peek) {
            self.advance();
        }
        Some(new_reg_exp_flags_token(
            start,
            self.index,
            &self.input[start..self.index],
        ))
    }
}

const fn is_identifier_start(code: u32) -> bool {
    (chars::a <= code && code <= chars::z)
        || (chars::A <= code && code <= chars::Z)
        || code == chars::UNDERSCORE
        || code == chars::DOLLAR
}

const fn is_identifier_part(code: u32) -> bool {
    chars::is_ascii_letter(code)
        || chars::is_digit(code)
        || code == chars::UNDERSCORE
        || code == chars::DOLLAR
}

const fn is_exponent_start(code: u32) -> bool {
    code == chars::e || code == chars::E
}

const fn is_exponent_sign(code: u32) -> bool {
    code == chars::MINUS || code == chars::PLUS
}

const fn unescape(code: u32) -> u32 {
    match code {
        chars::n => chars::LF,
        chars::f => chars::FF,
        chars::r => chars::CR,
        chars::t => chars::TAB,
        chars::v => chars::VTAB,
        _ => code,
    }
}

fn parse_int_auto_radix(text: &str) -> f64 {
    if let Some(hex) = text
        .strip_prefix("0x")
        .or_else(|| text.strip_prefix("0X"))
    {
        return u128::from_str_radix(hex, 16).map_or(f64::NAN, |v| v as f64);
    }
    if let Ok(v) = text.parse::<i64>() {
        return v as f64;
    }
    text.parse::<f64>().unwrap_or(f64::NAN)
}
