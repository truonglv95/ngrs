//! Diagnostic helpers shared between `NgModule` and standalone component scope resolvers.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/scope/src/util.ts`.

use tsrs_ast::Node;
use tsrs_core::P;

use crate::diagnostics::{
    ErrorCode, NgDiagnostic, NgRelatedInformation, make_diagnostic, make_related_information,
};
use crate::imports::Reference;
use crate::reflection::ClassDeclaration;

use super::api::{ComponentScope, ComponentScopeReader};

/// Kind of non-standalone Angular trait imported into `imports` / `deferredImports`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NotStandaloneKind {
    Component,
    Directive,
    Pipe,
}

impl NotStandaloneKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Component => "component",
            Self::Directive => "directive",
            Self::Pipe => "pipe",
        }
    }
}

/// Resolves the AST node within `raw_expr` referencing `ref_`, falling back to `ref_.node.name_node`.
///
/// Mirrors `getDiagnosticNode` in `@angular/compiler-cli/src/ngtsc/scope/src/util.ts`.
pub fn get_diagnostic_node(
    ref_: &Reference<ClassDeclaration>,
    raw_expr: Option<P<Node>>,
) -> P<Node> {
    match raw_expr {
        Some(expr) => ref_.get_origin_for_diagnostics(expr, None),
        None => ref_.node.name_node,
    }
}

/// Produces an [`ErrorCode::ComponentImportNotStandalone`] diagnostic when a non-standalone
/// component, directive, or pipe is directly listed in `imports`.
///
/// Mirrors `makeNotStandaloneDiagnostic` in `util.ts`.
pub fn make_not_standalone_diagnostic(
    scope_reader: &dyn ComponentScopeReader,
    ref_: &Reference<ClassDeclaration>,
    raw_expr: Option<P<Node>>,
    kind: NotStandaloneKind,
) -> NgDiagnostic {
    let scope = scope_reader.get_scope_for_component(&ref_.node);

    let mut message = format!(
        "The {} '{}' appears in 'imports', but is not standalone and cannot be imported directly.",
        kind.as_str(),
        ref_.node.name
    );

    let mut related_information: Option<Vec<NgRelatedInformation>> = None;

    if let Some(ComponentScope::NgModule(ng_scope)) = scope {
        let is_exported = ng_scope
            .exported
            .dependencies
            .iter()
            .any(|dep| dep.ref_().node == ref_.node);
        let related_text = if is_exported {
            format!(
                "It can be imported using its '{}' NgModule instead.",
                ng_scope.ng_module.name
            )
        } else {
            format!(
                "It's declared in the '{}' NgModule, but is not exported. Consider exporting it and importing the NgModule instead.",
                ng_scope.ng_module.name
            )
        };
        related_information = Some(vec![make_related_information(
            ng_scope.ng_module.name_node,
            related_text,
        )]);
    }

    if related_information.is_none() {
        message.push_str(" It must be imported via an NgModule.");
    }

    make_diagnostic(
        ErrorCode::ComponentImportNotStandalone,
        get_diagnostic_node(ref_, raw_expr),
        message,
        related_information,
    )
}

/// Produces an [`ErrorCode::ComponentUnknownImport`] diagnostic for an invalid `@Component.imports`
/// entry.
pub fn make_unknown_component_import_diagnostic(
    ref_: &Reference<ClassDeclaration>,
    raw_expr: Option<P<Node>>,
) -> NgDiagnostic {
    make_diagnostic(
        ErrorCode::ComponentUnknownImport,
        get_diagnostic_node(ref_, raw_expr),
        "Component imports must be standalone components, directives, pipes, or must be NgModules.",
        None,
    )
}

/// Produces an [`ErrorCode::ComponentUnknownDeferredImport`] diagnostic for an invalid
/// `@Component.deferredImports` entry.
pub fn make_unknown_component_deferred_import_diagnostic(
    ref_: &Reference<ClassDeclaration>,
    raw_expr: Option<P<Node>>,
) -> NgDiagnostic {
    make_diagnostic(
        ErrorCode::ComponentUnknownDeferredImport,
        get_diagnostic_node(ref_, raw_expr),
        "Component deferred imports must be standalone components, directives or pipes.",
        None,
    )
}
