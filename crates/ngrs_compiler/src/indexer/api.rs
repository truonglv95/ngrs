//! Public API types and traits for Angular template indexing.
//!
//! Port of `@angular/compiler/src/indexer/api.ts`.
//!
//! Reference: `_submodules/angular/packages/compiler/src/indexer/api.ts`

use std::fmt;
use std::hash::{Hash, Hasher};

use indexmap::IndexSet;
use rustc_hash::FxHasher;

pub use crate::expression_parser::ast::AbsoluteSourceSpan;
use crate::expression_parser::ast::AST;
use crate::render3::r3_ast as t;
use crate::render3::view::t2_api::{
    BindingConsumer, BindingNode, BoundTarget, DirectiveMeta, DirectiveOwner, DirectiveOwnerNode,
    ReferenceTarget, TemplateEntity,
};

/// Describes the kind of identifier found in an Angular template.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IdentifierKind {
    Property,
    /// Deprecated in Angular (`Call` + `PropertyRead` replaced `MethodCall`), retained for API parity.
    Method,
    Element,
    Template,
    Attribute,
    Reference,
    Variable,
    LetDeclaration,
    Input,
    Output,
    Pipe,
}

/// Common metadata shared by every [`TopLevelIdentifier`] and nested template identifier.
pub trait TemplateIdentifier {
    /// Identifier text (property/method/pipe/input/output/ref/var/let name, or element/template tag).
    fn name(&self) -> &str;
    /// Absolute byte span of the identifier in its containing source file.
    fn span(&self) -> AbsoluteSourceSpan;
    /// Semantic kind of this identifier.
    fn kind(&self) -> IdentifierKind;
}

/// Target of a [`PropertyIdentifier`] or [`MethodIdentifier`] when it resolves to a local
/// declaration inside the template (`#ref`, `let-*`, or `@let`), rather than a member on the
/// component class.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ExpressionTargetIdentifier<T> {
    Reference(ReferenceIdentifier<T>),
    Variable(VariableIdentifier),
    LetDeclaration(LetDeclarationIdentifier),
}

impl<T> TemplateIdentifier for ExpressionTargetIdentifier<T> {
    fn name(&self) -> &str {
        match self {
            Self::Reference(id) => &id.name,
            Self::Variable(id) => &id.name,
            Self::LetDeclaration(id) => &id.name,
        }
    }

    fn span(&self) -> AbsoluteSourceSpan {
        match self {
            Self::Reference(id) => id.span,
            Self::Variable(id) => id.span,
            Self::LetDeclaration(id) => id.span,
        }
    }

    fn kind(&self) -> IdentifierKind {
        match self {
            Self::Reference(_) => IdentifierKind::Reference,
            Self::Variable(_) => IdentifierKind::Variable,
            Self::LetDeclaration(_) => IdentifierKind::LetDeclaration,
        }
    }
}

/// Describes a property accessed in a template expression (including method call receivers,
/// property writes, and `$event`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PropertyIdentifier<T> {
    pub name: String,
    pub span: AbsoluteSourceSpan,
    pub kind: IdentifierKind,
    /// Local template target (`#ref`, `let-*` variable, or `@let` declaration), or `None` if this
    /// identifier points to a declaration on the component class.
    pub target: Option<ExpressionTargetIdentifier<T>>,
}

impl<T> PropertyIdentifier<T> {
    pub fn new(
        name: impl Into<String>,
        span: AbsoluteSourceSpan,
        target: Option<ExpressionTargetIdentifier<T>>,
    ) -> Self {
        Self {
            name: name.into(),
            span,
            kind: IdentifierKind::Property,
            target,
        }
    }
}

impl<T> TemplateIdentifier for PropertyIdentifier<T> {
    fn name(&self) -> &str {
        &self.name
    }

    fn span(&self) -> AbsoluteSourceSpan {
        self.span
    }

    fn kind(&self) -> IdentifierKind {
        self.kind
    }
}

