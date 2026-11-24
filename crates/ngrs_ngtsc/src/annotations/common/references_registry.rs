//! Registry for recording declaration [`Reference`]s discovered during decorator analysis
//! (`ReferencesRegistry` and `NoopReferencesRegistry`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/annotations/common/src/references_registry.ts`.

use std::rc::Rc;
use std::sync::Arc;

use crate::imports::Reference;
use crate::reflection::{ClassDeclaration, DeclarationNode};

/// Interface implemented by registries that record [`Reference`]s discovered by
/// `DecoratorHandler`s during analysis (e.g. for tree-shaking / entry-point bundling).
///
/// Mirrors `ReferencesRegistry` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/references_registry.ts`.
pub trait ReferencesRegistry {
    /// Registers one or more `references` originating from `source`.
    fn add(&self, source: DeclarationNode, references: &[Reference<DeclarationNode>]);

    /// Convenience helper registering typed [`Reference<ClassDeclaration>`] items by projecting
    /// each to [`Reference<DeclarationNode>`].
    fn add_class_references(
        &self,
        source: DeclarationNode,
        references: &[Reference<ClassDeclaration>],
    ) {
        if references.is_empty() {
            return;
        }
        let erased: Vec<Reference<DeclarationNode>> = references
            .iter()
            .map(|r| {
                let mut node_ref = if r.is_ambient {
                    Reference::ambient(r.node.node)
                } else {
                    Reference::with_owning_module(r.node.node, r.best_guess_owning_module.clone())
                };
                node_ref.synthetic = r.synthetic;
                node_ref.alias.clone_from(&r.alias);
                for &id in r.identifiers() {
                    if !node_ref.identifiers().contains(&id) {
                        node_ref.add_identifier(id);
                    }
                }
                node_ref
            })
            .collect();
        self.add(source, &erased);
    }
}

impl<T: ReferencesRegistry + ?Sized> ReferencesRegistry for &T {
    fn add(&self, source: DeclarationNode, references: &[Reference<DeclarationNode>]) {
        (**self).add(source, references);
    }
}

impl<T: ReferencesRegistry + ?Sized> ReferencesRegistry for Box<T> {
    fn add(&self, source: DeclarationNode, references: &[Reference<DeclarationNode>]) {
        (**self).add(source, references);
    }
}

impl<T: ReferencesRegistry + ?Sized> ReferencesRegistry for Rc<T> {
    fn add(&self, source: DeclarationNode, references: &[Reference<DeclarationNode>]) {
        (**self).add(source, references);
    }
}

impl<T: ReferencesRegistry + ?Sized> ReferencesRegistry for Arc<T> {
    fn add(&self, source: DeclarationNode, references: &[Reference<DeclarationNode>]) {
        (**self).add(source, references);
    }
}

/// No-op [`ReferencesRegistry`] implementation that discards all registered references.
///
/// Mirrors `NoopReferencesRegistry` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/references_registry.ts`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NoopReferencesRegistry;

impl NoopReferencesRegistry {
    pub const fn new() -> Self {
        Self
    }
}

impl ReferencesRegistry for NoopReferencesRegistry {
    fn add(&self, _source: DeclarationNode, _references: &[Reference<DeclarationNode>]) {}
}
