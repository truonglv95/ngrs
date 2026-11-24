//! Extra side-effect import tracker for local compilation mode
//! (`LocalCompilationExtraImportsTracker`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/imports/src/local_compilation_extra_imports_tracker.ts`.

use std::cell::RefCell;

use indexmap::IndexSet;
use rustc_hash::{FxHashMap, FxHashSet};
use tsrs_ast::{
    Node, SourceFile, is_identifier, is_import_clause, is_import_specifier, is_namespace_import,
    is_property_access_expression, is_string_literal_like,
};
use tsrs_checker::Checker;
use tsrs_compiler::{Context, Program};
use tsrs_core::P;

use crate::reflection::get_containing_import_declaration;
use crate::util::typescript::get_source_file;

enum CheckerSource<'a> {
    Program(&'static Program),
    Borrowed(RefCell<&'a mut Checker>),
    Syntactic,
}

/// Tracks extra side-effect imports to be emitted into generated files in local compilation mode.
///
/// Mirrors `LocalCompilationExtraImportsTracker` in
/// `@angular/compiler-cli/src/ngtsc/imports/src/local_compilation_extra_imports_tracker.ts`.
pub struct LocalCompilationExtraImportsTracker<'a> {
    checker_source: CheckerSource<'a>,
    local_imports_map: FxHashMap<String, IndexSet<String>>,
    global_imports_set: IndexSet<String>,
    marked_files_set: FxHashSet<String>,
}

impl<'a> LocalCompilationExtraImportsTracker<'a> {
    /// Creates a [`LocalCompilationExtraImportsTracker`] backed by a borrowed [`Checker`].
    pub fn new(checker: &'a mut Checker) -> Self {
        Self {
            checker_source: CheckerSource::Borrowed(RefCell::new(checker)),
            local_imports_map: FxHashMap::default(),
            global_imports_set: IndexSet::new(),
            marked_files_set: FxHashSet::default(),
        }
    }

    /// Creates a [`LocalCompilationExtraImportsTracker`] backed by `program`, acquiring the
    /// [`Checker`] only transiently inside [`Self::add_global_import_from_identifier`] (never
    /// holding a `CheckerHandle` across calls).
    pub fn from_program(program: &'static Program) -> Self {
        Self {
            checker_source: CheckerSource::Program(program),
            local_imports_map: FxHashMap::default(),
            global_imports_set: IndexSet::new(),
            marked_files_set: FxHashSet::default(),
        }
    }

    /// Creates a syntactic-only [`LocalCompilationExtraImportsTracker`] (useful for standalone
    /// parsed [`SourceFile`]s without a full [`Program`]).
    pub fn syntactic() -> Self {
        Self {
            checker_source: CheckerSource::Syntactic,
            local_imports_map: FxHashMap::default(),
            global_imports_set: IndexSet::new(),
            marked_files_set: FxHashSet::default(),
        }
    }

    /// Marks `sf` as eligible for extra import generation.
    pub fn mark_file_for_extra_import_generation(&mut self, sf: P<SourceFile>) {
        self.marked_files_set.insert(sf.file_name().to_owned());
    }

    /// Adds a file-specific extra import (`module_name`) for `sf`.
    pub fn add_import_for_file(&mut self, sf: P<SourceFile>, module_name: impl Into<String>) {
        self.local_imports_map
            .entry(sf.file_name().to_owned())
            .or_default()
            .insert(module_name.into());
    }

    /// If `node` (`Identifier` or `ns.Prop` `PropertyAccessExpression`) resolves to an imported
    /// symbol, adds its module specifier as a global extra import across all marked files.
    pub fn add_global_import_from_identifier(&mut self, node: P<Node>) {
        let identifier = if is_identifier(node) {
            Some(node)
        } else if is_property_access_expression(node)
            && is_identifier(node.as_property_access_expression().expression())
        {
            Some(node.as_property_access_expression().expression())
        } else {
            None
        };

        let Some(identifier) = identifier else {
            return;
        };

        let import_decl = self.resolve_import_declaration_of_identifier(identifier);
        if let Some(decl) = import_decl {
            let spec = decl.as_import_declaration().module_specifier();
            let module_name = extract_module_specifier_text(spec);
            if !module_name.is_empty() {
                self.global_imports_set.insert(module_name);
            }
        }
    }

    /// Returns all extra module specifiers that `sf` should import (empty if `sf` was not marked
    /// via [`Self::mark_file_for_extra_import_generation`]).
    pub fn get_imports_for_file(&self, sf: P<SourceFile>) -> Vec<String> {
        if !self.marked_files_set.contains(sf.file_name()) {
            return Vec::new();
        }

        let mut out: Vec<String> = self.global_imports_set.iter().cloned().collect();
        if let Some(local_set) = self.local_imports_map.get(sf.file_name()) {
            out.extend(local_set.iter().cloned());
        }
        out
    }

    fn resolve_import_declaration_of_identifier(&self, identifier: P<Node>) -> Option<P<Node>> {
        match &self.checker_source {
            CheckerSource::Program(program) => {
                let mut checker = program.get_type_checker(&Context::default());
                let sym = checker.get_symbol_at_location_exported(identifier)?;
                if checker.is_unknown_symbol(sym) {
                    return None;
                }
                let import_clause = *sym.declarations().first()?;
                get_containing_import_declaration(import_clause)
            }
            CheckerSource::Borrowed(cell) => {
                let mut checker = cell.borrow_mut();
                let sym = checker.get_symbol_at_location_exported(identifier)?;
                if checker.is_unknown_symbol(sym) {
                    return None;
                }
                let import_clause = *sym.declarations().first()?;
                get_containing_import_declaration(import_clause)
            }
            CheckerSource::Syntactic => find_import_decl_syntactically(identifier),
        }
    }
}

fn find_import_decl_syntactically(identifier: P<Node>) -> Option<P<Node>> {
    let sf = get_source_file(identifier)?;
    let target = identifier.text();
    for &stmt in sf.statements().nodes() {
        if !tsrs_ast::is_import_declaration(stmt) {
            continue;
        }
        let Some(clause) = stmt.as_import_declaration().import_clause() else {
            continue;
        };
        debug_assert!(is_import_clause(clause));
        let ic = clause.as_import_clause();
        if ic.name().is_some_and(|n| n.text() == target) {
            return Some(stmt);
        }
        if let Some(bindings) = ic.named_bindings() {
            if is_namespace_import(bindings)
                && bindings.as_namespace_import().name().text() == target
            {
                return Some(stmt);
            } else if tsrs_ast::is_named_imports(bindings) {
                for &elem in bindings.as_named_imports().elements().nodes() {
                    if is_import_specifier(elem)
                        && elem.as_import_specifier().name().text() == target
                    {
                        return Some(stmt);
                    }
                }
            }
        }
    }
    None
}

fn extract_module_specifier_text(spec: P<Node>) -> String {
    if is_string_literal_like(spec) {
        return spec.text().trim().to_owned();
    }
    if let Some(sf) = get_source_file(spec)
        && let (Some(pos), Some(end)) = (spec.pos().source_offset(), spec.end().source_offset())
    {
        let start = crate::util::typescript::skip_trivia(sf.text(), pos) as usize;
        let end = (end as usize).min(sf.text().len());
        if end >= start + 2 {
            return sf.text()[start + 1..end - 1].trim().to_owned();
        }
    }
    String::new()
}
