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

use super::patch_alias_reference_resolution::{
    ReferencedAliasDeclarations, is_alias_import_declaration,
};
use crate::util::typescript::get_source_file;

static DEFAULT_IMPORT_DECLARATIONS: LazyLock<RwLock<Vec<(WrappedNode, P<Node>)>>> =
    LazyLock::new(|| RwLock::new(Vec::new()));
static REUSED_ALIAS_IMPORT_DECLARATIONS: LazyLock<RwLock<Vec<(WrappedNode, P<Node>)>>> =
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

/// Attaches the author's import binding (`ImportClause | NamespaceImport | ImportSpecifier`) to
/// `expr` to indicate that `expr` refers to the imported symbol through that binding, so that the
/// binding has to survive emit.
pub fn attach_alias_import_declaration(expr: &WrappedNodeExpr, alias_decl: P<Node>) {
    debug_assert!(
        is_alias_import_declaration(alias_decl),
        "attach_alias_import_declaration expects an AliasImportDeclaration, got {:?}",
        alias_decl.kind()
    );
    let mut entries = REUSED_ALIAS_IMPORT_DECLARATIONS
        .write()
        .expect("REUSED_ALIAS_IMPORT_DECLARATIONS lock poisoned");
    if let Some((_, existing_decl)) = entries.iter_mut().find(|(n, _)| n.ptr_eq(&expr.node)) {
        *existing_decl = alias_decl;
    } else {
        entries.push((expr.node.clone(), alias_decl));
    }
}

/// Obtains the import binding attached to `expr` via [`attach_alias_import_declaration`], or
/// `None` if `expr` does not reuse an import.
pub fn get_alias_import_declaration(expr: &WrappedNodeExpr) -> Option<P<Node>> {
    let entries = REUSED_ALIAS_IMPORT_DECLARATIONS
        .read()
        .expect("REUSED_ALIAS_IMPORT_DECLARATIONS lock poisoned");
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

    /// Records that `import_decl` (`ImportDeclaration`) or an `AliasImportDeclaration` is used at
    /// runtime.
    pub fn record_used_import(&mut self, import_decl: P<Node>) {
        if is_import_declaration(import_decl) {
            if let Some(import_clause) = import_decl.as_import_declaration().import_clause() {
                self.record_used_alias(import_clause);
            }
        } else if is_alias_import_declaration(import_decl) {
            self.record_used_alias(import_decl);
        }
    }

    /// Records that `alias_decl` (`ImportClause | NamespaceImport | ImportSpecifier`) is reused by
    /// generated code and must survive import elision.
    pub fn record_used_alias(&mut self, alias_decl: P<Node>) {
        if !is_alias_import_declaration(alias_decl) {
            return;
        }
        if let Some(sf) = get_source_file(alias_decl) {
            self.source_file_to_used_imports
                .entry(sf.file_name().to_owned())
                .or_default()
                .insert(alias_decl);
        }
    }

    /// Narrows `import_decl` down to the bindings that generated code refers to, or returns `None`
    /// if none of its bindings were reused.
    pub fn filter_used_import(
        &self,
        import_decl: P<Node>,
        emit_context: P<EmitContext>,
    ) -> Option<P<Node>> {
        let orig_decl = emit_context.most_original(Some(import_decl)).unwrap_or(import_decl);
        let sf = get_source_file(orig_decl).or_else(|| get_source_file(import_decl))?;
        let used = self.source_file_to_used_imports.get(sf.file_name())?;
        let id = import_decl.as_import_declaration();
        let clause = id.import_clause()?;
        let ic = clause.as_import_clause();
        let orig_clause = emit_context.most_original(Some(clause)).unwrap_or(clause);

        let name = if used.contains(&clause) || used.contains(&orig_clause) {
            ic.name()
        } else {
            None
        };

        let factory = &emit_context.factory;
        let ast_factory = factory.as_node_factory();
        let mut named_bindings = ic.named_bindings();
        if let Some(nb) = named_bindings {
            if tsrs_ast::is_namespace_import(nb) {
                let orig_nb = emit_context.most_original(Some(nb)).unwrap_or(nb);
                if !used.contains(&nb) && !used.contains(&orig_nb) {
                    named_bindings = None;
                }
            } else if tsrs_ast::is_named_imports(nb) {
                let kept: Vec<P<Node>> = nb
                    .as_named_imports()
                    .elements()
                    .nodes()
                    .iter()
                    .copied()
                    .filter(|&el| {
                        let orig_el = emit_context.most_original(Some(el)).unwrap_or(el);
                        used.contains(&el) || used.contains(&orig_el)
                    })
                    .collect();
                named_bindings = if kept.is_empty() {
                    None
                } else {
                    Some(ast_factory.new_named_imports(ast_factory.new_node_list(kept)))
                };
            }
        }

        if name.is_none() && named_bindings.is_none() {
            return None;
        }

        Some(factory.update_import_declaration(
            import_decl,
            id.modifiers(),
            Some(ast_factory.new_import_clause(ic.phase_modifier(), name, named_bindings)),
            id.module_specifier(),
            id.attributes(),
        ))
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
                let ic = clause.as_import_clause();
                let clause_used =
                    clauses_for_file.contains(&clause) || clauses_for_file.contains(&orig_clause);
                let nb_used = ic.named_bindings().is_some_and(|nb| {
                    let orig_nb = emit_context.most_original(Some(nb)).unwrap_or(nb);
                    if clauses_for_file.contains(&nb) || clauses_for_file.contains(&orig_nb) {
                        return true;
                    }
                    tsrs_ast::is_named_imports(nb)
                        && nb.as_named_imports().elements().nodes().iter().any(|&el| {
                            let orig_el = emit_context.most_original(Some(el)).unwrap_or(el);
                            clauses_for_file.contains(&el) || clauses_for_file.contains(&orig_el)
                        })
                });
                if clause_used || nb_used {
                    let named_bindings = ic.named_bindings().map(|nb| {
                        let orig_nb = emit_context.most_original(Some(nb)).unwrap_or(nb);
                        if tsrs_ast::is_namespace_import(nb)
                            && (clauses_for_file.contains(&nb) || clauses_for_file.contains(&orig_nb))
                        {
                            let ns = nb.as_namespace_import();
                            ast_factory.new_namespace_import(ns.name())
                        } else if tsrs_ast::is_named_imports(nb) {
                            let new_els: Vec<P<Node>> = nb
                                .as_named_imports()
                                .elements()
                                .nodes()
                                .iter()
                                .copied()
                                .map(|el| {
                                    let orig_el = emit_context.most_original(Some(el)).unwrap_or(el);
                                    if clauses_for_file.contains(&el)
                                        || clauses_for_file.contains(&orig_el)
                                    {
                                        let is = el.as_import_specifier();
                                        ast_factory.new_import_specifier(
                                            is.is_type_only(),
                                            is.property_name(),
                                            is.name(),
                                        )
                                    } else {
                                        el
                                    }
                                })
                                .collect();
                            ast_factory.new_named_imports(ast_factory.new_node_list(new_els))
                        } else {
                            nb
                        }
                    });
                    // Synthesize a fresh `ImportClause` without a parse-tree `original` link only
                    // when the default clause itself is used; otherwise update the existing clause
                    // so `ImportElisionTransformer` can still elide unused type-only specifiers.
                    let preserved_clause = if clause_used {
                        ast_factory.new_import_clause(
                            ic.phase_modifier(),
                            ic.name(),
                            named_bindings,
                        )
                    } else {
                        factory.update_import_clause(
                            clause,
                            ic.phase_modifier(),
                            ic.name(),
                            named_bindings,
                        )
                    };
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
