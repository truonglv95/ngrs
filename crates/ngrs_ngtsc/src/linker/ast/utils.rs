//! AST assertion helpers (`assert`).
//!
//! 1:1 port of `@angular/compiler-cli/linker/src/ast/utils.ts`.

use tsrs_ast::Node;
use tsrs_core::P;

use super::super::fatal_linker_error::FatalLinkerError;

/// Asserts that `node` satisfies `predicate`, returning `Err(FatalLinkerError)` with
/// `"Unsupported syntax, expected {expected}."` otherwise.
///
/// Mirrors `assert` in `@angular/compiler-cli/linker/src/ast/utils.ts`.
pub fn assert<F>(node: P<Node>, predicate: F, expected: &str) -> Result<(), FatalLinkerError>
where
    F: FnOnce(P<Node>) -> bool,
{
    if !predicate(node) {
        return Err(FatalLinkerError::with_node(
            node,
            format!("Unsupported syntax, expected {expected}."),
        ));
    }
    Ok(())
}
