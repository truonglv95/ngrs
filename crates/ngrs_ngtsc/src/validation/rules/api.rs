//! Source file validation rule trait (`SourceFileValidationRule`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/validation/src/rules/api.ts`.

use tsrs_ast::{Node, SourceFile};
use tsrs_core::P;

use crate::diagnostics::NgDiagnostic;

/// Rule that checks a TypeScript [`SourceFile`] for a specific Angular semantic issue.
///
/// Mirrors `SourceFileValidatorRule` in
/// `@angular/compiler-cli/src/ngtsc/validation/src/rules/api.ts`.
pub trait SourceFileValidationRule {
    /// Returns `true` if `source_file` should be traversed by this rule (allowing fast bailout
    /// when none of the relevant symbols are imported).
    fn should_check(&self, source_file: P<SourceFile>) -> bool;

    /// Inspects `node` and returns any diagnostics detected for it.
    fn check_node(&self, node: P<Node>) -> Vec<NgDiagnostic>;
}

impl<T: SourceFileValidationRule + ?Sized> SourceFileValidationRule for &T {
    fn should_check(&self, source_file: P<SourceFile>) -> bool {
        (**self).should_check(source_file)
    }

    fn check_node(&self, node: P<Node>) -> Vec<NgDiagnostic> {
        (**self).check_node(node)
    }
}

impl<T: SourceFileValidationRule + ?Sized> SourceFileValidationRule for Box<T> {
    fn should_check(&self, source_file: P<SourceFile>) -> bool {
        (**self).should_check(source_file)
    }

    fn check_node(&self, node: P<Node>) -> Vec<NgDiagnostic> {
        (**self).check_node(node)
    }
}

/// Alias matching TypeScript's `SourceFileValidatorRule` interface name.
pub use SourceFileValidationRule as SourceFileValidatorRule;
