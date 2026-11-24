//! Extraction of `@Component.schemas` and `@NgModule.schemas` (`CUSTOM_ELEMENTS_SCHEMA`,
//! `NO_ERRORS_SCHEMA`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/annotations/common/src/schema.ts`.

use ngrs_compiler::core::{CUSTOM_ELEMENTS_SCHEMA, NO_ERRORS_SCHEMA, SchemaMetadata};
use tsrs_ast::Node;
use tsrs_core::P;

use crate::diagnostics::FatalDiagnosticError;
use crate::partial_evaluator::{PartialEvaluator, ResolvedValue};
use crate::reflection::ReflectionHost;
use crate::util::typescript::get_source_file;

use super::diagnostics::create_value_has_wrong_type_error;

/// Evaluates `raw_expr` and resolves an array of Angular [`SchemaMetadata`] values
/// (`CUSTOM_ELEMENTS_SCHEMA`, `NO_ERRORS_SCHEMA` from `@angular/core`), raising
/// `ErrorCode::ValueHasWrongType` if `raw_expr` does not evaluate to a valid schema array.
///
/// Mirrors `extractSchemas` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/schema.ts`.
pub fn extract_schemas<H: ReflectionHost + ?Sized>(
    raw_expr: P<Node>,
    evaluator: &PartialEvaluator<'_, H>,
    context: &str,
) -> Result<Vec<SchemaMetadata>, FatalDiagnosticError> {
    let result = evaluator.evaluate(raw_expr);
    let ResolvedValue::Array(items) = &result else {
        return Err(create_value_has_wrong_type_error(
            raw_expr,
            &result,
            format!("{context}.schemas must be an array"),
        ));
    };

    let mut schemas = Vec::with_capacity(items.len());
    for item in items {
        let ResolvedValue::Reference(schema_ref) = item else {
            return Err(create_value_has_wrong_type_error(
                raw_expr,
                &result,
                format!("{context}.schemas must be an array of schemas"),
            ));
        };

        let decl_sf = get_source_file(schema_ref.node);
        let id = decl_sf
            .and_then(|sf| schema_ref.get_identity_in(sf))
            .map(|n| n.text())
            .or_else(|| schema_ref.debug_name());

        if id.is_none() || schema_ref.owned_by_module_guess() != Some("@angular/core") {
            return Err(create_value_has_wrong_type_error(
                raw_expr,
                &result,
                format!("{context}.schemas must be an array of schemas"),
            ));
        }

        match id.expect("checked is_some") {
            "CUSTOM_ELEMENTS_SCHEMA" => schemas.push(CUSTOM_ELEMENTS_SCHEMA),
            "NO_ERRORS_SCHEMA" => schemas.push(NO_ERRORS_SCHEMA),
            other => {
                return Err(create_value_has_wrong_type_error(
                    raw_expr,
                    item,
                    format!("'{other}' is not a valid {context} schema"),
                ));
            }
        }
    }

    Ok(schemas)
}
