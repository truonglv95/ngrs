//! Default import tracking and `WrappedNodeExpr` attachment helpers (`DefaultImportTracker`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/imports/src/default.ts`.

use std::sync::{LazyLock, RwLock};

use indexmap::IndexSet;
use ngrs_compiler::output::output_ast::{WrappedNode, WrappedNodeExpr};
use rustc_hash::FxHashMap;
use tsrs_ast::{Node, SourceFile, is_import_declaration};
use tsrs_core::P;

use super::patch_alias_reference_resolution::ReferencedAliasDeclarations;
use crate::util::typescript::get_source_file;

static DEFAULT_IMPORT_DECLARATIONS: LazyLock<RwLock<Vec<(WrappedNode, P<Node>)>>> =
    LazyLock::new(|| RwLock::new(Vec::new()));

/// Attaches a default `ImportDeclaration` to `expr` to record that `expr` depends on that default
/// import not being elided.
///
/// Mirrors `attachDefaultImportDeclaration` in `@angular/compiler-cli/src/ngtsc/imports/src/default.ts`.
pub fn attach_default_import_declaration(expr: &WrappedNodeExpr, import_decl: P<Node>) {
    debug_assert!(
        is_import_declaration(import_decl),
        "attach_default_import_declaration expects an ImportDeclaration, got {:?}",
        import_decl.kind()
    );
    let mut entries = DEFAULT_IMPORT_DECLARATIONS
        .write()
        .expect("DEFAULT_IMPORT_DECLARATIONS lock poisoned");
    if let Some((_, existing_decl)) = entries.iter_mut().find(|(n, _)| n.ptr_eq(&expr.node)) {
        *existing_decl = import_decl;
    } else {
        entries.push((expr.node.clone(), import_decl));
    }
}

/// Obtains the default `ImportDeclaration` attached to `expr` via
/// [`attach_default_import_declaration`], or `None` if none was attached.
///
/// Mirrors `getDefaultImportDeclaration` in `@angular/compiler-cli/src/ngtsc/imports/src/default.ts`.
pub fn get_default_import_declaration(expr: &WrappedNodeExpr) -> Option<P<Node>> {
    let entries = DEFAULT_IMPORT_DECLARATIONS
        .read()
        .expect("DEFAULT_IMPORT_DECLARATIONS lock poisoned");
    entries
        .iter()
        .find_map(|(n, decl)| n.ptr_eq(&expr.node).then_some(*decl))
}

/// Tracks default `ImportDeclaration`s consumed in value positions by Angular code generation so
/// their `ImportClause`s are preserved during TypeScript emit.
///
/// Mirrors `DefaultImportTracker` in `@angular/compiler-cli/src/ngtsc/imports/src/default.ts`.
#[derive(Debug, Clone, Default)]
pub struct DefaultImportTracker {
    /// Maps `SourceFile::file_name` to the ordered set of `ImportClause` nodes used in value
    /// positions.
    source_file_to_used_imports: FxHashMap<String, IndexSet<P<Node>>>,
}

impl DefaultImportTracker {
    /// Creates an empty [`DefaultImportTracker`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Records that the default import `import_decl` (`Kind::ImportDeclaration`) is used at
    /// runtime.
    pub fn record_used_import(&mut self, import_decl: P<Node>) {
        if !is_import_declaration(import_decl) {
            return;
        }
        if let Some(import_clause) = import_decl.as_import_declaration().import_clause()
            && let Some(sf) = get_source_file(import_decl)
        {
            self.source_file_to_used_imports
                .entry(sf.file_name().to_owned())
                .or_default()
                .insert(import_clause);
        }
    }

    /// Returns the preserved `ImportClause` nodes recorded for `file_name`, if any.
    pub fn used_import_clauses(&self, file_name: &str) -> Option<&IndexSet<P<Node>>> {
        self.source_file_to_used_imports.get(file_name)
    }

    /// Returns `true` if `import_clause` in `file_name` was recorded as used.
    pub fn is_used_import_clause(&self, file_name: &str, import_clause: P<Node>) -> bool {
        self.source_file_to_used_imports
            .get(file_name)
            .is_some_and(|set| set.contains(&import_clause))
    }

    /// Registers any used `ImportClause`s for `source_file` into `referenced_aliases` and returns
    /// `source_file` (mirroring `importPreservingTransformer` in `default.ts`).
    pub fn apply_to_source_file(
        &self,
        source_file: P<SourceFile>,
        referenced_aliases: &mut ReferencedAliasDeclarations,
    ) -> P<SourceFile> {
        if let Some(clauses) = self.source_file_to_used_imports.get(source_file.file_name()) {
            referenced_aliases.extend(clauses.iter().copied());
        }
        source_file
    }
}
