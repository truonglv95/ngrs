//! Fast syntactic tracker of named and namespace imports per `SourceFile`
//! (`ImportedSymbolsTracker`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/imports/src/imported_symbols_tracker.ts`.

use std::sync::RwLock;

use rustc_hash::{FxHashMap, FxHashSet};
use tsrs_ast::{
    Node, SourceFile, is_identifier, is_import_declaration, is_named_imports, is_namespace_import,
    is_string_literal_like,
};
use tsrs_core::P;

use crate::util::typescript::get_source_file;

/// Maps exported symbol name -> set of local identifier names within a file.
type LocalNamesMap = FxHashMap<String, FxHashSet<String>>;

/// Maps module specifier -> `LocalNamesMap`.
type NamedImportsMap = FxHashMap<String, LocalNamesMap>;

#[derive(Default)]
struct ScannedFileImports {
    named_imports: NamedImportsMap,
    namespace_imports: LocalNamesMap,
}

/// Tracks which symbols are imported in specific [`SourceFile`]s and under what local names,
/// enabling fast syntactic filtering before consulting the TypeScript type checker.
///
/// Mirrors `ImportedSymbolsTracker` in
/// `@angular/compiler-cli/src/ngtsc/imports/src/imported_symbols_tracker.ts`.
#[derive(Default)]
pub struct ImportedSymbolsTracker {
    files: RwLock<FxHashMap<P<SourceFile>, ScannedFileImports>>,
}

impl ImportedSymbolsTracker {
    /// Creates an empty [`ImportedSymbolsTracker`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Checks if `node` (`Identifier`) is a potential reference to `exported_name` imported from
    /// `module_name` within the same file.
    pub fn is_potential_reference_to_named_import(
        &self,
        node: P<Node>,
        exported_name: &str,
        module_name: &str,
    ) -> bool {
        if !is_identifier(node) {
            return false;
        }
        let Some(source_file) = get_source_file(node) else {
            return false;
        };
        self.ensure_scanned(source_file);
        let files = self.files.read().unwrap();
        files
            .get(&source_file)
            .and_then(|f| f.named_imports.get(module_name))
            .and_then(|m| m.get(exported_name))
            .is_some_and(|locals| locals.contains(node.text()))
    }

    /// Checks if `node` (`Identifier`) is a potential reference to a namespace import from
    /// `module_name` within the same file.
    pub fn is_potential_reference_to_namespace_import(
        &self,
        node: P<Node>,
        module_name: &str,
    ) -> bool {
        if !is_identifier(node) {
            return false;
        }
        let Some(source_file) = get_source_file(node) else {
            return false;
        };
        self.ensure_scanned(source_file);
        let files = self.files.read().unwrap();
        files
            .get(&source_file)
            .and_then(|f| f.namespace_imports.get(module_name))
            .is_some_and(|locals| locals.contains(node.text()))
    }

    /// Checks if `source_file` has a named import of `exported_name` from `module_name`.
    pub fn has_named_import(
        &self,
        source_file: P<SourceFile>,
        exported_name: &str,
        module_name: &str,
    ) -> bool {
        self.ensure_scanned(source_file);
        let files = self.files.read().unwrap();
        files
            .get(&source_file)
            .and_then(|f| f.named_imports.get(module_name))
            .is_some_and(|m| m.contains_key(exported_name))
    }

    /// Checks if `source_file` has any namespace import (`import * as ns`) from `module_name`.
    pub fn has_namespace_import(&self, source_file: P<SourceFile>, module_name: &str) -> bool {
        self.ensure_scanned(source_file);
        let files = self.files.read().unwrap();
        files
            .get(&source_file)
            .is_some_and(|f| f.namespace_imports.contains_key(module_name))
    }

    fn ensure_scanned(&self, source_file: P<SourceFile>) {
        if self.files.read().unwrap().contains_key(&source_file) {
            return;
        }

        let mut named_imports: NamedImportsMap = FxHashMap::default();
        let mut namespace_imports: LocalNamesMap = FxHashMap::default();

        for &stmt in source_file.statements().nodes() {
            if !is_import_declaration(stmt) {
                continue;
            }
            let import_decl = stmt.as_import_declaration();
            let module_spec = import_decl.module_specifier();
            if !is_string_literal_like(module_spec) {
                continue;
            }
            let Some(named_bindings) = import_decl
                .import_clause()
                .and_then(|c| c.as_import_clause().named_bindings())
            else {
                continue;
            };

            let module_name = module_spec.text();
            if is_namespace_import(named_bindings) {
                namespace_imports
                    .entry(module_name.to_owned())
                    .or_default()
                    .insert(named_bindings.as_namespace_import().name().text().to_owned());
            } else if is_named_imports(named_bindings) {
                for &element in named_bindings.as_named_imports().elements().nodes() {
                    let spec = element.as_import_specifier();
                    let local_name = spec.name().text();
                    let exported_name = spec.property_name().map_or(local_name, |p| p.text());

                    named_imports
                        .entry(module_name.to_owned())
                        .or_default()
                        .entry(exported_name.to_owned())
                        .or_default()
                        .insert(local_name.to_owned());
                }
            }
        }

        self.files.write().unwrap().insert(
            source_file,
            ScannedFileImports {
                named_imports,
                namespace_imports,
            },
        );
    }
}