/// Describes a method accessed in a template expression.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MethodIdentifier<T> {
    pub name: String,
    pub span: AbsoluteSourceSpan,
    pub kind: IdentifierKind,
    pub target: Option<ExpressionTargetIdentifier<T>>,
}

impl<T> MethodIdentifier<T> {
    pub fn new(
        name: impl Into<String>,
        span: AbsoluteSourceSpan,
        target: Option<ExpressionTargetIdentifier<T>>,
    ) -> Self {
        Self {
            name: name.into(),
            span,
            kind: IdentifierKind::Method,
            target,
        }
    }
}

impl<T> TemplateIdentifier for MethodIdentifier<T> {
    fn name(&self) -> &str {
        &self.name
    }

    fn span(&self) -> AbsoluteSourceSpan {
        self.span
    }

    fn kind(&self) -> IdentifierKind {
        self.kind
    }
}

/// Describes a static HTML attribute on an element or `<ng-template>` in a template.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AttributeIdentifier {
    pub name: String,
    pub span: AbsoluteSourceSpan,
    pub kind: IdentifierKind,
}

impl AttributeIdentifier {
    pub fn new(name: impl Into<String>, span: AbsoluteSourceSpan) -> Self {
        Self {
            name: name.into(),
            span,
            kind: IdentifierKind::Attribute,
        }
    }
}

impl TemplateIdentifier for AttributeIdentifier {
    fn name(&self) -> &str {
        &self.name
    }

    fn span(&self) -> AbsoluteSourceSpan {
        self.span
    }

    fn kind(&self) -> IdentifierKind {
        self.kind
    }
}

/// A reference to a matched directive declaration node and its selector.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DirectiveReference<T> {
    pub node: T,
    pub selector: Option<String>,
}

impl<T> DirectiveReference<T> {
    pub fn new(node: T, selector: Option<String>) -> Self {
        Self { node, selector }
    }
}

fn hash_index_set_unordered<E: Hash, H: Hasher>(set: &IndexSet<E>, state: &mut H) {
    set.len().hash(state);
    let mut combined: u64 = 0;
    for item in set {
        let mut elem_hasher = FxHasher::default();
        item.hash(&mut elem_hasher);
        combined = combined.wrapping_add(elem_hasher.finish());
    }
    combined.hash(state);
}

/// Describes an indexed HTML/component element in a template.
#[derive(Debug, Clone)]
pub struct ElementIdentifier<T> {
    pub name: String,
    pub span: AbsoluteSourceSpan,
    pub kind: IdentifierKind,
    /// Static attributes on the element.
    pub attributes: IndexSet<AttributeIdentifier>,
    /// Directives applied to the element.
    pub used_directives: IndexSet<DirectiveReference<T>>,
}

impl<T: Eq + Hash> ElementIdentifier<T> {
    pub fn new(
        name: impl Into<String>,
        span: AbsoluteSourceSpan,
        attributes: IndexSet<AttributeIdentifier>,
        used_directives: IndexSet<DirectiveReference<T>>,
    ) -> Self {
        Self {
            name: name.into(),
            span,
            kind: IdentifierKind::Element,
            attributes,
            used_directives,
        }
    }
}

impl<T: PartialEq> PartialEq for ElementIdentifier<T> {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
            && self.span == other.span
            && self.kind == other.kind
            && self.attributes == other.attributes
            && self.used_directives.len() == other.used_directives.len()
            && self
                .used_directives
                .iter()
                .all(|d| other.used_directives.iter().any(|o| o == d))
    }
}

impl<T: Eq> Eq for ElementIdentifier<T> {}

impl<T: Hash> Hash for ElementIdentifier<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.name.hash(state);
        self.span.hash(state);
        self.kind.hash(state);
        hash_index_set_unordered(&self.attributes, state);
        hash_index_set_unordered(&self.used_directives, state);
    }
}

impl<T> TemplateIdentifier for ElementIdentifier<T> {
    fn name(&self) -> &str {
        &self.name
    }

