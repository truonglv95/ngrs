//! Default import tracking and `WrappedNodeExpr` attachment helpers (`DefaultImportTracker`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/imports/src/default.ts`.

use std::sync::{LazyLock, RwLock};

use indexmap::IndexSet;
use ngrs_compiler::output::output_ast::{WrappedNode, WrappedNodeExpr};
use rustc_hash::FxHashMap;
use tsrs_ast::{Node, SourceFile, is_import_declaration};
use tsrs_core::P;
use tsrs_printer::EmitContext;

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

    /// Transforms `source_file` so any `ImportClause` previously recorded via
    /// [`Self::record_used_import`] is preserved during TypeScript import elision and module
    /// transformation (both ESM and `CommonJS`).
    ///
    /// Mirrors `DefaultImportTracker.importPreservingTransformer()` in
    /// `@angular/compiler-cli/src/ngtsc/imports/src/default.ts`.
    pub fn preserve_used_imports_in_source_file(
        &self,
        source_file: P<SourceFile>,
        emit_context: P<EmitContext>,
    ) -> P<SourceFile> {
        let orig_sf = emit_context
            .most_original(Some(source_file.as_node()))
            .and_then(|n| tsrs_ast::is_source_file(n).then(|| n.as_source_file_p()))
            .unwrap_or(source_file);
        let clauses_for_file = self
            .source_file_to_used_imports
            .get(orig_sf.file_name())
            .or_else(|| self.source_file_to_used_imports.get(source_file.file_name()));
        let Some(clauses_for_file) = clauses_for_file.filter(|set| !set.is_empty()) else {
            return source_file;
        };

        let factory = &emit_context.factory;
        let ast_factory = factory.as_node_factory();
        let mut changed = false;
        let mut updated_statements = Vec::with_capacity(source_file.statements().nodes().len());

        for &stmt in source_file.statements().nodes() {
            if is_import_declaration(stmt)
                && let Some(clause) = stmt.as_import_declaration().import_clause()
            {
                let orig_clause = emit_context.most_original(Some(clause)).unwrap_or(clause);
                if clauses_for_file.contains(&clause) || clauses_for_file.contains(&orig_clause) {
                    let ic = clause.as_import_clause();
                    // Synthesize a fresh `ImportClause` without a parse-tree `original` link so
                    // `ImportElisionTransformer` preserves the default import while keeping the
                    // `ImportDeclaration`'s `original` link intact for CommonJS module naming.
                    let preserved_clause = ast_factory.new_import_clause(
                        ic.phase_modifier(),
                        ic.name(),
                        ic.named_bindings(),
                    );
                    let id = stmt.as_import_declaration();
                    let updated_stmt = factory.update_import_declaration(
                        stmt,
                        id.modifiers(),
                        Some(preserved_clause),
                        id.module_specifier(),
                        id.attributes(),
                    );
                    updated_statements.push(updated_stmt);
                    changed = true;
                    continue;
                }
            }
            updated_statements.push(stmt);
        }

        if !changed {
            return source_file;
        }

        factory
            .update_source_file(
                source_file.as_node(),
                ast_factory.new_node_list(updated_statements),
                source_file.end_of_file_token,
            )
            .as_source_file_p()
    }

    /// Returns a `SourceFile` transformer closure that preserves default imports previously marked
    /// as used via [`Self::record_used_import`].
    ///
    /// Mirrors `DefaultImportTracker.importPreservingTransformer()` in
    /// `@angular/compiler-cli/src/ngtsc/imports/src/default.ts`.
    pub fn import_preserving_transformer(
        &self,
        emit_context: P<EmitContext>,
    ) -> impl Fn(P<SourceFile>) -> P<SourceFile> + '_ {
        move |source_file: P<SourceFile>| {
            self.preserve_used_imports_in_source_file(source_file, emit_context)
        }
    }
}
