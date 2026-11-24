//! `ImportManager` re-exports and TypeScript `SourceFile` AST transform (`import_typescript_transform`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/translator/src/import_manager/import_manager.ts` and
//! `import_typescript_transform.ts`.

use std::rc::Rc;

use indexmap::IndexMap;
use tsrs_ast::{Kind, Node, NodeFactory, NodeFlags, NodeVisitorHooks, SourceFile, new_node_visitor};
use tsrs_core::P;
use tsrs_printer::EmitContext;

pub use crate::imports::manager::{FinalizedImports, ImportManager, ImportManagerConfig};
use crate::imports::patch_alias_reference_resolution::ReferencedAliasDeclarations;
use super::typescript_ast_factory::default_translator_emit_context;

/// Preset [`ImportManagerConfig`] forcing namespace imports (`import * as i0 from '...'`) for all
/// newly generated imports without reusing original source-file import declarations.
///
/// Mirrors `presetImportManagerForceNamespaceImports` in `import_manager.ts`.
#[inline]
pub fn preset_import_manager_force_namespace_imports() -> ImportManagerConfig {
    ImportManagerConfig::force_namespace_imports()
}

/// Reusable TypeScript `SourceFile` transform produced from a finalized [`ImportManager`].
///
/// Mirrors `createTsTransformForImportManager` in
/// `@angular/compiler-cli/src/ngtsc/translator/src/import_manager/import_typescript_transform.ts`.
pub struct ImportTypeScriptTransform {
    finalized: FinalizedImports,
    extra_statements_for_files: IndexMap<String, Vec<P<Node>>>,
    emit_context: Option<P<EmitContext>>,
}

impl ImportTypeScriptTransform {
    /// Returns the finalized import edits backing this transform.
    #[inline]
    pub fn finalized(&self) -> &FinalizedImports {
        &self.finalized
    }

    /// Records any reused original alias declarations into `referenced_aliases` so downstream TS
    /// emit passes do not elide them.
    pub fn record_referenced_aliases(&self, referenced_aliases: &mut ReferencedAliasDeclarations) {
        referenced_aliases.extend(
            self.finalized
                .reused_original_alias_declarations
                .iter()
                .copied(),
        );
    }