    fn span(&self) -> AbsoluteSourceSpan {
        self.span
    }

    fn kind(&self) -> IdentifierKind {
        self.kind
    }
}

/// Describes an indexed `<ng-template>` or structural-directive template node in a component template.
#[derive(Debug, Clone)]
pub struct TemplateNodeIdentifier<T> {
    pub name: String,
    pub span: AbsoluteSourceSpan,
    pub kind: IdentifierKind,
    /// Static attributes on the template node.
    pub attributes: IndexSet<AttributeIdentifier>,
    /// Directives applied to the template node.
    pub used_directives: IndexSet<DirectiveReference<T>>,
}

impl<T: Eq + Hash> TemplateNodeIdentifier<T> {
    pub fn new(
        name: impl Into<String>,
        span: AbsoluteSourceSpan,
        attributes: IndexSet<AttributeIdentifier>,
        used_directives: IndexSet<DirectiveReference<T>>,
    ) -> Self {
        Self {
            name: name.into(),
            span,
            kind: IdentifierKind::Template,
            attributes,
            used_directives,
        }
    }
}

impl<T: PartialEq> PartialEq for TemplateNodeIdentifier<T> {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
            && self.span == other.span
            && self.kind == other.kind
            && self.attributes == other.attributes
            && self.used_directives.len() == other.used_directives.len()
            && self
                .used_directives
                .iter()
                .all(|d| other.used_directives.iter().any(|o| o == d))
    }
}

impl<T: Eq> Eq for TemplateNodeIdentifier<T> {}

impl<T: Hash> Hash for TemplateNodeIdentifier<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.name.hash(state);
        self.span.hash(state);
        self.kind.hash(state);
        hash_index_set_unordered(&self.attributes, state);
        hash_index_set_unordered(&self.used_directives, state);
    }
}

impl<T> TemplateIdentifier for TemplateNodeIdentifier<T> {
    fn name(&self) -> &str {
        &self.name
    }

    fn span(&self) -> AbsoluteSourceSpan {
        self.span
    }

    fn kind(&self) -> IdentifierKind {
        self.kind
    }
}

/// Identifiers that can host directives in a template (`ElementIdentifier<T> | TemplateNodeIdentifier<T>`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ElementOrTemplateIdentifier<T> {
    Element(ElementIdentifier<T>),
    Template(TemplateNodeIdentifier<T>),
}

/// Type alias matching Angular's `DirectiveHostIdentifier<T>`.
pub type DirectiveHostIdentifier<T> = ElementOrTemplateIdentifier<T>;

impl<T> ElementOrTemplateIdentifier<T> {
    pub fn attributes(&self) -> &IndexSet<AttributeIdentifier> {
        match self {
            Self::Element(el) => &el.attributes,
            Self::Template(tpl) => &tpl.attributes,
        }
    }

    pub fn used_directives(&self) -> &IndexSet<DirectiveReference<T>> {
        match self {
            Self::Element(el) => &el.used_directives,
            Self::Template(tpl) => &tpl.used_directives,
        }
    }
}

impl<T> TemplateIdentifier for ElementOrTemplateIdentifier<T> {
    fn name(&self) -> &str {
        match self {
            Self::Element(el) => &el.name,
            Self::Template(tpl) => &tpl.name,
        }
    }

    fn span(&self) -> AbsoluteSourceSpan {
        match self {
            Self::Element(el) => el.span,
            Self::Template(tpl) => tpl.span,
        }
    }

    fn kind(&self) -> IdentifierKind {
        match self {
            Self::Element(_) => IdentifierKind::Element,
            Self::Template(_) => IdentifierKind::Template,
        }
    }
}

/// Resolved target of a [`ReferenceIdentifier`] (`#foo` or `#foo="exportAs"`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ReferenceIdentifierTarget<T> {
    /// The template AST node (`Element` or `Template`) that the reference targets.
    pub node: ElementOrTemplateIdentifier<T>,
    /// The directive on `node` that the reference targets, or `None` if no directive is targeted.
    pub directive: Option<T>,
}

