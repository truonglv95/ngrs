//! Port of `@angular/compiler/src/typecheck/ops/codegen.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/typecheck/ops/codegen.ts`

use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

use crate::expression_parser::ast::AbsoluteSourceSpan;
use crate::util::ParseSourceSpan;

use crate::typecheck::comments::{
    CommentTriviaType, ExpressionIdentifier, IGNORE_FOR_DIAGNOSTICS_MARKER,
};

/// Source span accepted by [`TcbExpr::add_parse_span_info`].
pub trait SpanInfo {
    fn span_offsets(&self) -> (usize, usize);
}

impl SpanInfo for AbsoluteSourceSpan {
    fn span_offsets(&self) -> (usize, usize) {
        (self.start, self.end)
    }
}

impl SpanInfo for &AbsoluteSourceSpan {
    fn span_offsets(&self) -> (usize, usize) {
        (self.start, self.end)
    }
}

impl SpanInfo for ParseSourceSpan {
    fn span_offsets(&self) -> (usize, usize) {
        (self.start.offset, self.end.offset)
    }
}

impl SpanInfo for &ParseSourceSpan {
    fn span_offsets(&self) -> (usize, usize) {
        (self.start.offset, self.end.offset)
    }
}

#[derive(Debug, PartialEq, Eq)]
struct TcbExprState {
    source: String,
    span_comment: Option<(usize, usize)>,
    identifier_comment: Option<(ExpressionIdentifier, Option<usize>)>,
    ignore_comment: bool,
}

/// Represents an expression or statement fragment generated within a type check block.
///
/// Uses shared interior mutability (`Rc<RefCell<...>>`) to match JavaScript object reference
/// semantics of Angular's `TcbExpr` class (for example when `Scope.executeOp` caches and returns
/// the same `TcbExpr` instance to its first caller).
#[derive(Clone)]
pub struct TcbExpr(Rc<RefCell<TcbExprState>>);

impl fmt::Debug for TcbExpr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.borrow().fmt(f)
    }
}

impl PartialEq for TcbExpr {
    fn eq(&self, other: &Self) -> bool {
        *self.0.borrow() == *other.0.borrow()
    }
}

impl Eq for TcbExpr {}

#[inline]
fn push_usize_decimal(buf: &mut String, mut n: usize) {
    if n == 0 {
        buf.push('0');
        return;
    }
    let mut digits = [0u8; 20];
    let mut i = 20;
    while n > 0 {
        i -= 1;
        digits[i] = b'0' + (n % 10) as u8;
        n /= 10;
    }
    // SAFETY: `digits[i..]` contains only ASCII `'0'..='9'`.
    buf.push_str(unsafe { std::str::from_utf8_unchecked(&digits[i..]) });
}

impl TcbExpr {
    /// Constructs a new [`TcbExpr`] from raw TypeScript source text.
    pub fn new(source: impl Into<String>) -> Self {
        Self(Rc::new(RefCell::new(TcbExprState {
            source: source.into(),
            span_comment: None,
            identifier_comment: None,
            ignore_comment: false,
        })))
    }

