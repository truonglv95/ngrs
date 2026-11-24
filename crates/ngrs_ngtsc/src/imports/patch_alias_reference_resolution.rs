//! Tracking of referenced import alias declarations to prevent TypeScript import elision.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/imports/src/patch_alias_reference_resolution.ts`.

use rustc_hash::FxHashSet;
use tsrs_ast::{Node, is_import_clause, is_import_specifier, is_namespace_import};
use tsrs_core::P;

/// AST node representing an import alias declaration (`ImportSpecifier`, `NamespaceImport`, or
/// `ImportClause`).
pub type AliasImportDeclaration = P<Node>;

/// Returns `true` if `node` is an import alias declaration (`ImportSpecifier`, `NamespaceImport`,
/// or `ImportClause`).
///
/// Mirrors `isAliasImportDeclaration` in `patch_alias_reference_resolution.ts`.
#[inline]
pub fn is_alias_import_declaration(node: P<Node>) -> bool {
    is_import_specifier(node) || is_namespace_import(node) || is_import_clause(node)
}

/// Collects [`AliasImportDeclaration`] nodes referenced in value positions by Angular transforms
/// so downstream TypeScript emit passes retain their imports.
///
/// Mirrors the set returned by `loadIsReferencedAliasDeclarationPatch` in
/// `patch_alias_reference_resolution.ts`.
#[derive(Debug, Clone, Default)]
pub struct ReferencedAliasDeclarations {
    referenced: FxHashSet<AliasImportDeclaration>,
}

impl ReferencedAliasDeclarations {
    /// Creates an empty [`ReferencedAliasDeclarations`] tracker.
    pub fn new() -> Self {
        Self::default()
    }

    /// Marks `node` as referenced if it is an [`AliasImportDeclaration`].
    pub fn add(&mut self, node: AliasImportDeclaration) {
        if is_alias_import_declaration(node) {
            self.referenced.insert(node);
        }
    }

    /// Marks all valid alias declarations in `nodes` as referenced.
    pub fn extend(&mut self, nodes: impl IntoIterator<Item = AliasImportDeclaration>) {
        for node in nodes {
            self.add(node);
        }
    }

    /// Returns `true` if `node` has been marked as a referenced alias declaration.
    #[inline]
    pub fn is_referenced(&self, node: P<Node>) -> bool {
        is_alias_import_declaration(node) && self.referenced.contains(&node)
    }

    /// Returns the underlying set of referenced alias declarations.
    #[inline]
    pub fn as_set(&self) -> &FxHashSet<AliasImportDeclaration> {
        &self.referenced
    }

    /// Returns `true` if no alias declarations have been recorded.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.referenced.is_empty()
    }
}