impl<T> ReferenceIdentifierTarget<T> {
    pub fn new(node: ElementOrTemplateIdentifier<T>, directive: Option<T>) -> Self {
        Self { node, directive }
    }
}

/// Describes a local reference in a template like `"foo"` in `<div #foo></div>`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ReferenceIdentifier<T> {
    pub name: String,
    pub span: AbsoluteSourceSpan,
    pub kind: IdentifierKind,
    /// The target of this reference, or `None` if the target is not known.
    pub target: Option<ReferenceIdentifierTarget<T>>,
}

impl<T> ReferenceIdentifier<T> {
    pub fn new(
        name: impl Into<String>,
        span: AbsoluteSourceSpan,
        target: Option<ReferenceIdentifierTarget<T>>,
    ) -> Self {
        Self {
            name: name.into(),
            span,
            kind: IdentifierKind::Reference,
            target,
        }
    }
}

impl<T> TemplateIdentifier for ReferenceIdentifier<T> {
    fn name(&self) -> &str {
        &self.name
    }

    fn span(&self) -> AbsoluteSourceSpan {
        self.span
    }

    fn kind(&self) -> IdentifierKind {
        self.kind
    }
}

/// Describes a template variable like `"foo"` in `<div *ngFor="let foo of foos"></div>` or `@for`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct VariableIdentifier {
    pub name: String,
    pub span: AbsoluteSourceSpan,
    pub kind: IdentifierKind,
}

impl VariableIdentifier {
    pub fn new(name: impl Into<String>, span: AbsoluteSourceSpan) -> Self {
        Self {
            name: name.into(),
            span,
            kind: IdentifierKind::Variable,
        }
    }
}

impl TemplateIdentifier for VariableIdentifier {
    fn name(&self) -> &str {
        &self.name
    }

    fn span(&self) -> AbsoluteSourceSpan {
        self.span
    }

    fn kind(&self) -> IdentifierKind {
        self.kind
    }
}

/// Describes an `@let` declaration in a template (`@let foo = expr;`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LetDeclarationIdentifier {
    pub name: String,
    pub span: AbsoluteSourceSpan,
    pub kind: IdentifierKind,
}

impl LetDeclarationIdentifier {
    pub fn new(name: impl Into<String>, span: AbsoluteSourceSpan) -> Self {
        Self {
            name: name.into(),
            span,
            kind: IdentifierKind::LetDeclaration,
        }
    }
}

impl TemplateIdentifier for LetDeclarationIdentifier {
    fn name(&self) -> &str {
        &self.name
    }

    fn span(&self) -> AbsoluteSourceSpan {
        self.span
    }

    fn kind(&self) -> IdentifierKind {
        self.kind
    }
}

/// Wrapper around a target declaration node (`{ node: T }` in Angular's `BoundAttributeIdentifier`
/// and `PipeIdentifier`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TargetNode<T> {
    pub node: T,
}

impl<T> TargetNode<T> {
    pub const fn new(node: T) -> Self {
        Self { node }
    }
}

/// Describes a bound attribute, static input attribute, or bound event targeting an Angular
/// `@Input` or `@Output` (`IdentifierKind::Input` or `IdentifierKind::Output`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BoundAttributeIdentifier<T> {
    pub name: String,
    pub span: AbsoluteSourceSpan,
    pub kind: IdentifierKind,
    pub target: Option<TargetNode<T>>,
}

impl<T> BoundAttributeIdentifier<T> {
    pub fn new(
        name: impl Into<String>,
        span: AbsoluteSourceSpan,
        kind: IdentifierKind,
        target: Option<TargetNode<T>>,
    ) -> Self {
        debug_assert!(matches!(kind, IdentifierKind::Input | IdentifierKind::Output));
        Self {
            name: name.into(),
            span,
            kind,
            target,
        }
    }
}

impl<T> TemplateIdentifier for BoundAttributeIdentifier<T> {
    fn name(&self) -> &str {
        &self.name
    }

