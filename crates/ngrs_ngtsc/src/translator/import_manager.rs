//! `ImportManager` re-exports and TypeScript `SourceFile` AST transform (`import_typescript_transform`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/translator/src/import_manager/import_manager.ts` and
//! `import_typescript_transform.ts`.

use indexmap::IndexMap;
use tsrs_ast::{Node, SourceFile};
use tsrs_core::P;
use tsrs_printer::EmitContext;

pub use crate::imports::manager::{FinalizedImports, ImportManager, ImportManagerConfig};
use crate::imports::patch_alias_reference_resolution::ReferencedAliasDeclarations;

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

        let factory = match self.emit_context {
            Some(ctx) => ctx.factory.as_node_factory().clone(),
            None => tsrs_ast::NodeFactory::default(),
        };

        let mut existing_imports = Vec::new();
        let mut body = Vec::new();

        for &stmt in source_file.statements().nodes() {
            if self.finalized.deleted_imports.contains(&stmt) {
                continue;
            }

            let visited_stmt = if tsrs_ast::is_import_declaration(stmt)
                && let Some(clause) = stmt.as_import_declaration().import_clause()
                && tsrs_ast::is_import_clause(clause)
                && let Some(named_bindings) = clause.as_import_clause().named_bindings()
                && tsrs_ast::is_named_imports(named_bindings)
                && let Some(&replacement_named) =
                    self.finalized.updated_imports.get(&named_bindings)
            {
                let ic = clause.as_import_clause();
                let new_clause = factory.update_import_clause(
                    clause,
                    ic.phase_modifier(),
                    ic.name(),
                    Some(replacement_named),
                );
                let id = stmt.as_import_declaration();
                factory.update_import_declaration(
                    stmt,
                    id.modifiers(),
                    Some(new_clause),
                    id.module_specifier(),
                    id.attributes(),
                )
            } else {
                stmt
            };

            if is_import_statement(visited_stmt) {
                existing_imports.push(visited_stmt);
            } else {
                body.push(visited_stmt);
            }
        }

        let file_new_imports = self
            .finalized
            .new_imports
            .get(file_name)
            .map_or(&[][..], Vec::as_slice);

        let mut combined = Vec::with_capacity(
            existing_imports.len() + file_new_imports.len() + extra_statements.len() + body.len(),
        );
        combined.extend(existing_imports);
        combined.extend_from_slice(file_new_imports);
        combined.extend_from_slice(extra_statements);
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
