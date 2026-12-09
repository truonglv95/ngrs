//! Reference tracking (`OwningModule` and `Reference`) for TypeScript AST declarations.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/imports/src/references.ts`.

use ngrs_compiler::output::output_ast::Expression;
use tsrs_ast::{Node, SourceFile, is_identifier};
use tsrs_core::P;

use crate::reflection::{ClassDeclaration, ViaModule};
use crate::util::typescript::{get_source_file, identifier_of_node, node_start};

/// Module specifier and resolution context through which an external declaration was discovered.
///
/// Mirrors `OwningModule` in `@angular/compiler-cli/src/ngtsc/imports/src/references.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct OwningModule {
    pub specifier: String,
    pub resolution_context: String,
}

impl OwningModule {
    /// Creates a new [`OwningModule`].
    pub fn new(specifier: impl Into<String>, resolution_context: impl Into<String>) -> Self {
        Self {
            specifier: specifier.into(),
            resolution_context: resolution_context.into(),
        }
    }
}

/// Trait implemented by AST node handles stored inside a [`Reference`] (`P<Node>` and
/// [`ClassDeclaration`]).
pub trait ReferenceNode: Clone {
    /// Returns the underlying `tsrs_ast` [`P<Node>`].
    fn as_ts_node(&self) -> P<Node>;
}

impl ReferenceNode for P<Node> {
    #[inline]
    fn as_ts_node(&self) -> P<Node> {
        *self
    }
}

impl ReferenceNode for ClassDeclaration {
    #[inline]
    fn as_ts_node(&self) -> P<Node> {
        self.node
    }
}

/// Heap-shared provenance metadata of a [`Reference`] so cloning [`Reference`] across scopes,
/// selector matchers, and `R3BoundTarget`s is an O(1) `Arc::clone`.
#[derive(Debug, Clone, PartialEq)]
pub struct ReferenceInner {
    /// Compiler's best guess at an absolute module specifier owning this [`Reference`], or `None`
    /// if the node came from the current program (or via relative imports / ambient context).
    pub best_guess_owning_module: Option<OwningModule>,
    /// Identifiers in various source files known to refer to `node`.
    identifiers: Vec<P<Node>>,
    /// Module-scoped `ns.Foo` property access expressions known to refer to `node`.
    expressions: Vec<P<Node>>,
    /// Indicates that the [`Reference`] was created synthetically rather than via natural value resolution.
    pub synthetic: bool,
    /// Optional alias expression attached to this [`Reference`].
    pub alias: Option<Expression>,
    /// Whether this [`Reference`] came from an ambient declaration/import.
    pub is_ambient: bool,
    /// Stable string key identifying `node` within its source file (or synthetic identity).
    pub key: String,
}

/// A TypeScript AST node (`node: P<Node>` by default, or typed such as `Reference<ClassDeclaration>`)
/// paired with provenance metadata describing how it was discovered and how it can be referenced.
///
/// Mirrors `Reference<T>` in `@angular/compiler-cli/src/ngtsc/imports/src/references.ts`.
#[derive(Debug, Clone)]
pub struct Reference<T: ReferenceNode = P<Node>> {
    /// Target AST node.
    pub node: T,
    inner: std::sync::Arc<ReferenceInner>,
}

impl<T: ReferenceNode> std::ops::Deref for Reference<T> {
    type Target = ReferenceInner;

    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl<T: ReferenceNode> std::ops::DerefMut for Reference<T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut Self::Target {
        std::sync::Arc::make_mut(&mut self.inner)
    }
}

impl<T: ReferenceNode + PartialEq> PartialEq for Reference<T> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.node == other.node
            && (std::sync::Arc::ptr_eq(&self.inner, &other.inner) || *self.inner == *other.inner)
    }
}

impl<T: ReferenceNode> Reference<T> {
    /// Creates a [`Reference`] with no owning module and `is_ambient = false`.
    pub fn new(node: T) -> Self {
        Self::build(node, None, false)
    }

    /// Creates a [`Reference`] with an optional [`OwningModule`].
    pub fn with_owning_module(node: T, best_guess_owning_module: Option<OwningModule>) -> Self {
        Self::build(node, best_guess_owning_module, false)
    }

    /// Creates an ambient [`Reference`] (`is_ambient = true`, `best_guess_owning_module = None`).
    pub fn ambient(node: T) -> Self {
        Self::build(node, None, true)
    }

    /// Creates a [`Reference`] from a reflected [`ViaModule`] origin and `resolution_context` path.
    pub fn with_via_module(
        node: T,
        via_module: Option<&ViaModule>,
        resolution_context: impl Into<String>,
    ) -> Self {
        match via_module {
            Some(ViaModule::Ambient) => Self::ambient(node),
            Some(ViaModule::Module(specifier)) => Self::with_owning_module(
                node,
                Some(OwningModule::new(specifier.clone(), resolution_context)),
            ),
            None => Self::new(node),
        }
    }

