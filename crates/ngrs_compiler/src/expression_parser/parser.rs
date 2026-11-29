//! Port of `@angular/compiler/src/expression_parser/parser.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/expression_parser/parser.ts`

use rustc_hash::{FxHashMap, FxHashSet};

use crate::chars;
use crate::expression_parser::ast::{
    AST, ASTWithSource, AbsoluteSourceSpan, ArrowFunction, ArrowFunctionIdentifierParameter,
    ArrowFunctionParameter, AstLocation, Binary, BindingPipe, Call, Chain, Conditional, EmptyExpr,
    ExpressionBinding, ImplicitReceiver, Interpolation, KeyedRead, LiteralArray, LiteralMap,
    LiteralMapKey, LiteralMapPropertyKey, LiteralMapSpreadKey, LiteralPrimitive,
    LiteralPrimitiveValue, NonNullAssert, ParenthesizedExpression, ParseSpan, PrefixNot,
    PropertyRead, RecursiveAstVisitor, RegularExpressionLiteral, SafeCall, SafeKeyedRead,
    SafePropertyRead, SpreadElement, TaggedTemplateLiteral, TemplateBinding,
    TemplateBindingIdentifier, TemplateLiteral, TemplateLiteralElement, ThisReceiver,
    TypeofExpression, Unary, VariableBinding, VoidExpression, unwrap_write_target,
};
use crate::expression_parser::lexer::{EOF, Lexer, StringTokenKind, Token, TokenType};
use crate::util::{ParseError, ParseSourceSpan};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterpolationPiece {
    pub text: String,
    pub start: usize,
    pub end: usize,
}