    /// Wraps a string value in double quotes and escapes special characters matching
    /// JavaScript's `JSON.stringify(value)`.
    pub fn quote_and_escape(value: &str) -> String {
        let mut out = String::with_capacity(value.len() + 2);
        out.push('"');
        for ch in value.chars() {
            match ch {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\x08' => out.push_str("\\b"),
                '\x0c' => out.push_str("\\f"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                c if (c as u32) < 0x20 => {
                    use std::fmt::Write as _;
                    let _ = write!(out, "\\u{:04x}", c as u32);
                }
                c => out.push(c),
            }
        }
        out.push('"');
        out
    }

    /// Appends this expression (and optional trivia comments) directly to `buf` without allocating
    /// intermediate `String`s.
    #[inline]
    pub fn append_to_with_options(&self, buf: &mut String, ignore_comments: bool) {
        let state = self.0.borrow();
        buf.push_str(&state.source);
        if ignore_comments {
            return;
        }
        Self::append_state_comments(buf, &state);
    }

    /// Appends this expression (including attached trivia comments) directly to `buf`.
    #[inline]
    pub fn append_to(&self, buf: &mut String) {
        self.append_to_with_options(buf, false);
    }

    #[inline]
    fn append_state_comments(buf: &mut String, state: &TcbExprState) {
        if let Some((ident, id_opt)) = state.identifier_comment {
            buf.push_str(" /*");
            buf.push_str(CommentTriviaType::ExpressionTypeIdentifier.as_str());
            buf.push(':');
            buf.push_str(ident.as_str());
            if let Some(idx) = id_opt {
                buf.push(':');
                push_usize_decimal(buf, idx);
            }
            buf.push_str("*/");
        }
        if state.ignore_comment {
            buf.push_str(" /*");
            buf.push_str(IGNORE_FOR_DIAGNOSTICS_MARKER);
            buf.push_str("*/");
        }
        if let Some((start, end)) = state.span_comment {
            buf.push_str(" /*");
            push_usize_decimal(buf, start);
            buf.push(',');
            push_usize_decimal(buf, end);
            buf.push_str("*/");
        }
    }

    /// Converts the expression's current state to a TypeScript source string, including
    /// any attached trivia comments.
    pub fn print(&self) -> String {
        self.print_with_options(false)
    }

    /// Converts the expression's current state to a TypeScript source string, optionally
    /// omitting attached trivia comments.
    pub fn print_with_options(&self, ignore_comments: bool) -> String {
        let state = self.0.borrow();
        if ignore_comments
            || (state.identifier_comment.is_none()
                && !state.ignore_comment
                && state.span_comment.is_none())
        {
            return state.source.clone();
        }
        let mut result = String::with_capacity(state.source.len() + 24);
        result.push_str(&state.source);
        Self::append_state_comments(&mut result, &state);
        result
    }

    /// Adds a synthetic comment representing the parse span of the provided node (`/*start,end*/`).
    #[allow(clippy::needless_pass_by_value)]
    pub fn add_parse_span_info(&mut self, span: impl SpanInfo) -> &mut Self {
        let (start, end) = span.span_offsets();
        self.0.borrow_mut().span_comment = Some((start, end));
        self
    }

    /// Builder variant of [`Self::add_parse_span_info`].
    #[must_use]
    pub fn with_parse_span_info(mut self, span: impl SpanInfo) -> Self {
        self.add_parse_span_info(span);
        self
    }

    /// Marks the expression to be ignored for diagnostics (`/*D:ignore*/`).
    pub fn mark_ignore_diagnostics(&mut self) -> &mut Self {
        self.0.borrow_mut().ignore_comment = true;
        self
    }

    /// Builder variant of [`Self::mark_ignore_diagnostics`].
    #[must_use]
    pub fn with_ignore_diagnostics(mut self) -> Self {
        self.mark_ignore_diagnostics();
        self
    }

    /// Wraps the expression (including its current comments) in parentheses and clears outer
    /// comments so subsequent comments attach to the parenthesized node.
    pub fn wrap_for_type_checker(&mut self) -> &mut Self {
        let mut state = self.0.borrow_mut();
        let mut wrapped = String::with_capacity(state.source.len() + 26);
        wrapped.push('(');
        wrapped.push_str(&state.source);
        Self::append_state_comments(&mut wrapped, &state);
        wrapped.push(')');
        state.source = wrapped;
        state.span_comment = None;
        state.identifier_comment = None;
        state.ignore_comment = false;
        drop(state);
        self
    }

    /// Builder variant of [`Self::wrap_for_type_checker`].
    #[must_use]
    pub fn wrapped_for_type_checker(mut self) -> Self {
        self.wrap_for_type_checker();
        self
    }

    /// Tags the expression with an [`ExpressionIdentifier`] (and optional numeric index).
    pub fn add_expression_identifier(
        &mut self,
        identifier: ExpressionIdentifier,
        id: Option<usize>,
    ) -> &mut Self {
        self.0.borrow_mut().identifier_comment = Some((identifier, id));
        self
    }

    /// Builder variant of [`Self::add_expression_identifier`].
    #[must_use]
    pub fn with_expression_identifier(
        mut self,
        identifier: ExpressionIdentifier,
        id: Option<usize>,
    ) -> Self {
        self.add_expression_identifier(identifier, id);
        self
    }
}

/// Declares a variable with a specific type (`var <id> = null! as <type> /*T:VAE*/`).
pub fn declare_variable(identifier: &TcbExpr, mut r#type: TcbExpr) -> TcbExpr {
    r#type.add_expression_identifier(ExpressionIdentifier::VariableAsExpression, None);
    let mut out = String::with_capacity(48);
    out.push_str("var ");
    identifier.append_to(&mut out);
    out.push_str(" = null! as ");
    r#type.append_to(&mut out);
    TcbExpr::new(out)
}

/// Formats a slice of [`TcbExpr`]s as a block of semicolon-terminated statements.
pub fn get_statements_block(expressions: &[TcbExpr], single_line: bool) -> String {
    let mut result = String::with_capacity(expressions.len() * 40);
    let sep = if single_line { "; " } else { ";\n" };
    for expr in expressions {
        expr.append_to(&mut result);
        result.push_str(sep);
    }
    result
}
