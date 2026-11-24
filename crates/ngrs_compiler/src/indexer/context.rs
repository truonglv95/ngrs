//! `IndexingContext` and `IndexerComponentInfo` collecting component templates for indexing.
//!
//! Port of `@angular/compiler/src/indexer/context.ts`.
//!
//! Reference: `_submodules/angular/packages/compiler/src/indexer/context.ts`

use std::fmt;

use crate::render3::view::t2_api::{BoundTarget, DirectiveMeta};
use crate::util::ParseSourceFile;

use super::api::{AbstractBoundTemplate, BoundTargetAdapter};

/// Metadata about a component's template file and whether it was declared inline.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TemplateMeta {
    /// Whether the component template is inline (`template: '...'`) rather than external (`templateUrl`).
    pub is_inline: bool,
    /// Template file recorded by the template parser.
    pub file: ParseSourceFile,
}

impl TemplateMeta {
    pub fn new(is_inline: bool, file: ParseSourceFile) -> Self {
        Self { is_inline, file }
    }
}

/// Intermediate representation of a component registered into an [`IndexingContext`].
///
/// Mirrors `IndexerComponentInfo<T>` in `@angular/compiler/src/indexer/context.ts`.
pub struct IndexerComponentInfo<T> {
    /// Component class declaration handle.
    pub declaration: T,
    /// Component CSS selector if it exists, otherwise `None`.
    pub selector: Option<String>,
    /// Bound template containing the parsed template AST and directive/pipe resolution bindings.
    pub bound_template: Box<dyn AbstractBoundTemplate<T>>,
    /// Metadata about the template source file.
    pub template_meta: TemplateMeta,
}

impl<T: fmt::Debug> fmt::Debug for IndexerComponentInfo<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IndexerComponentInfo")
            .field("declaration", &self.declaration)
            .field("selector", &self.selector)
            .field("template_meta", &self.template_meta)
            .finish_non_exhaustive()
    }
}

impl<T> IndexerComponentInfo<T> {
    pub fn new(
        declaration: T,
        selector: Option<String>,
        bound_template: Box<dyn AbstractBoundTemplate<T>>,
        template_meta: TemplateMeta,
    ) -> Self {
        Self {
            declaration,
            selector,
            bound_template,
            template_meta,
        }
    }

    /// Constructs an [`IndexerComponentInfo`] directly from a [`BoundTarget`] plus directive/pipe
    /// node mappers.
    pub fn from_bound_target<B, D, FDir, FPipe>(
        declaration: T,
        selector: Option<String>,
        bound_target: B,
        directive_node: FDir,
        pipe_lookup: FPipe,
        template_meta: TemplateMeta,
    ) -> Self
    where
        T: 'static,
        B: BoundTarget<D> + 'static,
        D: DirectiveMeta + 'static,
        FDir: Fn(&D) -> T + 'static,
        FPipe: Fn(&str) -> Option<T> + 'static,
    {
        Self {
            declaration,
            selector,
            bound_template: Box::new(BoundTargetAdapter::new(
                bound_target,
                directive_node,
                pipe_lookup,
            )),
            template_meta,
        }
    }
}

/// Type alias matching `@angular/compiler-cli/src/ngtsc/indexer`'s `ComponentInfo<T>`.
pub type ComponentInfo<T> = IndexerComponentInfo<T>;

/// A context for storing indexing information about components of a program.
///
/// An [`IndexingContext`] collects component and template analysis information from
/// decorator handlers and exposes them to [`generate_analysis`](super::transform::generate_analysis).
///
/// Mirrors `IndexingContext<T>` in `@angular/compiler/src/indexer/context.ts`.
pub struct IndexingContext<T> {
    pub components: Vec<IndexerComponentInfo<T>>,
}

impl<T> Default for IndexingContext<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: fmt::Debug> fmt::Debug for IndexingContext<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IndexingContext")
            .field("components", &self.components)
            .finish()
    }
}

impl<T> IndexingContext<T> {
    /// Creates an empty [`IndexingContext`].
    pub const fn new() -> Self {
        Self {
            components: Vec::new(),
        }
    }

    /// Adds a component to the context.
    pub fn add_component(&mut self, info: IndexerComponentInfo<T>) {
        self.components.push(info);
    }

    /// Returns the registered components slice.
    pub fn components(&self) -> &[IndexerComponentInfo<T>] {
        &self.components
    }

    /// Returns `true` if no components have been registered.
    pub fn is_empty(&self) -> bool {
        self.components.is_empty()
    }

    /// Returns the number of registered components.
    pub fn len(&self) -> usize {
        self.components.len()
    }
}
