//! Verifies that all Angular declarations made visible to library consumers via exported types
//! are themselves exported from the library's top-level entry point.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/entry_point/src/private_export_checker.ts`.

use indexmap::IndexSet;
use thiserror::Error;
use tsrs_ast::{
    Kind, Node, SourceFile, Symbol, SymbolFlags, get_source_file_of_node, is_class_declaration,
    is_enum_declaration, is_function_declaration, is_identifier, is_variable_declaration,
};
use tsrs_checker::Checker;
use tsrs_compiler::{Context, Program};
use tsrs_core::P;

use crate::diagnostics::{
    ErrorCode, NgDiagnostic, NgDiagnosticCategory, NgDiagnosticMessageText, ng_error_code,
};
use crate::reflection::{DeclarationNode, ReflectionHost};
use crate::util::typescript::node_start_and_width;

use super::reference_graph::ReferenceGraph;

/// Error returned when an entry-point `SourceFile` has no module symbol in the type checker.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum PrivateExportCheckError {
    /// Failed to resolve a module symbol for the entry-point `SourceFile`
    /// (for example, when the file is not an ECMAScript module with imports/exports).
    #[error("Internal error: failed to get symbol for entrypoint `{file_name}`")]
    MissingEntryPointSymbol { file_name: String },
}

/// Checks an entry-point `SourceFile` against a [`ReferenceGraph`] to report
/// [`ErrorCode::SymbolNotExported`] (`NG3001`) diagnostics for private declarations that are
/// transitively visible through public exports.
///
/// Mirrors `@angular/compiler-cli/src/ngtsc/entry_point/src/private_export_checker.ts`.
pub struct PrivateExportChecker<'a> {
    ref_graph: &'a ReferenceGraph<DeclarationNode>,
}

impl<'a> PrivateExportChecker<'a> {
    /// Creates a [`PrivateExportChecker`] backed by `ref_graph`.
    pub fn new(ref_graph: &'a ReferenceGraph<DeclarationNode>) -> Self {
        Self { ref_graph }
    }

    /// Checks `entry_point` using `program`'s type checker (releasing the `CheckerHandle`
    /// immediately after collecting module exports).
    pub fn check(&self, entry_point: P<SourceFile>, program: &'static Program) -> Vec<NgDiagnostic> {
        check_for_private_exports(entry_point, program, self.ref_graph)
    }

    /// Fallible variant of [`Self::check`] returning [`PrivateExportCheckError`] if `entry_point`
    /// has no module symbol.
    pub fn try_check(
        &self,
        entry_point: P<SourceFile>,
        program: &'static Program,
    ) -> Result<Vec<NgDiagnostic>, PrivateExportCheckError> {
        try_check_for_private_exports(entry_point, program, self.ref_graph)
    }

    /// Checks `entry_point` using an already-acquired mutable [`Checker`].
    pub fn check_with_checker(
        &self,
        entry_point: P<SourceFile>,
        checker: &mut Checker,
    ) -> Vec<NgDiagnostic> {
        check_for_private_exports_with_checker(entry_point, checker, self.ref_graph)
    }

    /// Checks `entry_point` using a [`ReflectionHost`] implementation.
    pub fn check_with_reflection_host(
        &self,
        entry_point: P<SourceFile>,
        reflection_host: &dyn ReflectionHost,
    ) -> Vec<NgDiagnostic> {
        check_for_private_exports_with_host(entry_point, reflection_host, self.ref_graph)
    }
}

/// Produces [`NgDiagnostic`]s (`NG3001`) for declarations that are visible from exported types
/// (e.g. directives exposed by exported `NgModule`s or `hostDirectives`) that are not themselves
/// exported from `entry_point`.
///
/// Acquires a `CheckerHandle` from `program` only while reading module exports and drops it
/// before running graph traversal.
pub fn check_for_private_exports(
    entry_point: P<SourceFile>,
    program: &'static Program,
    ref_graph: &ReferenceGraph<DeclarationNode>,
) -> Vec<NgDiagnostic> {
    try_check_for_private_exports(entry_point, program, ref_graph).unwrap_or_default()
}

/// Fallible variant of [`check_for_private_exports`] that returns
/// [`PrivateExportCheckError::MissingEntryPointSymbol`] if `entry_point` has no module symbol,
/// matching Angular's `throw new Error('Internal error: failed to get symbol for entrypoint')`.
pub fn try_check_for_private_exports(
    entry_point: P<SourceFile>,
    program: &'static Program,
    ref_graph: &ReferenceGraph<DeclarationNode>,
) -> Result<Vec<NgDiagnostic>, PrivateExportCheckError> {
    let top_level_exports = {
        let mut checker = program.get_type_checker(&Context::default());
        collect_top_level_exports_with_checker(entry_point, &mut checker)?
    };
    Ok(compute_private_export_diagnostics(
        &top_level_exports,
        ref_graph,
    ))
}

/// Produces [`NgDiagnostic`]s (`NG3001`) using an already-acquired `tsrs_checker::Checker`.
pub fn check_for_private_exports_with_checker(
    entry_point: P<SourceFile>,
    checker: &mut Checker,
    ref_graph: &ReferenceGraph<DeclarationNode>,
) -> Vec<NgDiagnostic> {
    try_check_for_private_exports_with_checker(entry_point, checker, ref_graph).unwrap_or_default()
}

