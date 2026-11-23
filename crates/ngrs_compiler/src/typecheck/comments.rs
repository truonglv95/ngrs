//! Port of `@angular/compiler/src/typecheck/comments.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/typecheck/comments.ts`

use std::fmt;

use crate::expression_parser::ast::AbsoluteSourceSpan;
use crate::util::ParseSourceSpan;

/// Used to identify what type a synthetic TCB trivia comment is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommentTriviaType {
    Diagnostic,
    ExpressionTypeIdentifier,
}

impl CommentTriviaType {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Diagnostic => "D",
            Self::ExpressionTypeIdentifier => "T",
        }
    }
}

impl fmt::Display for CommentTriviaType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Identifies what a TCB expression represents (for example, a directive declaration).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExpressionIdentifier {
    Directive,
    HostDirective,
    ComponentCompletion,
    EventParameter,
    VariableAsExpression,
}

impl ExpressionIdentifier {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Directive => "DIR",
            Self::HostDirective => "HOSTDIR",
            Self::ComponentCompletion => "COMPCOMP",
            Self::EventParameter => "EP",
            Self::VariableAsExpression => "VAE",
        }
    }
}

impl fmt::Display for ExpressionIdentifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Comment body marker instructing diagnostics to ignore errors on a TCB node (`"D:ignore"`).
pub const IGNORE_FOR_DIAGNOSTICS_MARKER: &str = "D:ignore";

/// Formats a `(start, end)` byte offset pair as the inner body of a span comment (`"10,20"`).
pub fn format_span_comment_body(start: usize, end: usize) -> String {
    format!("{start},{end}")
}

/// Formats an [`AbsoluteSourceSpan`] as a full TCB block comment (`"/*10,20*/"`).
pub fn format_absolute_span_comment(span: AbsoluteSourceSpan) -> String {
    format!("/*{},{}*/", span.start, span.end)
}

/// Formats a [`ParseSourceSpan`] as a full TCB block comment (`"/*10,20*/"`).
pub fn format_parse_span_comment(span: &ParseSourceSpan) -> String {
    format!("/*{},{}*/", span.start.offset, span.end.offset)
}

/// Strips optional `/*` and `*/` delimiters from a comment token.
fn strip_block_comment_delimiters(comment: &str) -> &str {
    let trimmed = comment.trim();
    if let Some(inner) = trimmed
        .strip_prefix("/*")
        .and_then(|rest| rest.strip_suffix("*/"))
    {
        inner
    } else {
        trimmed
    }
}

/// Parses a span comment (either `"10,20"` or `"/*10,20*/"`) into an [`AbsoluteSourceSpan`].
pub fn parse_span_comment(comment: &str) -> Option<AbsoluteSourceSpan> {
    let body = strip_block_comment_delimiters(comment);
    let (start_str, end_str) = body.split_once(',')?;
    if start_str.is_empty()
        || end_str.is_empty()
        || !start_str.bytes().all(|b| b.is_ascii_digit())
        || !end_str.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let start = start_str.parse::<usize>().ok()?;
    let end = end_str.parse::<usize>().ok()?;
    Some(AbsoluteSourceSpan::new(start, end))
}

/// Returns `true` if `comment` (either `"D:ignore"` or `"/*D:ignore*/"`) marks diagnostics ignored.
pub fn is_ignore_for_diagnostics_comment(comment: &str) -> bool {
    strip_block_comment_delimiters(comment) == IGNORE_FOR_DIAGNOSTICS_MARKER
}

/// Formats an [`ExpressionIdentifier`] comment body (e.g. `"T:DIR:0"` or `"T:VAE"`).
pub fn format_expression_identifier_body(
    identifier: ExpressionIdentifier,
    id: Option<usize>,
) -> String {
    match id {
        Some(idx) => format!(
            "{}:{}:{idx}",
            CommentTriviaType::ExpressionTypeIdentifier.as_str(),
            identifier.as_str()
        ),
        None => format!(
            "{}:{}",
            CommentTriviaType::ExpressionTypeIdentifier.as_str(),
            identifier.as_str()
        ),
    }
}

/// Checks whether `comment` carries the given [`ExpressionIdentifier`].
pub fn has_expression_identifier_comment(
    comment: &str,
    identifier: ExpressionIdentifier,
) -> bool {
    let body = strip_block_comment_delimiters(comment);
    let prefix = format!(
        "{}:{}",
        CommentTriviaType::ExpressionTypeIdentifier.as_str(),
        identifier.as_str()
    );
    body == prefix
        || body
            .strip_prefix(&prefix)
            .is_some_and(|rest| rest.starts_with(':'))
}

/// Extracts the directive index from a `T:DIR:<id>` or `T:HOSTDIR:<id>` comment, if present.
pub fn parse_directive_id_from_comment(comment: &str) -> Option<usize> {
    let body = strip_block_comment_delimiters(comment);
    let rest = body
        .strip_prefix("T:DIR:")
        .or_else(|| body.strip_prefix("T:HOSTDIR:"))?;
    rest.parse::<usize>().ok()
}
