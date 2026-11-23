//! Port of `@angular/compiler/src/typecheck/ops/codegen.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/typecheck/ops/codegen.ts`

use std::fmt;

use crate::expression_parser::ast::AbsoluteSourceSpan;
use crate::util::ParseSourceSpan;

use crate::typecheck::comments::{
     ExpressionIdentifier, IGNORE_FOR_DIAGNOSTICS_MARKER, format_expression_identifier_body,
    format_span_comment_body,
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

/// Represents an expression or statement fragment generated within a type check block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TcbExpr {
    source: String,
    span_comment: Option<String>,
    identifier_comment: Option<String>,
    ignore_comment: Option<String>,
}

impl TcbExpr {
    /// Constructs a new [`TcbExpr`] from raw TypeScript source text.
    pub fn new(source: impl Into<String>) -> Self {
        Self {
            source: source.into(),
            span_comment: None,
            identifier_comment: None,
            ignore_comment: None,
        }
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

    /// Converts the expression's current state to a TypeScript source string, including
    /// any attached trivia comments.
    pub fn print(&self) -> String {
        self.print_with_options(false)
    }

    /// Converts the expression's current state to a TypeScript source string, optionally
    /// omitting attached trivia comments.
    pub fn print_with_options(&self, ignore_comments: bool) -> String {
        if ignore_comments {
            return self.source.clone();
        }
        let mut result = self.source.clone();
        Self::append_comment(&mut result, self.identifier_comment.as_deref());
        Self::append_comment(&mut result, self.ignore_comment.as_deref());
        Self::append_comment(&mut result, self.span_comment.as_deref());
        result
    }

    /// Adds a synthetic comment representing the parse span of the provided node (`/*start,end*/`).
    #[allow(clippy::needless_pass_by_value)]
    pub fn add_parse_span_info(&mut self, span: impl SpanInfo) -> &mut Self {
        let (start, end) = span.span_offsets();
        self.span_comment = Some(format_span_comment_body(start, end));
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
        self.ignore_comment = Some(IGNORE_FOR_DIAGNOSTICS_MARKER.to_string());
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
        self.source = format!("({})", self.print());
        self.span_comment = None;
        self.identifier_comment = None;
        self.ignore_comment = None;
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
        self.identifier_comment = Some(format_expression_identifier_body(identifier, id));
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

    fn append_comment(buf: &mut String, content: Option<&str>) {
        if let Some(c) = content
            && !c.is_empty()
        {
            buf.push_str(" /*");
            buf.push_str(c);
            buf.push_str("*/");
        }
    }
}

/// Intentionally not implementing `Display` for direct interpolation; `Debug` is derived above.
impl AsRef<str> for TcbExpr {
    fn as_ref(&self) -> &str {
        &self.source
    }
}

/// Declares a variable with a specific type (`var <id> = null! as <type> /*T:VAE*/`).
pub fn declare_variable(identifier: &TcbExpr, mut r#type: TcbExpr) -> TcbExpr {
    r#type.add_expression_identifier(ExpressionIdentifier::VariableAsExpression, None);
    TcbExpr::new(format!("var {} = null! as {}", identifier.print(), r#type.print()))
}

/// Formats a slice of [`TcbExpr`]s as a block of semicolon-terminated statements.
pub fn get_statements_block(expressions: &[TcbExpr], single_line: bool) -> String {
    let mut result = String::new();
    let sep = if single_line { " " } else { "\n" };
    for expr in expressions {
        let _ = fmt::Write::write_fmt(&mut result, format_args!("{};{sep}", expr.print()));
    }
    result
}
