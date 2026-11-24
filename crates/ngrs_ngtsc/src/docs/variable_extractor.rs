//! Documentation extractor for `VariableStatement` nodes (e.g. inside TypeScript `namespace` blocks).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/docs/src/variable_extractor.ts`.

use tsrs_ast::Node;
use tsrs_checker::Checker;
use tsrs_core::P;

use super::constant_extractor::extract_constant;
use super::entities::{DocEntry, DocsError};

/// Extracts documentation entries for each declaration inside a `VariableStatement`.
pub fn extract_from_variable_statement(
    statement: P<Node>,
    checker: &mut Checker,
) -> Result<Vec<DocEntry>, DocsError> {
    let decl_list = statement.as_variable_statement().declaration_list();
    let declarations = decl_list.as_variable_declaration_list().declarations.nodes();
    declarations
        .iter()
        .map(|&decl| extract_constant(decl, checker))
        .collect()
}