    /// Transforms `source_file` by:
    /// 1. Deleting any `ImportDeclaration`s marked for deletion,
    /// 2. Updating existing `ImportDeclaration`s whose `NamedImports` had specifiers appended/removed,
    /// 3. Inserting newly generated namespace/named/side-effect imports after existing imports, and
    /// 4. Inserting any `extra_statements_for_files` immediately after imports and before body statements.
    pub fn transform_source_file(&self, source_file: P<SourceFile>) -> P<SourceFile> {
        let file_name = source_file.file_name();
        let extra_statements = self
            .extra_statements_for_files
            .get(file_name)
            .map_or(&[][..], Vec::as_slice);

        if !self.finalized.affected_files.contains(file_name) && extra_statements.is_empty() {
            return source_file;
        }

        let emit_ctx = self
            .emit_context
            .unwrap_or_else(default_translator_emit_context);
        let factory = emit_ctx.factory.as_node_factory().clone();

        let mut existing_imports = Vec::new();
        let mut body = Vec::new();

        for &stmt in source_file.statements().nodes() {
            if self.finalized.deleted_imports.contains(&stmt) {
                continue;
            }

            let visited_stmt = if tsrs_ast::is_import_declaration(stmt)
                && let Some(clause) = stmt.as_import_declaration().import_clause()
                && tsrs_ast::is_import_clause(clause)
            {
                let ic = clause.as_import_clause();
                let id = stmt.as_import_declaration();
                if let Some(named_bindings) = ic.named_bindings()
                    && tsrs_ast::is_named_imports(named_bindings)
                    && let Some(&replacement_named) =
                        self.finalized.updated_imports.get(&named_bindings)
                {
                    let orig_specs = named_bindings.as_named_imports().elements().nodes();
                    let rebuilt_specs: Vec<P<Node>> = replacement_named
                        .as_named_imports()
                        .elements()
                        .nodes()
                        .iter()
                        .map(|&spec| {
                            let is_orig = orig_specs.contains(&spec);
                            let is_reused = self
                                .finalized
                                .reused_original_alias_declarations
                                .contains(&spec);
                            if !is_orig || is_reused {
                                let sp = spec.as_import_specifier();
                                factory.new_import_specifier(
                                    sp.is_type_only(),
                                    sp.property_name(),
                                    sp.name(),
                                )
                            } else {
                                spec
                            }
                        })
                        .collect();
                    let new_named = factory
                        .update_named_imports(named_bindings, factory.new_node_list(rebuilt_specs));
                    let new_clause = if self
                        .finalized
                        .reused_original_alias_declarations
                        .contains(&clause)
                    {
                        factory.new_import_clause(ic.phase_modifier(), ic.name(), Some(new_named))
                    } else {
                        factory.update_import_clause(
                            clause,
                            ic.phase_modifier(),
                            ic.name(),
                            Some(new_named),
                        )
                    };
                    factory.update_import_declaration(
                        stmt,
                        id.modifiers(),
                        Some(new_clause),
                        id.module_specifier(),
                        id.attributes(),
                    )
                } else {
                    preserve_reused_import_declaration(
                        stmt,
                        &self.finalized.reused_original_alias_declarations,
                        &factory,
                    )
                }
            } else {
                stmt
            };

            if is_import_statement(visited_stmt) {
                existing_imports.push(visited_stmt);
            } else {
                body.push(visited_stmt);
            }
        }

        let file_new_imports: Vec<P<Node>> = self
            .finalized
            .new_imports
            .get(file_name)
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .map(|&decl| mark_subtree_synthesized(decl))
            .collect();

        let sanitized_extra: Vec<P<Node>> = extra_statements
            .iter()
            .map(|&stmt| sanitize_extra_statement(stmt, &factory, emit_ctx))
            .collect();

        let mut combined = Vec::with_capacity(
            existing_imports.len() + file_new_imports.len() + sanitized_extra.len() + body.len(),
        );
        combined.extend(existing_imports);
        combined.extend(file_new_imports);
        combined.extend(sanitized_extra);
        combined.extend(body);

        factory
            .update_source_file(
                source_file.as_node(),
                factory.new_node_list(combined),
                source_file.end_of_file_token,
            )
            .as_source_file_p()
    }
}

/// Clones any `ImportSpecifier` / `NamespaceImport` / `ImportClause` inside `stmt` that is listed
/// in `reused` via `factory` (`NodeFlags::Synthesized`) while preserving `stmt`'s `original` link
/// via `factory.update_import_declaration` so `tsrs` `ImportElisionTransformer` retains the
/// reused alias without breaking `CommonJS` module codegen.
pub fn preserve_reused_import_declaration<S: std::hash::BuildHasher>(
    stmt: P<Node>,
    reused: &std::collections::HashSet<P<Node>, S>,
    factory: &NodeFactory,
) -> P<Node> {
    if reused.is_empty() || !tsrs_ast::is_import_declaration(stmt) {
        return stmt;
    }
    let id = stmt.as_import_declaration();
    let Some(clause) = id.import_clause() else {
        return stmt;
    };
    if !tsrs_ast::is_import_clause(clause) {
        return stmt;
    }
    let ic = clause.as_import_clause();
    let clause_reused = reused.contains(&clause);
    let mut bindings_changed = false;
    let new_bindings = ic.named_bindings().map(|nb| {
        if tsrs_ast::is_namespace_import(nb) && reused.contains(&nb) {
            bindings_changed = true;
            factory.new_namespace_import(nb.as_namespace_import().name())
        } else if tsrs_ast::is_named_imports(nb) {
            let specs = nb.as_named_imports().elements().nodes();
            if specs.iter().any(|s| reused.contains(s)) {
                bindings_changed = true;
                let updated_specs: Vec<P<Node>> = specs
                    .iter()
                    .map(|&s| {
                        if reused.contains(&s) {
                            let sp = s.as_import_specifier();
                            factory.new_import_specifier(
                                sp.is_type_only(),
                                sp.property_name(),
                                sp.name(),
                            )
                        } else {
                            s
                        }
                    })
                    .collect();
                factory.update_named_imports(nb, factory.new_node_list(updated_specs))
            } else {
                nb
            }
        } else {
            nb
        }
    });

    if !clause_reused && !bindings_changed {
        return stmt;
    }

    let new_clause = if clause_reused {
        factory.new_import_clause(ic.phase_modifier(), ic.name(), new_bindings)
    } else {
        factory.update_import_clause(clause, ic.phase_modifier(), ic.name(), new_bindings)
    };
    factory.update_import_declaration(
        stmt,
        id.modifiers(),
        Some(new_clause),
        id.module_specifier(),
        id.attributes(),
    )
}