    fn span(&self) -> AbsoluteSourceSpan {
        self.span
    }

    fn kind(&self) -> IdentifierKind {
        self.kind
    }
}

/// Describes a pipe used in a template expression (`{{ value | myPipe }}`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PipeIdentifier<T> {
    pub name: String,
    pub span: AbsoluteSourceSpan,
    pub kind: IdentifierKind,
    pub target: Option<TargetNode<T>>,
}

impl<T> PipeIdentifier<T> {
    pub fn new(
        name: impl Into<String>,
        span: AbsoluteSourceSpan,
        target: Option<TargetNode<T>>,
    ) -> Self {
        Self {
            name: name.into(),
            span,
            kind: IdentifierKind::Pipe,
            target,
        }
    }
}

impl<T> TemplateIdentifier for PipeIdentifier<T> {
    fn name(&self) -> &str {
        &self.name
    }

    fn span(&self) -> AbsoluteSourceSpan {
        self.span
    }

    fn kind(&self) -> IdentifierKind {
        self.kind
    }
}

/// Identifiers recorded at the top level of a template without surrounding HTML hierarchy context.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TopLevelIdentifier<T> {
    Property(PropertyIdentifier<T>),
    Method(MethodIdentifier<T>),
    Element(ElementIdentifier<T>),
    Template(TemplateNodeIdentifier<T>),
    Reference(ReferenceIdentifier<T>),
    Variable(VariableIdentifier),
    LetDeclaration(LetDeclarationIdentifier),
    BoundAttribute(BoundAttributeIdentifier<T>),
    Pipe(PipeIdentifier<T>),
}

impl<T> TopLevelIdentifier<T> {
    pub fn name(&self) -> &str {
        TemplateIdentifier::name(self)
    }

    pub fn span(&self) -> AbsoluteSourceSpan {
        TemplateIdentifier::span(self)
    }

    pub fn kind(&self) -> IdentifierKind {
        TemplateIdentifier::kind(self)
    }

    pub const fn as_property(&self) -> Option<&PropertyIdentifier<T>> {
        match self {
            Self::Property(p) => Some(p),
            _ => None,
        }
    }

    pub const fn as_method(&self) -> Option<&MethodIdentifier<T>> {
        match self {
            Self::Method(m) => Some(m),
            _ => None,
        }
    }

    pub const fn as_element(&self) -> Option<&ElementIdentifier<T>> {
        match self {
            Self::Element(e) => Some(e),
            _ => None,
        }
    }

    pub const fn as_template(&self) -> Option<&TemplateNodeIdentifier<T>> {
        match self {
            Self::Template(t) => Some(t),
            _ => None,
        }
    }

    pub const fn as_reference(&self) -> Option<&ReferenceIdentifier<T>> {
        match self {
            Self::Reference(r) => Some(r),
            _ => None,
        }
    }

    pub const fn as_variable(&self) -> Option<&VariableIdentifier> {
        match self {
            Self::Variable(v) => Some(v),
            _ => None,
        }
    }

    pub const fn as_let_declaration(&self) -> Option<&LetDeclarationIdentifier> {
        match self {
            Self::LetDeclaration(l) => Some(l),
            _ => None,
        }
    }

    pub const fn as_bound_attribute(&self) -> Option<&BoundAttributeIdentifier<T>> {
        match self {
            Self::BoundAttribute(b) => Some(b),
            _ => None,
        }
    }

    pub const fn as_pipe(&self) -> Option<&PipeIdentifier<T>> {
        match self {
            Self::Pipe(p) => Some(p),
            _ => None,
        }
    }
}

impl<T> TemplateIdentifier for TopLevelIdentifier<T> {
    fn name(&self) -> &str {
        match self {
            Self::Property(id) => &id.name,
            Self::Method(id) => &id.name,
            Self::Element(id) => &id.name,
            Self::Template(id) => &id.name,
            Self::Reference(id) => &id.name,
            Self::Variable(id) => &id.name,
            Self::LetDeclaration(id) => &id.name,
            Self::BoundAttribute(id) => &id.name,
            Self::Pipe(id) => &id.name,
        }
    }