/// Fallible variant of [`check_for_private_exports_with_checker`].
pub fn try_check_for_private_exports_with_checker(
    entry_point: P<SourceFile>,
    checker: &mut Checker,
    ref_graph: &ReferenceGraph<DeclarationNode>,
) -> Result<Vec<NgDiagnostic>, PrivateExportCheckError> {
    let top_level_exports = collect_top_level_exports_with_checker(entry_point, checker)?;
    Ok(compute_private_export_diagnostics(
        &top_level_exports,
        ref_graph,
    ))
}

/// Produces [`NgDiagnostic`]s (`NG3001`) using [`ReflectionHost::get_exports_of_module`].
pub fn check_for_private_exports_with_host(
    entry_point: P<SourceFile>,
    reflection_host: &dyn ReflectionHost,
    ref_graph: &ReferenceGraph<DeclarationNode>,
) -> Vec<NgDiagnostic> {
    let Some(exports_map) = reflection_host.get_exports_of_module(entry_point.as_node()) else {
        return Vec::new();
    };
    let top_level_exports: IndexSet<DeclarationNode> =
        exports_map.into_values().map(|decl| decl.node).collect();
    compute_private_export_diagnostics(&top_level_exports, ref_graph)
}

fn collect_top_level_exports_with_checker(
    entry_point: P<SourceFile>,
    checker: &mut Checker,
) -> Result<IndexSet<DeclarationNode>, PrivateExportCheckError> {
    if !entry_point.is_bound() {
        tsrs_binder::bind_source_file(entry_point);
    }

    let Some(module_symbol) = checker
        .get_symbol_at_location_exported(entry_point.as_node())
        .filter(|&sym| !checker.is_unknown_symbol(sym))
    else {
        return Err(PrivateExportCheckError::MissingEntryPointSymbol {
            file_name: entry_point.file_name().to_owned(),
        });
    };

    let exported_symbols = checker.get_exports_of_module_exported(module_symbol);
    let mut top_level_exports = IndexSet::with_capacity(exported_symbols.len());

    for symbol in exported_symbols {
        let resolved = unwrap_alias_symbol(symbol, checker);
        if let Some(decl) = resolved.value_declaration() {
            top_level_exports.insert(decl);
        }
    }

    Ok(top_level_exports)
}

fn unwrap_alias_symbol(mut symbol: P<Symbol>, checker: &mut Checker) -> P<Symbol> {
    while symbol.flags().intersects(SymbolFlags::Alias) {
        let next = checker.get_aliased_symbol(symbol);
        if next == symbol || checker.is_unknown_symbol(next) {
            break;
        }
        symbol = next;
    }
    symbol
}

fn compute_private_export_diagnostics(
    top_level_exports: &IndexSet<DeclarationNode>,
    ref_graph: &ReferenceGraph<DeclarationNode>,
) -> Vec<NgDiagnostic> {
    let mut diagnostics = Vec::new();
    let mut checked_set = IndexSet::new();

    for &main_export in top_level_exports {
        for transitive_reference in ref_graph.transitive_references_of(&main_export) {
            if !checked_set.insert(transitive_reference) {
                continue;
            }

            if !top_level_exports.contains(&transitive_reference) {
                let descriptor = get_descriptor_of_declaration(transitive_reference);
                let name = get_name_of_declaration(transitive_reference);

                let visible_via = match ref_graph.path_from(&main_export, &transitive_reference) {
                    Some(path) => path
                        .into_iter()
                        .map(get_name_of_declaration)
                        .collect::<Vec<_>>()
                        .join(" -> "),
                    None => "NgModule exports".to_owned(),
                };

                let file = get_source_file_of_node(transitive_reference);
                let (start, length) = get_pos_of_declaration(transitive_reference, file);
                let message = format!(
                    "Unsupported private {descriptor} {name}. This {descriptor} is visible to consumers via {visible_via}, but is not exported from the top-level library entrypoint."
                );

                diagnostics.push(NgDiagnostic {
                    category: NgDiagnosticCategory::Error,
                    code: ng_error_code(ErrorCode::SymbolNotExported),
                    file,
                    file_name: file.map(|sf| sf.file_name().to_owned()),
                    start,
                    length,
                    message_text: NgDiagnosticMessageText::Flat(message),
                    related_information: Vec::new(),
                    source: "",
                    reports_unnecessary: false,
                    reports_deprecated: false,
                });
            }
        }
    }

    diagnostics
}

fn get_pos_of_declaration(
    decl: DeclarationNode,
    sf: Option<P<SourceFile>>,
) -> (Option<u32>, Option<u32>) {
    let target_node = get_identifier_of_declaration(decl).unwrap_or(decl);
    match node_start_and_width(target_node, sf) {
        Some((start, width)) => (Some(start), Some(width)),
        None => (None, None),
    }
}

fn get_identifier_of_declaration(decl: DeclarationNode) -> Option<P<Node>> {
    if (is_class_declaration(decl)
        || is_variable_declaration(decl)
        || is_function_declaration(decl)
        || is_enum_declaration(decl))
        && let Some(name) = decl.name()
        && is_identifier(name)
    {
        Some(name)
    } else {
        None
    }
}

fn get_name_of_declaration(decl: DeclarationNode) -> String {
    get_identifier_of_declaration(decl)
        .map_or_else(|| "(unnamed)".to_owned(), |id| id.text().to_owned())
}

fn get_descriptor_of_declaration(decl: DeclarationNode) -> &'static str {
    match decl.kind() {
        Kind::ClassDeclaration => "class",
        Kind::FunctionDeclaration => "function",
        Kind::VariableDeclaration => "variable",
        Kind::EnumDeclaration => "enum",
        _ => "declaration",
    }
}