    fn build(node: T, best_guess_owning_module: Option<OwningModule>, is_ambient: bool) -> Self {
        let ts_node = node.as_ts_node();
        let id = identifier_of_node(ts_node);
        let source_file = get_source_file(ts_node);

        let mut identifiers = Vec::new();
        if let Some(id_node) = id {
            identifiers.push(id_node);
        }

        let effective_owning = if is_ambient {
            None
        } else {
            best_guess_owning_module
        };

        let key = if let Some(sf) = source_file {
            let start = node_start(ts_node, Some(sf)).unwrap_or(0);
            format!("{}#{start}", sf.file_name())
        } else {
            let position = id
                .and_then(|id_node| {
                    get_source_file(id_node).and_then(|sf| node_start(id_node, Some(sf)))
                })
                .map_or_else(|| "null".to_owned(), |pos| pos.to_string());
            let spec = effective_owning
                .as_ref()
                .map_or("undefined", |m| m.specifier.as_str());
            let id_text = id.map_or("undefined", |i| i.text());
            format!("{spec}#{id_text}#{position}")
        };

        Self {
            node,
            inner: std::sync::Arc::new(ReferenceInner {
                best_guess_owning_module: effective_owning,
                identifiers,
                expressions: Vec::new(),
                synthetic: false,
                alias: None,
                is_ambient,
                key,
            }),
        }
    }

    /// Best guess at which module specifier owns this [`Reference`], or `None` if there isn't one.
    #[inline]
    pub fn owned_by_module_guess(&self) -> Option<&str> {
        self.best_guess_owning_module
            .as_ref()
            .map(|m| m.specifier.as_str())
    }

    /// Whether this [`Reference`] has a potential owning module.
    #[inline]
    pub fn has_owning_module_guess(&self) -> bool {
        self.best_guess_owning_module.is_some()
    }

    /// Name of the referenced node if available, suited for debugging only.
    #[inline]
    pub fn debug_name(&self) -> Option<&'static str> {
        identifier_of_node(self.node.as_ts_node()).map(|id| id.text())
    }

    /// Returns the attached alias [`Expression`], if any.
    #[inline]
    pub fn alias(&self) -> Option<&Expression> {
        self.alias.as_ref()
    }

    /// Returns all recorded `Identifier` nodes associated with this [`Reference`].
    #[inline]
    pub fn identifiers(&self) -> &[P<Node>] {
        &self.identifiers
    }

    /// Returns all recorded module-scoped `ns.Foo` expressions associated with this [`Reference`].
    #[inline]
    pub fn expressions(&self) -> &[P<Node>] {
        &self.expressions
    }

    /// Records a TypeScript `Identifier` node by which it is valid to refer to `node`.
    pub fn add_identifier(&mut self, identifier: P<Node>) {
        debug_assert!(
            is_identifier(identifier),
            "Reference::add_identifier expects an Identifier node, got {:?}",
            identifier.kind()
        );
        self.identifiers.push(identifier);
    }

    /// Finds an `Identifier` within this [`Reference`] that belongs to `context`, if any.
    pub fn get_identity_in(&self, context: P<SourceFile>) -> Option<P<Node>> {
        self.identifiers
            .iter()
            .copied()
            .find(|&id| get_source_file(id) == Some(context))
    }

    /// Records a module-scoped `ns.Foo` property access on a namespace import by which it is
    /// valid to refer to `node` within its source file.
    pub fn add_expression(&mut self, expr: P<Node>) {
        self.expressions.push(expr);
    }

    /// Gets either a local `Identifier` or a recorded namespace property access expression within
    /// this [`Reference`] that can be used to refer to it in `context`, if any.
    pub fn get_expression_in(&self, context: P<SourceFile>) -> Option<P<Node>> {
        self.get_identity_in(context).or_else(|| {
            self.expressions
                .iter()
                .copied()
                .find(|&expr| get_source_file(expr) == Some(context))
        })
    }

    /// Finds an `Identifier` for this [`Reference`] whose source span lies within `expr`.
    pub fn get_identity_in_expression(&self, expr: P<Node>) -> Option<P<Node>> {
        let sf = get_source_file(expr)?;
        let expr_pos = expr.pos().source_offset()?;
        let expr_end = expr.end().source_offset()?;

        self.identifiers.iter().copied().find(|&id| {
            if get_source_file(id) != Some(sf) {
                return false;
            }
            let Some(id_pos) = id.pos().source_offset() else {
                return false;
            };
            let Some(id_end) = id.end().source_offset() else {
                return false;
            };
            id_pos >= expr_pos && id_end <= expr_end
        })
    }

    /// Produces the expression node to anchor diagnostics within `container` (falling back to
    /// `fallback.unwrap_or(container)` when no identifier in `container` matches).
    pub fn get_origin_for_diagnostics(
        &self,
        container: P<Node>,
        fallback: Option<P<Node>>,
    ) -> P<Node> {
        self.get_identity_in_expression(container)
            .unwrap_or_else(|| fallback.unwrap_or(container))
    }

    /// Clones this [`Reference`] with `alias` attached, preserving all recorded identifiers.
    #[must_use]
    pub fn clone_with_alias(&self, alias: Expression) -> Self {
        let mut cloned = self.clone();
        let inner = std::sync::Arc::make_mut(&mut cloned.inner);
        inner.synthetic = false;
        inner.alias = Some(alias);
        cloned
    }

    /// Clones this [`Reference`] with its identifier list cleared, preserving `alias`.
    #[must_use]
    pub fn clone_with_no_identifiers(&self) -> Self {
        let mut cloned = self.clone();
        let inner = std::sync::Arc::make_mut(&mut cloned.inner);
        inner.synthetic = false;
        inner.identifiers.clear();
        inner.expressions.clear();
        cloned
    }

    /// Erases a typed `Reference<T>` into a `Reference<P<Node>>` while preserving all metadata.
    #[must_use]
    pub fn to_erased(&self) -> Reference<P<Node>> {
        Reference {
            node: self.node.as_ts_node(),
            inner: std::sync::Arc::clone(&self.inner),
        }
    }
}