    fn span(&self) -> AbsoluteSourceSpan {
        match self {
            Self::Property(id) => id.span,
            Self::Method(id) => id.span,
            Self::Element(id) => id.span,
            Self::Template(id) => id.span,
            Self::Reference(id) => id.span,
            Self::Variable(id) => id.span,
            Self::LetDeclaration(id) => id.span,
            Self::BoundAttribute(id) => id.span,
            Self::Pipe(id) => id.span,
        }
    }

    fn kind(&self) -> IdentifierKind {
        match self {
            Self::Property(_) => IdentifierKind::Property,
            Self::Method(_) => IdentifierKind::Method,
            Self::Element(_) => IdentifierKind::Element,
            Self::Template(_) => IdentifierKind::Template,
            Self::Reference(_) => IdentifierKind::Reference,
            Self::Variable(_) => IdentifierKind::Variable,
            Self::LetDeclaration(_) => IdentifierKind::LetDeclaration,
            Self::BoundAttribute(id) => id.kind,
            Self::Pipe(_) => IdentifierKind::Pipe,
        }
    }
}

/// Error recorded while indexing a component template.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct IndexerError {
    pub message: String,
}

impl IndexerError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for IndexerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for IndexerError {}

/// Analyzed template data inside an [`IndexedComponent`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexedComponentTemplate<T: Eq + Hash> {
    pub identifiers: IndexSet<TopLevelIdentifier<T>>,
    pub file_url: String,
}

/// Describes an analyzed, indexed Angular component and its template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexedComponent<T: Eq + Hash> {
    pub name: String,
    pub selector: Option<String>,
    pub file_url: String,
    pub template: IndexedComponentTemplate<T>,
    pub errors: Vec<IndexerError>,
}

/// Reference target returned by [`AbstractBoundTemplate::get_reference_target`].
#[derive(Debug, Clone, PartialEq)]
pub enum BoundReferenceTarget<T> {
    Element(t::Element),
    Template(t::Template),
    Directive {
        node: DirectiveOwnerNode,
        directive: T,
    },
}

/// Consumer returned by [`AbstractBoundTemplate::get_consumer_of_binding`].
#[derive(Debug, Clone, PartialEq)]
pub enum BoundBindingConsumer<T> {
    Directive(T),
    Element(t::Element),
    Template(t::Template),
}

/// Entry returned by [`AbstractBoundTemplate::get_used_directives`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct UsedDirective<T> {
    pub node: T,
    pub is_component: bool,
}

/// Abstract representation of a bound template, providing methods to query directives, bindings,
/// pipes, and local targets in the template.
///
/// Mirrors `AbstractBoundTemplate<T>` in `@angular/compiler/src/indexer/api.ts`.
pub trait AbstractBoundTemplate<T> {
    fn get_directives_of_node(&self, node: &DirectiveOwnerNode)
    -> Option<Vec<DirectiveReference<T>>>;

    fn get_reference_target(&self, reference: &t::Reference) -> Option<BoundReferenceTarget<T>>;

    fn get_consumer_of_binding(&self, _binding: &BindingNode) -> Option<BoundBindingConsumer<T>> {
        None
    }

    fn get_expression_target(&self, ast: &AST) -> Option<TemplateEntity>;

    fn get_used_directives(&self) -> Vec<UsedDirective<T>>;

    fn get_template_ast(&self) -> Option<&[t::Node]>;

    fn get_pipe(&self, name: &str) -> Option<T>;
}

/// Adapter extracting declaration name and source file path from a declaration handle `T`.
///
/// Mirrors `NodeAdapter<T>` in `@angular/compiler/src/indexer/api.ts`.
pub trait NodeAdapter<T> {
    fn get_name(&self, node: &T) -> String;
    fn get_file_name(&self, node: &T) -> String;
}

