//! Option parsing for signal `input()`, `model()`, and `output()` / `outputFromObservable()`
//! initializer calls.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/annotations/directive/src/input_output_parse_options.ts`.

use tsrs_ast::{Node, is_no_substitution_template_literal, is_object_literal_expression, is_string_literal};
use tsrs_core::P;

use crate::diagnostics::{ErrorCode, FatalDiagnosticError};
use crate::reflection::reflect_object_literal;

/// Parsed compile-time options from an `input()`, `model()`, or `output()` options object literal.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InputOutputOptions {
    /// Optional public binding alias (`{ alias: '...' }`).
    pub alias: Option<String>,
}

/// Returns `true` if `node` is a `StringLiteral` or `NoSubstitutionTemplateLiteral`
/// (matching TypeScript's `ts.isStringLiteralLike`).
#[inline]
pub fn is_string_literal_like(node: P<Node>) -> bool {
    is_string_literal(node) || is_no_substitution_template_literal(node)
}

/// Parses and validates the options argument passed to `input()`, `model()`, `output()`, or
/// `outputFromObservable()`.
///
/// Mirrors `parseAndValidateInputAndOutputOptions` in `input_output_parse_options.ts`.
pub fn parse_and_validate_input_and_output_options(
    options_node: P<Node>,
) -> Result<InputOutputOptions, FatalDiagnosticError> {
    if !is_object_literal_expression(options_node) {
        return Err(FatalDiagnosticError::new(
            ErrorCode::ValueHasWrongType,
            options_node,
            "Argument needs to be an object literal that is statically analyzable.",
        ));
    }

    let options = reflect_object_literal(options_node);
    let mut alias = None;

    if let Some(&alias_expr) = options.get("alias") {
        if !is_string_literal_like(alias_expr) {
            return Err(FatalDiagnosticError::new(
                ErrorCode::ValueHasWrongType,
                alias_expr,
                "Alias needs to be a string that is statically analyzable.",
            ));
        }
        alias = Some(alias_expr.text().to_owned());
    }

    Ok(InputOutputOptions { alias })
}