impl InterpolationPiece {
    pub fn new(text: impl Into<String>, start: usize, end: usize) -> Self {
        Self {
            text: text.into(),
            start,
            end,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitInterpolation {
    pub strings: Vec<InterpolationPiece>,
    pub expressions: Vec<InterpolationPiece>,
    pub offsets: Vec<usize>,
}

impl SplitInterpolation {
    pub fn new(
        strings: Vec<InterpolationPiece>,
        expressions: Vec<InterpolationPiece>,
        offsets: Vec<usize>,
    ) -> Self {
        Self {
            strings,
            expressions,
            offsets,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TemplateBindingParseResult {
    pub template_bindings: Vec<TemplateBinding>,
    pub warnings: Vec<String>,
    pub errors: Vec<ParseError>,
}

impl TemplateBindingParseResult {
    pub fn new(
        template_bindings: Vec<TemplateBinding>,
        warnings: Vec<String>,
        errors: Vec<ParseError>,
    ) -> Self {
        Self {
            template_bindings,
            warnings,
            errors,
        }
    }
}

/// Metadata for an interpolated HTML token used to map decoded entity offsets back to original
/// template source spans.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterpolatedToken {
    pub is_encoded_entity: bool,
    pub parts: Vec<String>,
    pub source_span: ParseSourceSpan,
}

/// Source location input accepted by [`Parser::wrap_literal_primitive`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceSpanOrLocation<'a> {
    Span(&'a ParseSourceSpan),
    Location(&'a str),
}

impl<'a> From<&'a ParseSourceSpan> for SourceSpanOrLocation<'a> {
    fn from(span: &'a ParseSourceSpan) -> Self {
        Self::Span(span)
    }
}

impl<'a> From<&'a str> for SourceSpanOrLocation<'a> {
    fn from(loc: &'a str) -> Self {
        Self::Location(loc)
    }
}

/// Represents the possible parse modes to be used as a bitmask.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ParseFlags(u8);

impl ParseFlags {
    pub const NONE: Self = Self(0);
    pub const ACTION: Self = Self(1 << 0);

    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) != 0
    }
}

fn safe_slice(s: &str, start: usize, end: usize) -> &str {
    let len = s.len();
    let mut lo = start.min(len);
    let mut hi = end.min(len);
    if lo > hi {
        std::mem::swap(&mut lo, &mut hi);
    }
    while lo > 0 && !s.is_char_boundary(lo) {
        lo -= 1;
    }
    while hi < len && !s.is_char_boundary(hi) {
        hi += 1;
    }
    &s[lo..hi]
}

/// Angular template expression parser.
#[derive(Debug, Clone, Default)]
pub struct Parser {
    lexer: Lexer,
}

impl Parser {
    pub const fn new(lexer: Lexer) -> Self {
        Self { lexer }
    }

    pub fn parse_action(
        &self,
        input: &str,
        parse_source_span: &ParseSourceSpan,
        absolute_offset: usize,
    ) -> ASTWithSource {
        let mut errors = Vec::new();
        self.check_no_interpolation(&mut errors, input, parse_source_span);
        let (source_to_lex, _) = Self::strip_comments(input);
        let tokens = self.lexer.tokenize(source_to_lex);
        let ast = ParseAST::new(
            input,
            parse_source_span,
            absolute_offset,
            &tokens,
            ParseFlags::ACTION,
            &mut errors,
            0,
        )
        .parse_chain();

        ASTWithSource::from_span(
            ast,
            Some(input.to_string()),
            parse_source_span,
            absolute_offset,
            errors,
        )
    }

    pub fn parse_binding(
        &self,
        input: &str,
        parse_source_span: &ParseSourceSpan,
        absolute_offset: usize,
    ) -> ASTWithSource {
        let mut errors = Vec::new();
        let ast = self.parse_binding_ast(input, parse_source_span, absolute_offset, &mut errors);
        ASTWithSource::from_span(
            ast,
            Some(input.to_string()),
            parse_source_span,
            absolute_offset,
            errors,
        )
    }

    pub fn parse_simple_binding(
        &self,
        input: &str,
        parse_source_span: &ParseSourceSpan,
        absolute_offset: usize,
    ) -> ASTWithSource {
        let mut errors = Vec::new();
        let ast = self.parse_binding_ast(input, parse_source_span, absolute_offset, &mut errors);
        let simple_expr_errors = Self::check_simple_expression(&ast);
        if !simple_expr_errors.is_empty() {
            errors.push(get_parse_error(
                &format!(
                    "Host binding expression cannot contain {}",
                    simple_expr_errors.join(" ")
                ),
                input,
                "",
                parse_source_span,
            ));
        }
        ASTWithSource::from_span(
            ast,
            Some(input.to_string()),
            parse_source_span,
            absolute_offset,
            errors,
        )
    }

    fn check_simple_expression(ast: &AST) -> Vec<String> {
        let mut checker = SimpleExpressionChecker::default();
        checker.visit(ast);
        checker.errors
    }

    fn parse_binding_ast(
        &self,
        input: &str,
        parse_source_span: &ParseSourceSpan,
        absolute_offset: usize,
        errors: &mut Vec<ParseError>,
    ) -> AST {
        self.check_no_interpolation(errors, input, parse_source_span);
        let (source_to_lex, _) = Self::strip_comments(input);
        let tokens = self.lexer.tokenize(source_to_lex);
        ParseAST::new(
            input,
            parse_source_span,
            absolute_offset,
            &tokens,
            ParseFlags::NONE,
            errors,
            0,
        )
        .parse_chain()
    }

    pub fn parse_template_bindings(
        &self,
        template_key: &str,
        template_value: &str,
        parse_source_span: &ParseSourceSpan,
        absolute_key_offset: usize,
        absolute_value_offset: usize,
    ) -> TemplateBindingParseResult {
        let tokens = self.lexer.tokenize(template_value);
        let mut errors = Vec::new();
        let mut parser = ParseAST::new(
            template_value,
            parse_source_span,
            absolute_value_offset,
            &tokens,
            ParseFlags::NONE,
            &mut errors,
            0,
        );
        let bindings = parser.parse_template_bindings(&TemplateBindingIdentifier::new(
            template_key,
            AbsoluteSourceSpan::new(
                absolute_key_offset,
                absolute_key_offset + template_key.len(),
            ),
        ));
        TemplateBindingParseResult::new(bindings, Vec::new(), errors)
    }

    pub fn parse_interpolation(
        &self,
        input: &str,
        parse_source_span: &ParseSourceSpan,
        absolute_offset: usize,
        interpolated_tokens: Option<&[InterpolatedToken]>,
    ) -> Option<ASTWithSource> {
        if !input.contains("{{") {
            return None;
        }
        let mut errors = Vec::new();
        let (strings, expr_slices, offsets) = self.split_interpolation_slices(
            input,
            parse_source_span,
            &mut errors,
            interpolated_tokens,
        );
        if expr_slices.is_empty() {
            return None;
        }

        let mut expression_nodes = Vec::with_capacity(expr_slices.len());

        for (i, &(expression_text, expr_start)) in expr_slices.iter().enumerate() {
            let expression_span = interpolated_tokens
                .and_then(|toks| toks.get(i * 2 + 1))
                .map(|t| &t.source_span);
            let (source_to_lex, has_comments) = Self::strip_comments(expression_text);
            let tokens = self.lexer.tokenize(source_to_lex);

            if has_comments && source_to_lex.trim().is_empty() && tokens.is_empty() {
                errors.push(get_parse_error(
                    "Interpolation expression cannot only contain a comment",
                    input,
                    &format!("at column {expr_start} in"),
                    parse_source_span,
                ));
                continue;
            }

            let ast_input = if expression_span.is_some() {
                expression_text
            } else {
                input
            };
            let ast_span = expression_span.unwrap_or(parse_source_span);
            let ast = ParseAST::new(
                ast_input,
                ast_span,
                absolute_offset,
                &tokens,
                ParseFlags::NONE,
                &mut errors,
                offsets[i],
            )
            .parse_chain();
            expression_nodes.push(ast);
        }

        Some(Self::create_interpolation_ast(
            strings,
            expression_nodes,
            input,
            AstLocation::from_span(parse_source_span),
            absolute_offset,
            errors,
        ))
    }

    pub fn parse_interpolation_expression(
        &self,
        expression: &str,
        parse_source_span: &ParseSourceSpan,
        absolute_offset: usize,
    ) -> ASTWithSource {
        let (source_to_lex, _) = Self::strip_comments(expression);
        let tokens = self.lexer.tokenize(source_to_lex);
        let mut errors = Vec::new();
        let ast = ParseAST::new(
            expression,
            parse_source_span,
            absolute_offset,
            &tokens,
            ParseFlags::NONE,
            &mut errors,
            0,
        )
        .parse_chain();
        let strings = vec![String::new(), String::new()];
        Self::create_interpolation_ast(
            strings,
            vec![ast],
            expression,
            AstLocation::from_span(parse_source_span),
            absolute_offset,
            errors,
        )
    }

    fn create_interpolation_ast(
        strings: Vec<String>,
        expressions: Vec<AST>,
        input: &str,
        location: AstLocation,
        absolute_offset: usize,
        errors: Vec<ParseError>,
    ) -> ASTWithSource {
        let span = ParseSpan::new(0, input.len());
        let interpolation = AST::Interpolation(Interpolation::new(
            span,
            span.to_absolute(absolute_offset),
            strings,
            expressions,
        ));
        ASTWithSource::new(
            interpolation,
            Some(input.to_string()),
            location,
            absolute_offset,
            errors,
        )
    }

    fn split_interpolation_slices<'a>(
        &self,
        input: &'a str,
        parse_source_span: &ParseSourceSpan,
        errors: &mut Vec<ParseError>,
        interpolated_tokens: Option<&[InterpolatedToken]>,
    ) -> (Vec<String>, Vec<(&'a str, usize)>, Vec<usize>) {
        let mut strings: Vec<String> = Vec::new();
        let mut expressions: Vec<(&'a str, usize)> = Vec::new();
        let mut offsets: Vec<usize> = Vec::new();
        let input_to_template_index_map = interpolated_tokens
            .filter(|toks| toks.iter().any(|t| t.is_encoded_entity))
            .map(get_index_map_for_original_template);

        let mut i = 0usize;
        let mut at_interpolation = false;
        let mut extend_last_string = false;
        let interp_start = "{{";
        let interp_end = "}}";

        while i < input.len() {
            if !at_interpolation {
                let start = i;
                i = input[i..]
                    .find(interp_start)
                    .map_or(input.len(), |pos| i + pos);
                strings.push(input[start..i].to_owned());
                at_interpolation = true;
            } else {
                let full_start = i;
                let expr_start = full_start + interp_start.len();
                let Some(expr_end) = Self::get_interpolation_end_index(input, interp_end, expr_start)
                else {
                    at_interpolation = false;
                    extend_last_string = true;
                    break;
                };
                let full_end = expr_end + interp_end.len();
                let text = &input[expr_start..expr_end];
                if text.trim().is_empty() {
                    errors.push(get_parse_error(
                        "Blank expressions are not allowed in interpolated strings",
                        input,
                        &format!("at column {i} in"),
                        parse_source_span,
                    ));
                }
                expressions.push((text, full_start));
                let start_in_original_template = input_to_template_index_map
                    .as_ref()
                    .and_then(|m| m.get(&full_start).copied())
                    .unwrap_or(full_start);
                offsets.push(start_in_original_template + interp_start.len());

                i = full_end;
                at_interpolation = false;
            }
        }

        if !at_interpolation {
            if extend_last_string {
                if let Some(last) = strings.last_mut() {
                    last.push_str(&input[i..]);
                }
            } else {
                strings.push(input[i..].to_owned());
            }
        }

        (strings, expressions, offsets)
    }

    pub fn split_interpolation(
        &self,
        input: &str,
        parse_source_span: &ParseSourceSpan,
        errors: &mut Vec<ParseError>,
        interpolated_tokens: Option<&[InterpolatedToken]>,
    ) -> SplitInterpolation {
        let mut strings: Vec<InterpolationPiece> = Vec::new();
        let mut expressions: Vec<InterpolationPiece> = Vec::new();
        let mut offsets: Vec<usize> = Vec::new();
        let input_to_template_index_map = interpolated_tokens
            .filter(|toks| toks.iter().any(|t| t.is_encoded_entity))
            .map(get_index_map_for_original_template);

        let mut i = 0usize;
        let mut at_interpolation = false;
        let mut extend_last_string = false;
        let interp_start = "{{";
        let interp_end = "}}";

        while i < input.len() {
            if !at_interpolation {
                let start = i;
                i = input[i..]
                    .find(interp_start)
                    .map_or(input.len(), |pos| i + pos);
                let text = &input[start..i];
                strings.push(InterpolationPiece::new(text, start, i));
                at_interpolation = true;
            } else {
                let full_start = i;
                let expr_start = full_start + interp_start.len();
                let Some(expr_end) = Self::get_interpolation_end_index(input, interp_end, expr_start)
                else {
                    at_interpolation = false;
                    extend_last_string = true;
                    break;
                };
                let full_end = expr_end + interp_end.len();
                let text = &input[expr_start..expr_end];
                if text.trim().is_empty() {
                    errors.push(get_parse_error(
                        "Blank expressions are not allowed in interpolated strings",
                        input,
                        &format!("at column {i} in"),
                        parse_source_span,
                    ));
                }
                expressions.push(InterpolationPiece::new(text, full_start, full_end));
                let start_in_original_template = input_to_template_index_map
                    .as_ref()
                    .and_then(|m| m.get(&full_start).copied())
                    .unwrap_or(full_start);
                offsets.push(start_in_original_template + interp_start.len());

                i = full_end;
                at_interpolation = false;
            }
        }

        if !at_interpolation {
            if extend_last_string {
                if let Some(piece) = strings.last_mut() {
                    piece.text.push_str(&input[i..]);
                    piece.end = input.len();
                }
            } else {
                strings.push(InterpolationPiece::new(&input[i..], i, input.len()));
            }
        }

        SplitInterpolation::new(strings, expressions, offsets)
    }

    pub fn wrap_literal_primitive<'a>(
        &self,
        input: Option<&str>,
        source_span_or_location: impl Into<SourceSpanOrLocation<'a>>,
        absolute_offset: usize,
    ) -> ASTWithSource {
        let len = input.map_or(0, str::len);
        let span = ParseSpan::new(0, len);
        let value = match input {
            Some(s) => LiteralPrimitiveValue::String(s.to_string()),
            None => LiteralPrimitiveValue::Null,
        };
        let location = match source_span_or_location.into() {
            SourceSpanOrLocation::Location(loc) => AstLocation::from(loc),
            SourceSpanOrLocation::Span(sp) => AstLocation::from_span(sp),
        };
        ASTWithSource::new(
            AST::LiteralPrimitive(LiteralPrimitive::new(
                span,
                span.to_absolute(absolute_offset),
                value,
            )),
            input.map(str::to_string),
            location,
            absolute_offset,
            Vec::new(),
        )
    }

    fn strip_comments(input: &str) -> (&str, bool) {
        match Self::comment_start(input) {
            Some(idx) => (&input[..idx], true),
            None => (input, false),
        }
    }

    fn comment_start(input: &str) -> Option<usize> {
        if !input.as_bytes().contains(&b'/') {
            return None;
        }
        let mut outer_quote: Option<u32> = None;
        let mut iter = input.char_indices().peekable();
        while let Some((i, ch)) = iter.next() {
            let Some(&(_, next_ch)) = iter.peek() else {
                break;
            };
            let code = u32::from(ch);
            let next_code = u32::from(next_ch);

            if code == chars::BACKSLASH {
                let _ = iter.next();
                continue;
            }

            if code == chars::SLASH && next_code == chars::SLASH && outer_quote.is_none() {
                return Some(i);
            }

            if outer_quote == Some(code) {
                outer_quote = None;
            } else if outer_quote.is_none() && chars::is_quote(code) {
                outer_quote = Some(code);
            }
        }
        None
    }

    fn check_no_interpolation(
        &self,
        errors: &mut Vec<ParseError>,
        input: &str,
        parse_source_span: &ParseSourceSpan,
    ) {
        if !input.contains("{{") {
            return;
        }
        let mut start_index: Option<usize> = None;
        let mut end_index: Option<usize> = None;

        for char_index in Self::unquoted_char_indices(input, 0) {
            if start_index.is_none() {
                if input[char_index..].starts_with("{{") {
                    start_index = Some(char_index);
                }
            } else {
                end_index = Self::get_interpolation_end_index(input, "}}", char_index);
                if end_index.is_some() {
                    break;
                }
            }
        }

        if let (Some(start), Some(_)) = (start_index, end_index) {
            errors.push(get_parse_error(
                "Got interpolation ({{}}) where expression was expected",
                input,
                &format!("at column {start} in"),
                parse_source_span,
            ));
        }
    }

    fn get_interpolation_end_index(
        input: &str,
        expression_end: &str,
        start: usize,
    ) -> Option<usize> {
        for char_index in Self::unquoted_char_indices(input, start) {
            if input[char_index..].starts_with(expression_end) {
                return Some(char_index);
            }
            if input[char_index..].starts_with("//") {
                return input[char_index..]
                    .find(expression_end)
                    .map(|pos| char_index + pos);
            }
        }
        None
    }

    fn unquoted_char_indices(input: &str, start: usize) -> impl Iterator<Item = usize> + '_ {
        let mut current_quote: Option<char> = None;
        let mut escape_count = 0usize;
        let slice = if start <= input.len() {
            &input[start..]
        } else {
            ""
        };
        slice.char_indices().filter_map(move |(rel_idx, ch)| {
            let idx = start + rel_idx;
            let code = u32::from(ch);
            let mut yielded = None;
            if chars::is_quote(code)
                && (current_quote.is_none() || current_quote == Some(ch))
                && escape_count.is_multiple_of(2)
            {
                current_quote = if current_quote.is_none() {
                    Some(ch)
                } else {
                    None
                };
            } else if current_quote.is_none() {
                yielded = Some(idx);
            }
            escape_count = if ch == '\\' { escape_count + 1 } else { 0 };
            yielded
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ParseContextFlags(u8);

impl ParseContextFlags {
    const NONE: Self = Self(0);
    const WRITABLE: Self = Self(1);

    const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) != 0
    }
}

const SUPPORTED_REGEX_FLAGS: &[char] = &['d', 'g', 'i', 'm', 's', 'u', 'v', 'y'];

struct ParseAST<'a> {
    input: &'a str,
    parse_source_span: &'a ParseSourceSpan,
    absolute_offset: usize,
    tokens: &'a [Token],
    parse_flags: ParseFlags,
    errors: &'a mut Vec<ParseError>,
    offset: usize,

    rparens_expected: i32,
    rbrackets_expected: i32,
    rbraces_expected: i32,
    context: ParseContextFlags,
    index: usize,
}

impl<'a> ParseAST<'a> {
    fn new(
        input: &'a str,
        parse_source_span: &'a ParseSourceSpan,
        absolute_offset: usize,
        tokens: &'a [Token],
        parse_flags: ParseFlags,
        errors: &'a mut Vec<ParseError>,
        offset: usize,
    ) -> Self {
        Self {
            input,
            parse_source_span,
            absolute_offset,
            tokens,
            parse_flags,
            errors,
            offset,
            rparens_expected: 0,
            rbrackets_expected: 0,
            rbraces_expected: 0,
            context: ParseContextFlags::NONE,
            index: 0,
        }
    }

    fn peek(&self, offset: isize) -> &'a Token {
        let i = self.index as isize + offset;
        if i >= 0 && (i as usize) < self.tokens.len() {
            &self.tokens[i as usize]
        } else {
            &EOF
        }
    }

    fn next(&self) -> &'a Token {
        self.peek(0)
    }