impl<T, A: NodeAdapter<T> + ?Sized> NodeAdapter<T> for &A {
    fn get_name(&self, node: &T) -> String {
        (**self).get_name(node)
    }

    fn get_file_name(&self, node: &T) -> String {
        (**self).get_file_name(node)
    }
}

/// Generic [`AbstractBoundTemplate`] adapter wrapping any [`BoundTarget<D>`] along with closures
/// mapping directives (`&D -> T`) and pipe names (`&str -> Option<T>`).
pub struct BoundTargetAdapter<B, D, FDir, FPipe> {
    bound_target: B,
    directive_node: FDir,
    pipe_lookup: FPipe,
    _marker: std::marker::PhantomData<fn() -> D>,
}

impl<B, D, FDir, FPipe> BoundTargetAdapter<B, D, FDir, FPipe> {
    pub fn new(bound_target: B, directive_node: FDir, pipe_lookup: FPipe) -> Self {
        Self {
            bound_target,
            directive_node,
            pipe_lookup,
            _marker: std::marker::PhantomData,
        }
    }

    pub fn bound_target(&self) -> &B {
        &self.bound_target
    }
}

impl<T, B, D, FDir, FPipe> AbstractBoundTemplate<T> for BoundTargetAdapter<B, D, FDir, FPipe>
where
    B: BoundTarget<D>,
    D: DirectiveMeta,
    FDir: Fn(&D) -> T,
    FPipe: Fn(&str) -> Option<T>,
{
    fn get_directives_of_node(
        &self,
        node: &DirectiveOwnerNode,
    ) -> Option<Vec<DirectiveReference<T>>> {
        let owner = match node {
            DirectiveOwnerNode::Element(el) => DirectiveOwner::Element(el.clone()),
            DirectiveOwnerNode::Template(tpl) => DirectiveOwner::Template(tpl.clone()),
        };
        let dirs = self.bound_target.get_directives_of_node(&owner)?;
        Some(
            dirs.iter()
                .map(|dir| DirectiveReference {
                    node: (self.directive_node)(dir),
                    selector: dir.selector().map(str::to_owned),
                })
                .collect(),
        )
    }

    fn get_reference_target(&self, reference: &t::Reference) -> Option<BoundReferenceTarget<T>> {
        match self.bound_target.get_reference_target(reference)? {
            ReferenceTarget::Element(el) => Some(BoundReferenceTarget::Element(el.clone())),
            ReferenceTarget::Template(tpl) => Some(BoundReferenceTarget::Template(tpl.clone())),
            ReferenceTarget::Directive { directive, node } => {
                Some(BoundReferenceTarget::Directive {
                    node: node.clone(),
                    directive: (self.directive_node)(directive),
                })
            }
        }
    }

    fn get_consumer_of_binding(&self, binding: &BindingNode) -> Option<BoundBindingConsumer<T>> {
        match self.bound_target.get_consumer_of_binding(binding)? {
            BindingConsumer::Directive(dir) => {
                Some(BoundBindingConsumer::Directive((self.directive_node)(dir)))
            }
            BindingConsumer::Element(el) => Some(BoundBindingConsumer::Element(el.clone())),
            BindingConsumer::Template(tpl) => Some(BoundBindingConsumer::Template(tpl.clone())),
        }
    }

    fn get_expression_target(&self, ast: &AST) -> Option<TemplateEntity> {
        self.bound_target.get_expression_target(ast).cloned()
    }

    fn get_used_directives(&self) -> Vec<UsedDirective<T>> {
        self.bound_target
            .get_used_directives()
            .iter()
            .map(|dir| UsedDirective {
                node: (self.directive_node)(dir),
                is_component: dir.is_component(),
            })
            .collect()
    }

    fn get_template_ast(&self) -> Option<&[t::Node]> {
        self.bound_target.target().template.as_deref()
    }

    fn get_pipe(&self, name: &str) -> Option<T> {
        (self.pipe_lookup)(name)
    }
}