fn mark_node_synthesized(node: P<Node>) {
    node.flags.set(node.flags.get() | NodeFlags::Synthesized);
}

fn mark_subtree_synthesized(node: P<Node>) -> P<Node> {
    if node.parent().is_none() {
        mark_node_synthesized(node);
    }
    node.for_each_child(&mut |child| {
        mark_subtree_synthesized(child);
        false
    });
    node
}

fn sanitize_extra_statement(
    stmt: P<Node>,
    factory: &NodeFactory,
    emit_ctx: P<EmitContext>,
) -> P<Node> {
    let f_cb = factory.clone();
    let visit_fn: tsrs_ast::VisitFn = Rc::new(move |visitor, node: P<Node>| {
        if tsrs_ast::is_identifier(node)
            && node.parent().is_some_and(|p| {
                matches!(
                    p.kind(),
                    Kind::ImportSpecifier | Kind::NamespaceImport | Kind::ImportClause
                )
            })
        {
            let clone = f_cb.new_identifier(node.text());
            emit_ctx.set_original_ex(clone, node, true);
            return Some(clone);
        }
        if node.parent().is_none() {
            mark_node_synthesized(node);
        }
        visitor.visit_each_child(Some(node))
    });
    let mut nv = new_node_visitor(Some(visit_fn), Some(factory.clone()), NodeVisitorHooks::default());
    let visited = nv.visit_node(Some(stmt)).unwrap_or(stmt);
    mark_subtree_synthesized(visited)
}

/// Creates an [`ImportTypeScriptTransform`] from `manager` and optional per-file extra statements.
///
/// Mirrors `createTsTransformForImportManager` in `import_typescript_transform.ts`.
pub fn create_ts_transform_for_import_manager(
    manager: &ImportManager,
    extra_statements_for_files: Option<IndexMap<String, Vec<P<Node>>>>,
    emit_context: Option<P<EmitContext>>,
) -> ImportTypeScriptTransform {
    let mut finalized = manager.finalize();
    let extra_map = extra_statements_for_files.unwrap_or_default();
    for (file_name, stmts) in &extra_map {
        if !stmts.is_empty() {
            finalized.affected_files.insert(file_name.clone());
        }
    }
    ImportTypeScriptTransform {
        finalized,
        extra_statements_for_files: extra_map,
        emit_context,
    }
}

/// Convenience helper that finalizes `manager` and applies the TypeScript import transform to a
/// single `source_file` (inserting `extra_statements` after imports).
pub fn import_typescript_transform(
    manager: &ImportManager,
    source_file: P<SourceFile>,
    extra_statements: &[P<Node>],
    emit_context: Option<P<EmitContext>>,
) -> P<SourceFile> {
    let mut referenced = ReferencedAliasDeclarations::new();
    manager.transform_ts_file_with_aliases(
        source_file,
        extra_statements,
        &mut referenced,
        emit_context,
    )
}

fn is_import_statement(stmt: P<Node>) -> bool {
    tsrs_ast::is_import_declaration(stmt)
        || tsrs_ast::is_import_equals_declaration(stmt)
        || tsrs_ast::is_namespace_import(stmt)
}