    fn at_eof(&self) -> bool {
        self.index >= self.tokens.len()
    }

    fn input_index(&self) -> usize {
        if self.at_eof() {
            self.current_end_index()
        } else {
            self.next().index + self.offset
        }
    }

    fn current_end_index(&self) -> usize {
        if self.index > 0 {
            let cur_token = self.peek(-1);
            return cur_token.end + self.offset;
        }
        if self.tokens.is_empty() {
            return self.input.len() + self.offset;
        }
        self.next().index + self.offset
    }

    fn current_absolute_offset(&self) -> usize {
        self.absolute_offset + self.input_index()
    }

    fn span(&self, mut start: usize, artificial_end_index: Option<usize>) -> ParseSpan {
        let mut end_index = self.current_end_index();
        if let Some(artificial) = artificial_end_index
            && artificial > end_index {
                end_index = artificial;
            }
        if start > end_index {
            std::mem::swap(&mut start, &mut end_index);
        }
        ParseSpan::new(start, end_index)
    }

    #[inline]
    fn source_span(
        &self,
        start: usize,
        artificial_end_index: Option<usize>,
    ) -> AbsoluteSourceSpan {
        self.span(start, artificial_end_index)
            .to_absolute(self.absolute_offset)
    }

    fn advance(&mut self) {
        self.index += 1;
    }

    fn with_context<T>(&mut self, flag: ParseContextFlags, cb: impl FnOnce(&mut Self) -> T) -> T {
        self.context.0 |= flag.0;
        let ret = cb(self);
        self.context.0 ^= flag.0;
        ret
    }

    fn consume_optional_character(&mut self, code: u32) -> bool {
        if self.next().is_character(code) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn peek_keyword_let(&self) -> bool {
        self.next().is_keyword_let()
    }

    fn peek_keyword_as(&self) -> bool {
        self.next().is_keyword_as()
    }

    fn expect_character(&mut self, code: u32) {
        if self.consume_optional_character(code) {
            return;
        }
        let ch = char::from_u32(code).unwrap_or('?');
        self.error(format!("Missing expected {ch}"));
    }

    fn consume_optional_operator(&mut self, op: &str) -> bool {
        if self.next().is_operator(op) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn is_assignment_operator(token: &Token) -> bool {
        token.token_type == TokenType::Operator && Binary::is_assignment_operation(&token.str_value)
    }

    fn validate_increment_decrement_target(&mut self, operand: &AST) -> bool {
        if !self.parse_flags.contains(ParseFlags::ACTION) {
            self.error("Bindings cannot contain assignments");
            return false;
        }

        let target = unwrap_write_target(operand);
        if matches!(target, AST::PropertyRead(_) | AST::KeyedRead(_)) {
            return true;
        }

        if !matches!(target, AST::EmptyExpr(_)) {
            if matches!(target, AST::SafePropertyRead(_) | AST::SafeKeyedRead(_)) {
                self.error("The '?.' operator cannot be used in the assignment");
            } else {
                self.error("The expression cannot be used in the assignment");
            }
        }
        false
    }

    fn expect_operator(&mut self, operator: &str) {
        if self.consume_optional_operator(operator) {
            return;
        }
        self.error(format!("Missing expected operator {operator}"));
    }

    fn pretty_print_token(tok: &Token) -> String {
        if tok.is_eof() {
            "end of input".to_string()
        } else {
            format!("token {tok}")
        }
    }

    fn expect_identifier_or_keyword(&mut self) -> Option<String> {
        let n = self.next();
        if !n.is_identifier() && !n.is_keyword() {
            if n.is_private_identifier() {
                self.report_error_for_private_identifier(n, Some("expected identifier or keyword"));
            } else {
                let msg = format!(
                    "Unexpected {}, expected identifier or keyword",
                    Self::pretty_print_token(n)
                );
                self.error(msg);
            }
            return None;
        }
        let val = n.to_string();
        self.advance();
        Some(val)
    }

    fn expect_identifier_or_keyword_or_string(&mut self) -> String {
        let n = self.next();
        if !n.is_identifier() && !n.is_keyword() && !n.is_string() {
            if n.is_private_identifier() {
                self.report_error_for_private_identifier(
                    n,
                    Some("expected identifier, keyword or string"),
                );
            } else {
                let msg = format!(
                    "Unexpected {}, expected identifier, keyword, or string",
                    Self::pretty_print_token(n)
                );
                self.error(msg);
            }
            return String::new();
        }
        let val = n.to_string();
        self.advance();
        val
    }

    fn parse_chain(&mut self) -> AST {
        let mut exprs: Vec<AST> = Vec::new();
        let start = self.input_index();
        while self.index < self.tokens.len() {
            let expr = self.parse_pipe();
            exprs.push(expr);

            if self.consume_optional_character(chars::SEMICOLON) {
                if !self.parse_flags.contains(ParseFlags::ACTION) {
                    self.error("Binding expression cannot contain chained expression");
                }
                while self.consume_optional_character(chars::SEMICOLON) {}
            } else if self.index < self.tokens.len() {
                let error_index = self.index;
                let tok_str = self.next().to_string();
                self.error(format!("Unexpected token '{tok_str}'"));
                if self.index == error_index {
                    break;
                }
            }
        }
        if exprs.is_empty() {
            let artificial_start = self.offset;
            let artificial_end = self.offset + self.input.len();
            let sp = self.span(artificial_start, Some(artificial_end));
            let ssp = self.source_span(artificial_start, Some(artificial_end));
            return AST::EmptyExpr(EmptyExpr::new(sp, ssp));
        }
        if exprs.len() == 1 {
            return exprs.pop().unwrap();
        }
        let sp = self.span(start, None);
        let ssp = self.source_span(start, None);
        AST::Chain(Chain::new(sp, ssp, exprs))
    }

    fn parse_pipe(&mut self) -> AST {
        let start = self.input_index();
        let mut result = self.parse_expression();
        if self.consume_optional_operator("|") {
            if self.parse_flags.contains(ParseFlags::ACTION) {
                self.error("Cannot have a pipe in an action expression");
            }

            loop {
                let name_start = self.input_index();
                let mut full_span_end: Option<usize> = None;
                let (name_id, name_span) = if let Some(id) = self.expect_identifier_or_keyword() {
                    let ns = self.source_span(name_start, None);
                    (id, ns)
                } else {
                    let end = if !self.at_eof() {
                        self.next().index + self.offset
                    } else {
                        self.input.len() + self.offset
                    };
                    full_span_end = Some(end);
                    let ns = ParseSpan::new(end, end).to_absolute(self.absolute_offset);
                    (String::new(), ns)
                };

                let mut args = Vec::new();
                while self.consume_optional_character(chars::COLON) {
                    args.push(self.parse_expression());
                }
                let sp = self.span(start, None);
                let ssp = self.source_span(start, full_span_end);
                result = AST::BindingPipe(BindingPipe::new(sp, ssp, result, name_id, args, name_span));

                if !self.consume_optional_operator("|") {
                    break;
                }
            }
        }
        result
    }

    fn parse_expression(&mut self) -> AST {
        self.parse_conditional()
    }

    fn parse_conditional(&mut self) -> AST {
        let start = self.input_index();
        let result = self.parse_logical_or();

        if self.consume_optional_operator("?") {
            let yes = self.parse_pipe();
            let no = if !self.consume_optional_character(chars::COLON) {
                let end = self.input_index();
                let expression = safe_slice(self.input, start, end);
                self.error(format!(
                    "Conditional expression {expression} requires all 3 expressions"
                ));
                let sp = self.span(start, None);
                let ssp = self.source_span(start, None);
                AST::EmptyExpr(EmptyExpr::new(sp, ssp))
            } else {
                self.parse_pipe()
            };
            let sp = self.span(start, None);
            let ssp = self.source_span(start, None);
            AST::Conditional(Conditional::new(sp, ssp, result, yes, no))
        } else {
            result
        }
    }

    fn parse_logical_or(&mut self) -> AST {
        let start = self.input_index();
        let mut result = self.parse_logical_and();
        while self.consume_optional_operator("||") {
            let right = self.parse_logical_and();
            let sp = self.span(start, None);
            let ssp = self.source_span(start, None);
            result = AST::Binary(Binary::new(sp, ssp, "||", result, right));
        }
        result
    }

    fn parse_logical_and(&mut self) -> AST {
        let start = self.input_index();
        let mut result = self.parse_nullish_coalescing();
        while self.consume_optional_operator("&&") {
            let right = self.parse_nullish_coalescing();
            let sp = self.span(start, None);
            let ssp = self.source_span(start, None);
            result = AST::Binary(Binary::new(sp, ssp, "&&", result, right));
        }
        result
    }

    fn parse_nullish_coalescing(&mut self) -> AST {
        let start = self.input_index();
        let mut result = self.parse_equality();
        while self.consume_optional_operator("??") {
            let right = self.parse_equality();
            let sp = self.span(start, None);
            let ssp = self.source_span(start, None);
            result = AST::Binary(Binary::new(sp, ssp, "??", result, right));
        }
        result
    }

    fn parse_equality(&mut self) -> AST {
        let start = self.input_index();
        let mut result = self.parse_relational();
        while self.next().token_type == TokenType::Operator {
            let op = self.next().str_value.as_ref();
            if matches!(op, "==" | "===" | "!=" | "!==") {
                let op_owned = op.to_string();
                self.advance();
                let right = self.parse_relational();
                let sp = self.span(start, None);
                let ssp = self.source_span(start, None);
                result = AST::Binary(Binary::new(sp, ssp, op_owned, result, right));
            } else {
                break;
            }
        }
        result
    }

    fn parse_relational(&mut self) -> AST {
        let start = self.input_index();
        let mut result = self.parse_additive();
        while self.next().token_type == TokenType::Operator
            || self.next().is_keyword_in()
            || self.next().is_keyword_instance_of()
        {
            let op = self.next().str_value.as_ref();
            if matches!(op, "<" | ">" | "<=" | ">=" | "in" | "instanceof") {
                let op_owned = op.to_string();
                self.advance();
                let right = self.parse_additive();
                let sp = self.span(start, None);
                let ssp = self.source_span(start, None);
                result = AST::Binary(Binary::new(sp, ssp, op_owned, result, right));
            } else {
                break;
            }
        }
        result
    }

    fn parse_additive(&mut self) -> AST {
        let start = self.input_index();
        let mut result = self.parse_multiplicative();
        while self.next().token_type == TokenType::Operator {
            let op = self.next().str_value.as_ref();
            if matches!(op, "+" | "-") {
                let op_owned = op.to_string();
                self.advance();
                let right = self.parse_multiplicative();
                let sp = self.span(start, None);
                let ssp = self.source_span(start, None);
                result = AST::Binary(Binary::new(sp, ssp, op_owned, result, right));
            } else {
                break;
            }
        }
        result
    }

    fn parse_multiplicative(&mut self) -> AST {
        let start = self.input_index();
        let mut result = self.parse_exponentiation();
        while self.next().token_type == TokenType::Operator {
            let op = self.next().str_value.as_ref();
            if matches!(op, "*" | "%" | "/") {
                let op_owned = op.to_string();
                self.advance();
                let right = self.parse_exponentiation();
                let sp = self.span(start, None);
                let ssp = self.source_span(start, None);
                result = AST::Binary(Binary::new(sp, ssp, op_owned, result, right));
            } else {
                break;
            }
        }
        result
    }

    fn parse_exponentiation(&mut self) -> AST {
        let start = self.input_index();
        let mut result = self.parse_prefix();
        while self.next().is_operator("**") {
            let is_disallowed_unary = match &result {
                AST::Unary(u) => !Unary::is_update_operation(&u.operator),
                AST::PrefixNot(_) | AST::TypeofExpression(_) | AST::VoidExpression(_) => true,
                _ => false,
            };
            if is_disallowed_unary {
                self.error(
                    "Unary operator used immediately before exponentiation expression. Parenthesis must be used to disambiguate operator precedence",
                );
            }
            self.advance();
            let right = self.parse_exponentiation();
            let sp = self.span(start, None);
            let ssp = self.source_span(start, None);
            result = AST::Binary(Binary::new(sp, ssp, "**", result, right));
        }
        result
    }

    fn parse_prefix(&mut self) -> AST {
        if self.next().token_type == TokenType::Operator {
            let start = self.input_index();
            let op = self.next().str_value.as_ref();
            match op {
                "+" => {
                    self.advance();
                    let result = self.parse_prefix();
                    let sp = self.span(start, None);
                    let ssp = self.source_span(start, None);
                    return AST::Unary(Unary::create_plus(sp, ssp, result));
                }
                "-" => {
                    self.advance();
                    let result = self.parse_prefix();
                    let sp = self.span(start, None);
                    let ssp = self.source_span(start, None);
                    return AST::Unary(Unary::create_minus(sp, ssp, result));
                }
                "!" => {
                    self.advance();
                    let result = self.parse_prefix();
                    let sp = self.span(start, None);
                    let ssp = self.source_span(start, None);
                    return AST::PrefixNot(PrefixNot::new(sp, ssp, result));
                }
                "++" | "--" => {
                    let op_owned = op.to_string();
                    self.advance();
                    let operand = self.parse_prefix();
                    let valid = self.validate_increment_decrement_target(&operand);
                    let sp = self.span(start, None);
                    let ssp = self.source_span(start, None);
                    return if valid {
                        AST::Unary(Unary::create_prefix_update(sp, ssp, op_owned, operand))
                    } else {
                        AST::EmptyExpr(EmptyExpr::new(sp, ssp))
                    };
                }
                _ => {}
            }
        } else if self.next().is_keyword_typeof() {
            let start = self.input_index();
            self.advance();
            let result = self.parse_prefix();
            let sp = self.span(start, None);
            let ssp = self.source_span(start, None);
            return AST::TypeofExpression(TypeofExpression::new(sp, ssp, result));
        } else if self.next().is_keyword_void() {
            let start = self.input_index();
            self.advance();
            let result = self.parse_prefix();
            let sp = self.span(start, None);
            let ssp = self.source_span(start, None);
            return AST::VoidExpression(VoidExpression::new(sp, ssp, result));
        }
        self.parse_call_chain()
    }

    fn parse_call_chain(&mut self) -> AST {
        let start = self.input_index();
        let mut result = self.parse_primary();
        loop {
            if self.consume_optional_character(chars::PERIOD) {
                result = self.parse_access_member(result, start, false);
            } else if self.consume_optional_operator("?.") {
                if self.consume_optional_character(chars::LPAREN) {
                    result = self.parse_call(result, start, true);
                } else if self.consume_optional_character(chars::LBRACKET) {
                    result = self.parse_keyed_read_or_write(result, start, true);
                } else {
                    result = self.parse_access_member(result, start, true);
                }
            } else if self.consume_optional_character(chars::LBRACKET) {
                result = self.parse_keyed_read_or_write(result, start, false);
            } else if self.consume_optional_character(chars::LPAREN) {
                result = self.parse_call(result, start, false);
            } else if self.consume_optional_operator("!") {
                let sp = self.span(start, None);
                let ssp = self.source_span(start, None);
                result = AST::NonNullAssert(NonNullAssert::new(sp, ssp, result));
            } else if self.next().is_template_literal_end() {
                result = self.parse_no_interpolation_tagged_template_literal(result, start);
            } else if self.next().is_template_literal_part() {
                result = self.parse_tagged_template_literal(result, start);
            } else {
                break;
            }
        }

        if self.next().is_operator("++") || self.next().is_operator("--") {
            let op = self.next().str_value.as_ref().to_owned();
            self.advance();
            let valid = self.validate_increment_decrement_target(&result);
            let sp = self.span(start, None);
            let ssp = self.source_span(start, None);
            return if valid {
                AST::Unary(Unary::create_postfix_update(sp, ssp, op, result))
            } else {
                AST::EmptyExpr(EmptyExpr::new(sp, ssp))
            };
        }

        result
    }

    fn parse_primary(&mut self) -> AST {
        let start = self.input_index();
        if self.is_arrow_function() {
            return self.parse_arrow_function(start);
        }
        if self.consume_optional_character(chars::LPAREN) {
            self.rparens_expected += 1;
            let result = self.parse_pipe();
            if !self.consume_optional_character(chars::RPAREN) {
                self.error("Missing closing parentheses");
                self.consume_optional_character(chars::RPAREN);
            }
            self.rparens_expected -= 1;
            let sp = self.span(start, None);
            let ssp = self.source_span(start, None);
            return AST::ParenthesizedExpression(ParenthesizedExpression::new(sp, ssp, result));
        }
        if self.next().is_keyword_null() {
            self.advance();
            let sp = self.span(start, None);
            let ssp = self.source_span(start, None);
            return AST::LiteralPrimitive(LiteralPrimitive::new(
                sp,
                ssp,
                LiteralPrimitiveValue::Null,
            ));
        }
        if self.next().is_keyword_undefined() {
            self.advance();
            let sp = self.span(start, None);
            let ssp = self.source_span(start, None);
            return AST::LiteralPrimitive(LiteralPrimitive::new(
                sp,
                ssp,
                LiteralPrimitiveValue::Undefined,
            ));
        }
        if self.next().is_keyword_true() {
            self.advance();
            let sp = self.span(start, None);
            let ssp = self.source_span(start, None);
            return AST::LiteralPrimitive(LiteralPrimitive::new(
                sp,
                ssp,
                LiteralPrimitiveValue::Boolean(true),
            ));
        }
        if self.next().is_keyword_false() {
            self.advance();
            let sp = self.span(start, None);
            let ssp = self.source_span(start, None);
            return AST::LiteralPrimitive(LiteralPrimitive::new(
                sp,
                ssp,
                LiteralPrimitiveValue::Boolean(false),
            ));
        }
        if self.next().is_keyword_this() {
            self.advance();
            let sp = self.span(start, None);
            let ssp = self.source_span(start, None);
            return AST::ThisReceiver(ThisReceiver::new(sp, ssp));
        }
        if self.consume_optional_character(chars::LBRACKET) {
            return AST::LiteralArray(self.parse_literal_array(start));
        }
        if self.next().is_character(chars::LBRACE) {
            return AST::LiteralMap(self.parse_literal_map());
        }
        if self.next().is_identifier() {
            let sp = self.span(start, None);
            let ssp = self.source_span(start, None);
            let implicit = AST::ImplicitReceiver(ImplicitReceiver::new(sp, ssp));
            return self.parse_access_member(implicit, start, false);
        }
        if self.next().is_number() {
            let value = self.next().to_number();
            self.advance();
            let sp = self.span(start, None);
            let ssp = self.source_span(start, None);
            return AST::LiteralPrimitive(LiteralPrimitive::new(
                sp,
                ssp,
                LiteralPrimitiveValue::Number(value),
            ));
        }
        if self.next().is_template_literal_end() {
            return AST::TemplateLiteral(self.parse_no_interpolation_template_literal());
        }
        if self.next().is_template_literal_part() {
            return AST::TemplateLiteral(self.parse_template_literal());
        }
        if self.next().is_string() && self.next().kind == Some(StringTokenKind::Plain) {
            let literal_value = self.next().str_value.as_ref().to_owned();
            self.advance();
            let sp = self.span(start, None);
            let ssp = self.source_span(start, None);
            return AST::LiteralPrimitive(LiteralPrimitive::new(
                sp,
                ssp,
                LiteralPrimitiveValue::String(literal_value),
            ));
        }
        if self.next().is_private_identifier() {
            let tok = self.next();
            self.report_error_for_private_identifier(tok, None);
            let sp = self.span(start, None);
            let ssp = self.source_span(start, None);
            return AST::EmptyExpr(EmptyExpr::new(sp, ssp));
        }
        if self.next().is_reg_exp_body() {
            return self.parse_regular_expression_literal();
        }
        if self.index >= self.tokens.len() {
            self.error(format!("Unexpected end of expression: {}", self.input));
            let sp = self.span(start, None);
            let ssp = self.source_span(start, None);
            return AST::EmptyExpr(EmptyExpr::new(sp, ssp));
        }

        let tok_str = self.next().to_string();
        self.error(format!("Unexpected token {tok_str}"));
        let sp = self.span(start, None);
        let ssp = self.source_span(start, None);
        AST::EmptyExpr(EmptyExpr::new(sp, ssp))
    }

    fn parse_literal_array(&mut self, array_start: usize) -> LiteralArray {
        self.rbrackets_expected += 1;
        let mut elements = Vec::new();

        loop {
            if self.next().is_operator("...") {
                elements.push(AST::SpreadElement(self.parse_spread_element()));
            } else if !self.next().is_character(chars::RBRACKET) {
                elements.push(self.parse_pipe());
            } else {
                break;
            }
            if !self.consume_optional_character(chars::COMMA) {
                break;
            }
        }

        self.rbrackets_expected -= 1;
        self.expect_character(chars::RBRACKET);
        let sp = self.span(array_start, None);
        let ssp = self.source_span(array_start, None);
        LiteralArray::new(sp, ssp, elements)
    }

    fn parse_literal_map(&mut self) -> LiteralMap {
        let mut keys = Vec::new();
        let mut values = Vec::new();
        let start = self.input_index();
        self.expect_character(chars::LBRACE);
        if !self.consume_optional_character(chars::RBRACE) {
            self.rbraces_expected += 1;
            loop {
                let key_start = self.input_index();

                if self.next().is_operator("...") {
                    self.advance();
                    let sp = self.span(key_start, None);
                    let ssp = self.source_span(key_start, None);
                    keys.push(LiteralMapKey::Spread(LiteralMapSpreadKey {
                        span: sp,
                        source_span: ssp,
                    }));
                    values.push(self.parse_pipe());
                } else {
                    let quoted = self.next().is_string();
                    let key = self.expect_identifier_or_keyword_or_string();
                    let key_span = self.span(key_start, None);
                    let key_source_span = self.source_span(key_start, None);
                    let mut is_shorthand_initialized = false;

                    if quoted {
                        self.expect_character(chars::COLON);
                        values.push(self.parse_pipe());
                    } else if self.consume_optional_character(chars::COLON) {
                        values.push(self.parse_pipe());
                    } else {
                        is_shorthand_initialized = true;
                        let implicit =
                            AST::ImplicitReceiver(ImplicitReceiver::new(key_span, key_source_span));
                        values.push(AST::PropertyRead(PropertyRead::new(
                            key_span,
                            key_source_span,
                            key_source_span,
                            implicit,
                            key.clone(),
                        )));
                    }

                    keys.push(LiteralMapKey::Property(LiteralMapPropertyKey {
                        key,
                        quoted,
                        span: key_span,
                        source_span: key_source_span,
                        is_shorthand_initialized,
                    }));
                }

                if !self.consume_optional_character(chars::COMMA)
                    || self.next().is_character(chars::RBRACE)
                {
                    break;
                }
            }
            self.rbraces_expected -= 1;
            self.expect_character(chars::RBRACE);
        }
        let sp = self.span(start, None);
        let ssp = self.source_span(start, None);
        LiteralMap::new(sp, ssp, keys, values)
    }

    fn parse_access_member(&mut self, read_receiver: AST, start: usize, is_safe: bool) -> AST {
        let name_start = self.input_index();
        let receiver_end = read_receiver.span().end;
        let id = self.with_context(ParseContextFlags::WRITABLE, |this| {
            let id = this.expect_identifier_or_keyword().unwrap_or_default();
            if id.is_empty() {
                this.error_at("Expected identifier for property access", receiver_end);
            }
            id
        });
        let name_span = self.source_span(name_start, None);

        if is_safe {
            if Self::is_assignment_operator(self.next()) {
                self.advance();
                self.error("The '?.' operator cannot be used in the assignment");
                let sp = self.span(start, None);
                let ssp = self.source_span(start, None);
                AST::EmptyExpr(EmptyExpr::new(sp, ssp))
            } else {
                let sp = self.span(start, None);
                let ssp = self.source_span(start, None);
                AST::SafePropertyRead(SafePropertyRead::new(sp, ssp, name_span, read_receiver, id))
            }
        } else if Self::is_assignment_operator(self.next()) {
            let operation = self.next().str_value.as_ref().to_owned();
            if !self.parse_flags.contains(ParseFlags::ACTION) {
                self.advance();
                self.error("Bindings cannot contain assignments");
                let sp = self.span(start, None);
                let ssp = self.source_span(start, None);
                return AST::EmptyExpr(EmptyExpr::new(sp, ssp));
            }
            let r_sp = self.span(start, None);
            let r_ssp = self.source_span(start, None);
            let receiver = AST::PropertyRead(PropertyRead::new(
                r_sp,
                r_ssp,
                name_span,
                read_receiver,
                id,
            ));
            self.advance();
            let value = self.parse_conditional();
            let sp = self.span(start, None);
            let ssp = self.source_span(start, None);
            AST::Binary(Binary::new(sp, ssp, operation, receiver, value))
        } else {
            let sp = self.span(start, None);
            let ssp = self.source_span(start, None);
            AST::PropertyRead(PropertyRead::new(sp, ssp, name_span, read_receiver, id))
        }
    }

    fn parse_call(&mut self, receiver: AST, start: usize, is_safe: bool) -> AST {
        let argument_start = self.input_index();
        self.rparens_expected += 1;
        let args = self.parse_call_arguments();
        let argument_span = self
            .span(argument_start, Some(self.input_index()))
            .to_absolute(self.absolute_offset);
        self.expect_character(chars::RPAREN);
        self.rparens_expected -= 1;
        let sp = self.span(start, None);
        let ssp = self.source_span(start, None);
        if is_safe {
            AST::SafeCall(SafeCall::new(sp, ssp, receiver, args, argument_span))
        } else {
            AST::Call(Call::new(sp, ssp, receiver, args, argument_span))
        }
    }

    fn parse_call_arguments(&mut self) -> Vec<AST> {
        if self.next().is_character(chars::RPAREN) {
            return Vec::new();
        }
        let mut positionals = Vec::new();
        loop {
            if self.next().is_operator("...") {
                positionals.push(AST::SpreadElement(self.parse_spread_element()));
            } else {
                positionals.push(self.parse_pipe());
            }
            if !self.consume_optional_character(chars::COMMA) {
                break;
            }
        }
        positionals
    }

    fn parse_spread_element(&mut self) -> SpreadElement {
        if !self.next().is_operator("...") {
            self.error("Spread element must start with '...' operator");
        }
        let spread_start = self.input_index();
        self.advance();
        let expression = self.parse_pipe();
        let sp = self.span(spread_start, None);
        let ssp = self.source_span(spread_start, None);
        SpreadElement::new(sp, ssp, expression)
    }

    fn expect_template_binding_key(&mut self) -> TemplateBindingIdentifier {
        let mut result = String::new();
        let start = self.current_absolute_offset();
        loop {
            result.push_str(&self.expect_identifier_or_keyword_or_string());
            let operator_found = self.consume_optional_operator("-");
            if operator_found {
                result.push('-');
            } else {
                break;
            }
        }
        let span = AbsoluteSourceSpan::new(start, start + result.len());
        TemplateBindingIdentifier::new(result, span)
    }

    fn parse_template_bindings(
        &mut self,
        template_key: &TemplateBindingIdentifier,
    ) -> Vec<TemplateBinding> {
        let mut bindings = Vec::new();
        bindings.extend(self.parse_directive_keyword_bindings(template_key.clone()));

        while self.index < self.tokens.len() {
            if let Some(let_binding) = self.parse_let_binding() {
                bindings.push(let_binding);
            } else {
                let mut key = self.expect_template_binding_key();
                if let Some(binding) = self.parse_as_binding(key.clone()) {
                    bindings.push(binding);
                } else {
                    let mut chars_iter = key.source.chars();
                    let capitalized = match chars_iter.next() {
                        Some(first) => format!("{}{}", first.to_uppercase(), chars_iter.as_str()),
                        None => String::new(),
                    };
                    key.source = format!("{}{}", template_key.source, capitalized);
                    bindings.extend(self.parse_directive_keyword_bindings(key));
                }
            }
            self.consume_statement_terminator();
        }

        bindings
    }

    fn parse_keyed_read_or_write(&mut self, receiver: AST, start: usize, is_safe: bool) -> AST {
        self.with_context(ParseContextFlags::WRITABLE, |this| {
            this.rbrackets_expected += 1;
            let key = this.parse_pipe();
            if matches!(key, AST::EmptyExpr(_)) {
                this.error("Key access cannot be empty");
            }
            this.rbrackets_expected -= 1;
            this.expect_character(chars::RBRACKET);

            if Self::is_assignment_operator(this.next()) {
                let operation = this.next().str_value.as_ref().to_owned();
                if is_safe {
                    this.advance();
                    this.error("The '?.' operator cannot be used in the assignment");
                    let sp = this.span(start, None);
                    let ssp = this.source_span(start, None);
                    AST::EmptyExpr(EmptyExpr::new(sp, ssp))
                } else {
                    let kr_sp = this.span(start, None);
                    let kr_ssp = this.source_span(start, None);
                    let binary_receiver =
                        AST::KeyedRead(KeyedRead::new(kr_sp, kr_ssp, receiver, key));
                    this.advance();
                    let value = this.parse_conditional();
                    let sp = this.span(start, None);
                    let ssp = this.source_span(start, None);
                    AST::Binary(Binary::new(sp, ssp, operation, binary_receiver, value))
                }
            } else {
                let sp = this.span(start, None);
                let ssp = this.source_span(start, None);
                if is_safe {
                    AST::SafeKeyedRead(SafeKeyedRead::new(sp, ssp, receiver, key))
                } else {
                    AST::KeyedRead(KeyedRead::new(sp, ssp, receiver, key))
                }
            }
        })
    }

    fn parse_directive_keyword_bindings(
        &mut self,
        key: TemplateBindingIdentifier,
    ) -> Vec<TemplateBinding> {
        let mut bindings = Vec::new();
        self.consume_optional_character(chars::COLON);
        let value = self.get_directive_bound_target();
        let mut span_end = self.current_absolute_offset();
        let as_binding = self.parse_as_binding(key.clone());
        if as_binding.is_none() {
            self.consume_statement_terminator();
            span_end = self.current_absolute_offset();
        }
        let source_span = AbsoluteSourceSpan::new(key.span.start, span_end);
        bindings.push(TemplateBinding::Expression(ExpressionBinding::new(
            source_span,
            key,
            value,
        )));
        if let Some(as_b) = as_binding {
            bindings.push(as_b);
        }
        bindings
    }

    fn get_directive_bound_target(&mut self) -> Option<ASTWithSource> {
        if self.at_eof() || self.peek_keyword_as() || self.peek_keyword_let() {
            return None;
        }
        let ast = self.parse_pipe();
        let ParseSpan { start, end } = ast.span();
        let value = safe_slice(self.input, start, end).to_string();
        Some(ASTWithSource::from_span(
            ast,
            Some(value),
            self.parse_source_span,
            self.absolute_offset + start,
            self.errors.clone(),
        ))
    }

    fn parse_as_binding(&mut self, value: TemplateBindingIdentifier) -> Option<TemplateBinding> {
        if !self.peek_keyword_as() {
            return None;
        }
        self.advance();
        let key = self.expect_template_binding_key();
        self.consume_statement_terminator();
        let source_span = AbsoluteSourceSpan::new(value.span.start, self.current_absolute_offset());
        Some(TemplateBinding::Variable(VariableBinding::new(
            source_span,
            key,
            Some(value),
        )))
    }

    fn parse_let_binding(&mut self) -> Option<TemplateBinding> {
        if !self.peek_keyword_let() {
            return None;
        }
        let span_start = self.current_absolute_offset();
        self.advance();
        let key = self.expect_template_binding_key();
        let value = if self.consume_optional_operator("=") {
            Some(self.expect_template_binding_key())
        } else {
            None
        };
        self.consume_statement_terminator();
        let source_span = AbsoluteSourceSpan::new(span_start, self.current_absolute_offset());
        Some(TemplateBinding::Variable(VariableBinding::new(
            source_span,
            key,
            value,
        )))
    }

    fn parse_no_interpolation_tagged_template_literal(&mut self, tag: AST, start: usize) -> AST {
        let template = self.parse_no_interpolation_template_literal();
        let sp = self.span(start, None);
        let ssp = self.source_span(start, None);
        AST::TaggedTemplateLiteral(TaggedTemplateLiteral::new(sp, ssp, tag, template))
    }

    fn parse_no_interpolation_template_literal(&mut self) -> TemplateLiteral {
        let text = self.next().str_value.as_ref().to_owned();
        let start = self.input_index();
        self.advance();
        let sp = self.span(start, None);
        let ssp = self.source_span(start, None);
        TemplateLiteral::new(
            sp,
            ssp,
            vec![TemplateLiteralElement::new(sp, ssp, text)],
            Vec::new(),
        )
    }

    fn parse_tagged_template_literal(&mut self, tag: AST, start: usize) -> AST {
        let template = self.parse_template_literal();
        let sp = self.span(start, None);
        let ssp = self.source_span(start, None);
        AST::TaggedTemplateLiteral(TaggedTemplateLiteral::new(sp, ssp, tag, template))
    }

    fn parse_template_literal(&mut self) -> TemplateLiteral {
        let mut elements = Vec::new();
        let mut expressions = Vec::new();
        let start = self.input_index();

        while !self.at_eof() {
            let token = self.next();
            if token.is_template_literal_part() || token.is_template_literal_end() {
                let is_end = token.is_template_literal_end();
                let text = token.str_value.as_ref().to_owned();
                let part_start = self.input_index();
                self.advance();
                let sp = self.span(part_start, None);
                let ssp = self.source_span(part_start, None);
                elements.push(TemplateLiteralElement::new(sp, ssp, text));
                if is_end {
                    break;
                }
            } else if token.is_template_literal_interpolation_start() {
                self.advance();
                self.rbraces_expected += 1;
                let expression = self.parse_pipe();
                if matches!(expression, AST::EmptyExpr(_)) {
                    self.error("Template literal interpolation cannot be empty");
                }
                expressions.push(expression);
                self.expect_character(chars::RBRACE);
                self.rbraces_expected -= 1;
            } else if token.is_error() {
                let msg = token.to_string();
                let loc = self.get_error_location_text(self.index);
                self.errors
                    .push(get_parse_error(&msg, self.input, &loc, self.parse_source_span));
                self.advance();
            } else {
                self.advance();
            }
        }

        let sp = self.span(start, None);
        let ssp = self.source_span(start, None);
        TemplateLiteral::new(sp, ssp, elements, expressions)
    }

    fn parse_regular_expression_literal(&mut self) -> AST {
        let body_token = self.next();
        self.advance();

        if !body_token.is_reg_exp_body() {
            let idx = self.input_index();
            let sp = self.span(idx, None);
            let ssp = self.source_span(idx, None);
            return AST::EmptyExpr(EmptyExpr::new(sp, ssp));
        }

        let mut flags_token: Option<&Token> = None;
        if self.next().is_reg_exp_flags() {
            let ft = self.next();
            flags_token = Some(ft);
            self.advance();
            let mut seen_flags = FxHashSet::default();

            for (i, ch) in ft.str_value.char_indices() {
                if !SUPPORTED_REGEX_FLAGS.contains(&ch) {
                    let supported = SUPPORTED_REGEX_FLAGS
                        .iter()
                        .map(|f| format!("\"{f}\""))
                        .collect::<Vec<_>>()
                        .join(", ");
                    self.error_at(
                        format!(
                            "Unsupported regular expression flag \"{ch}\". The supported flags are: {supported}"
                        ),
                        ft.index + i,
                    );
                } else if !seen_flags.insert(ch) {
                    self.error_at(
                        format!("Duplicate regular expression flag \"{ch}\""),
                        ft.index + i,
                    );
                }
            }
        }

        let start = body_token.index + self.offset;
        let end = flags_token.map_or(body_token.end, |ft| ft.end) + self.offset;
        let sp = self.span(start, Some(end));
        let ssp = self.source_span(start, Some(end));
        AST::RegularExpressionLiteral(RegularExpressionLiteral::new(
            sp,
            ssp,
            body_token.str_value.as_ref().to_owned(),
            flags_token.map(|ft| ft.str_value.as_ref().to_owned()),
        ))
    }

    fn parse_arrow_function(&mut self, start: usize) -> AST {
        let params = if self.next().is_identifier() {
            let token = self.next();
            self.advance();
            vec![self.get_arrow_function_identifier_arg(token)]
        } else if self.next().is_character(chars::LPAREN) {
            self.rparens_expected += 1;
            self.advance();
            let p = self.parse_arrow_function_parameters();
            self.rparens_expected -= 1;
            p
        } else {
            let tok_str = self.next().to_string();
            self.error(format!("Unexpected token {tok_str}"));
            Vec::new()
        };

        self.expect_operator("=>");
        let body = if self.next().is_character(chars::LBRACE) {
            self.error(
                "Multi-line arrow functions are not supported. If you meant to return an object literal, wrap it with parentheses.",
            );
            let sp = self.span(start, None);
            let ssp = self.source_span(start, None);
            AST::EmptyExpr(EmptyExpr::new(sp, ssp))
        } else {
            let prev_flags = self.parse_flags;
            self.parse_flags = ParseFlags::ACTION;
            let expr = self.parse_expression();
            self.parse_flags = prev_flags;
            expr
        };

        let sp = self.span(start, None);
        let ssp = self.source_span(start, None);
        AST::ArrowFunction(ArrowFunction::new(sp, ssp, params, body))
    }

    fn parse_arrow_function_parameters(&mut self) -> Vec<ArrowFunctionParameter> {
        let mut params = Vec::new();
        if !self.consume_optional_character(chars::RPAREN) {
            while !self.at_eof() {
                if self.next().is_identifier() {
                    let token = self.next();
                    self.advance();
                    params.push(self.get_arrow_function_identifier_arg(token));

                    if self.consume_optional_character(chars::RPAREN) {
                        break;
                    }
                    self.expect_character(chars::COMMA);
                } else {
                    let tok_str = self.next().to_string();
                    self.error(format!("Unexpected token {tok_str}"));
                    break;
                }
            }
        }
        params
    }

    fn get_arrow_function_identifier_arg(&mut self, token: &Token) -> ArrowFunctionParameter {
        let start = token.index + self.offset;
        let sp = self.span(start, None);
        let ssp = self.source_span(start, None);
        ArrowFunctionIdentifierParameter::new(token.str_value.as_ref().to_owned(), sp, ssp)
    }

    fn is_arrow_function(&self) -> bool {
        let start = self.index;
        if start + 2 > self.tokens.len() {
            return false;
        }
        if self.tokens[start].is_identifier() && self.tokens[start + 1].is_operator("=>") {
            return true;
        }
        if self.tokens[start].is_character(chars::LPAREN) {
            let mut i = start + 1;
            while i < self.tokens.len() {
                if !self.tokens[i].is_identifier() && !self.tokens[i].is_character(chars::COMMA) {
                    break;
                }
                i += 1;
            }
            return i + 1 < self.tokens.len()
                && self.tokens[i].is_character(chars::RPAREN)
                && self.tokens[i + 1].is_operator("=>");
        }
        false
    }

    fn consume_statement_terminator(&mut self) {
        if !self.consume_optional_character(chars::SEMICOLON) {
            self.consume_optional_character(chars::COMMA);
        }
    }

    fn error(&mut self, message: impl AsRef<str>) {
        let idx = self.index;
        self.error_at(message, idx);
    }

    fn error_at(&mut self, message: impl AsRef<str>, index: usize) {
        let loc_text = self.get_error_location_text(index);
        self.errors.push(get_parse_error(
            message.as_ref(),
            self.input,
            &loc_text,
            self.parse_source_span,
        ));
        self.skip();
    }

    fn get_error_location_text(&self, index: usize) -> String {
        if index < self.tokens.len() {
            format!("at column {} in", self.tokens[index].index + 1)
        } else {
            "at the end of the expression".to_string()
        }
    }

    fn report_error_for_private_identifier(&mut self, token: &Token, extra_message: Option<&str>) {
        let mut error_message =
            format!("Private identifiers are not supported. Unexpected private identifier: {token}");
        if let Some(extra) = extra_message {
            error_message.push_str(", ");
            error_message.push_str(extra);
        }
        self.error(error_message);
    }

    fn skip(&mut self) {
        let mut n = self.next();
        while self.index < self.tokens.len()
            && !n.is_character(chars::SEMICOLON)
            && !n.is_operator("|")
            && (self.rparens_expected <= 0 || !n.is_character(chars::RPAREN))
            && (self.rbraces_expected <= 0 || !n.is_character(chars::RBRACE))
            && (self.rbrackets_expected <= 0 || !n.is_character(chars::RBRACKET))
            && (!self.context.contains(ParseContextFlags::WRITABLE)
                || !Self::is_assignment_operator(n))
        {
            if n.is_error() {
                let msg = n.to_string();
                let loc = self.get_error_location_text(n.index);
                self.errors
                    .push(get_parse_error(&msg, self.input, &loc, self.parse_source_span));
            }
            self.advance();
            n = self.next();
        }
    }
}

fn get_parse_error(
    message: &str,
    input: &str,
    location_text: &str,
    parse_source_span: &ParseSourceSpan,
) -> ParseError {
    let loc_part = if location_text.is_empty() {
        String::new()
    } else {
        format!(" {location_text} ")
    };
    let location = AstLocation::from_span(parse_source_span);
    let error = format!("Parser Error: {message}{loc_part}[{input}] in {location}");
    ParseError::new(parse_source_span.clone(), error)
}

#[derive(Default)]
struct SimpleExpressionChecker {
    errors: Vec<String>,
}

impl RecursiveAstVisitor for SimpleExpressionChecker {
    fn visit_pipe(&mut self, _ast: &BindingPipe) {
        self.errors.push("pipes".to_string());
    }
}

fn get_index_map_for_original_template(
    interpolated_tokens: &[InterpolatedToken],
) -> FxHashMap<usize, usize> {
    let mut offset_map = FxHashMap::default();
    let mut consumed_in_original_template = 0usize;
    let mut consumed_in_input = 0usize;

    for current_token in interpolated_tokens {
        if current_token.is_encoded_entity && current_token.parts.len() >= 2 {
            consumed_in_input += current_token.parts[0].len();
            consumed_in_original_template += current_token.parts[1].len();
        } else {
            let length_of_parts: usize = current_token.parts.iter().map(String::len).sum();
            consumed_in_input += length_of_parts;
            consumed_in_original_template += length_of_parts;
        }
        offset_map.insert(consumed_in_input, consumed_in_original_template);
    }

    offset_map
}
