//! Port of `@angular/compiler/src/render3/view/t2_api.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/view/t2_api.ts`

use indexmap::IndexSet;

use crate::expression_parser::ast::{AST, BindingPipe};
use crate::property_mapping::ClassPropertyMapping;
use crate::render3::r3_ast::{
    BoundaryBlock, BoundaryErrorBlock, BoundAttribute, BoundEvent, Content, ContentBlock,
    DeferredBlock, DeferredBlockError, DeferredBlockLoading, DeferredBlockPlaceholder,
    DeferredTrigger, Element, ForLoopBlock, ForLoopBlockEmpty, HostElement, IfBlockBranch,
    LetDeclaration, Node, Reference, SwitchBlockCaseGroup, Template, TextAttribute, Variable,
};
use crate::util::ParseSourceSpan;

/// Node that introduces a lexical/view [`Scope`](crate::render3::view::t2_binder) in a template.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum ScopedNode {
    Template(Template),
    SwitchBlockCaseGroup(SwitchBlockCaseGroup),
    IfBlockBranch(IfBlockBranch),
    ForLoopBlock(ForLoopBlock),
    ForLoopBlockEmpty(ForLoopBlockEmpty),
    DeferredBlock(DeferredBlock),
    DeferredBlockError(DeferredBlockError),
    DeferredBlockLoading(DeferredBlockLoading),
    DeferredBlockPlaceholder(DeferredBlockPlaceholder),
    Content(Content),
    ContentBlock(ContentBlock),
    BoundaryBlock(BoundaryBlock),
    BoundaryErrorBlock(BoundaryErrorBlock),
    HostElement(HostElement),
}

impl ScopedNode {
    pub fn source_span(&self) -> &ParseSourceSpan {
        match self {
            Self::Template(n) => &n.source_span,
            Self::SwitchBlockCaseGroup(n) => &n.source_span,
            Self::IfBlockBranch(n) => &n.source_span,
            Self::ForLoopBlock(n) => &n.source_span,
            Self::ForLoopBlockEmpty(n) => &n.source_span,
            Self::DeferredBlock(n) => &n.source_span,
            Self::DeferredBlockError(n) => &n.source_span,
            Self::DeferredBlockLoading(n) => &n.source_span,
            Self::DeferredBlockPlaceholder(n) => &n.source_span,
            Self::Content(n) => &n.source_span,
            Self::ContentBlock(n) => &n.source_span,
            Self::BoundaryBlock(n) => &n.source_span,
            Self::BoundaryErrorBlock(n) => &n.source_span,
            Self::HostElement(n) => &n.source_span,
        }
    }

    pub fn kind_tag(&self) -> u8 {
        match self {
            Self::Template(_) => 1,
            Self::SwitchBlockCaseGroup(_) => 2,
            Self::IfBlockBranch(_) => 3,
            Self::ForLoopBlock(_) => 4,
            Self::ForLoopBlockEmpty(_) => 5,
            Self::DeferredBlock(_) => 6,
            Self::DeferredBlockError(_) => 7,
            Self::DeferredBlockLoading(_) => 8,
            Self::DeferredBlockPlaceholder(_) => 9,
            Self::Content(_) => 10,
            Self::ContentBlock(_) => 11,
            Self::BoundaryBlock(_) => 12,
            Self::BoundaryErrorBlock(_) => 13,
            Self::HostElement(_) => 14,
        }
    }
}

/// Template nodes that can own directives (`Element | Template | HostElement`).
#[derive(Debug, Clone, PartialEq)]
pub enum DirectiveOwner {
    Element(Element),
    Template(Template),
    HostElement(HostElement),
}

impl DirectiveOwner {
    pub fn source_span(&self) -> &ParseSourceSpan {
        match self {
            Self::Element(e) => &e.source_span,
            Self::Template(t) => &t.source_span,
            Self::HostElement(h) => &h.source_span,
        }
    }

    pub fn kind_tag(&self) -> u8 {
        match self {
            Self::Element(_) => 1,
            Self::Template(_) => 2,
            Self::HostElement(_) => 3,
        }
    }
}

impl From<Element> for DirectiveOwner {
    fn from(el: Element) -> Self {
        Self::Element(el)
    }
}

impl From<Template> for DirectiveOwner {
    fn from(tpl: Template) -> Self {
        Self::Template(tpl)
    }
}

impl From<HostElement> for DirectiveOwner {
    fn from(host: HostElement) -> Self {
        Self::HostElement(host)
    }
}

/// Template node (excluding `HostElement`) on which a directive reference can be resolved
/// (`Exclude<DirectiveOwner, HostElement>` in TypeScript).
#[derive(Debug, Clone, PartialEq)]
pub enum DirectiveOwnerNode {
    Element(Element),
    Template(Template),
}

/// Possible values that a template `#reference` can resolve to.
#[derive(Debug, Clone, PartialEq)]
pub enum ReferenceTarget<DirectiveT> {
    Directive {
        directive: DirectiveT,
        node: DirectiveOwnerNode,
    },
    Element(Element),
    Template(Template),
}

/// Entity that is local to and defined within a template (`Reference | Variable | LetDeclaration`).
#[derive(Debug, Clone, PartialEq)]
pub enum TemplateEntity {
    Reference(Reference),
    Variable(Variable),
    LetDeclaration(LetDeclaration),
}

impl TemplateEntity {
    pub fn name(&self) -> &str {
        match self {
            Self::Reference(r) => &r.name,
            Self::Variable(v) => &v.name,
            Self::LetDeclaration(l) => &l.name,
        }
    }

    pub fn source_span(&self) -> &ParseSourceSpan {
        match self {
            Self::Reference(r) => &r.source_span,
            Self::Variable(v) => &v.source_span,
            Self::LetDeclaration(l) => &l.source_span,
        }
    }

    pub fn kind_tag(&self) -> u8 {
        match self {
            Self::Reference(_) => 1,
            Self::Variable(_) => 2,
            Self::LetDeclaration(_) => 3,
        }
    }
}

impl From<Reference> for TemplateEntity {
    fn from(r: Reference) -> Self {
        Self::Reference(r)
    }
}

impl From<Variable> for TemplateEntity {
    fn from(v: Variable) -> Self {
        Self::Variable(v)
    }
}

impl From<LetDeclaration> for TemplateEntity {
    fn from(l: LetDeclaration) -> Self {
        Self::LetDeclaration(l)
    }
}

/// Attribute or event binding node (`BoundAttribute | BoundEvent | TextAttribute`).
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum BindingNode {
    BoundAttribute(BoundAttribute),
    BoundEvent(BoundEvent),
    TextAttribute(TextAttribute),
}

impl BindingNode {
    pub fn name(&self) -> &str {
        match self {
            Self::BoundAttribute(a) => &a.name,
            Self::BoundEvent(e) => &e.name,
            Self::TextAttribute(a) => &a.name,
        }
    }

    pub fn source_span(&self) -> &ParseSourceSpan {
        match self {
            Self::BoundAttribute(a) => &a.source_span,
            Self::BoundEvent(e) => &e.source_span,
            Self::TextAttribute(a) => &a.source_span,
        }
    }

    pub fn kind_tag(&self) -> u8 {
        match self {
            Self::BoundAttribute(_) => 1,
            Self::BoundEvent(_) => 2,
            Self::TextAttribute(_) => 3,
        }
    }
}

impl From<BoundAttribute> for BindingNode {
    fn from(a: BoundAttribute) -> Self {
        Self::BoundAttribute(a)
    }
}

impl From<BoundEvent> for BindingNode {
    fn from(e: BoundEvent) -> Self {
        Self::BoundEvent(e)
    }
}

impl From<TextAttribute> for BindingNode {
    fn from(a: TextAttribute) -> Self {
        Self::TextAttribute(a)
    }
}

/// Consumer of a [`BindingNode`] (`DirectiveT | Element | Template`).
#[derive(Debug, Clone, PartialEq)]
pub enum BindingConsumer<DirectiveT> {
    Directive(DirectiveT),
    Element(Element),
    Template(Template),
}

/// Kind of host directive binding conflict (`'input' | 'output'`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ConflictingBindingKind {
    Input,
    Output,
}

/// Information about a host directive binding that was exposed under conflicting aliases.
#[derive(Debug, Clone, PartialEq)]
pub struct ConflictingHostDirectiveBinding<DirectiveT> {
    pub directive: DirectiveT,
    pub class_property_name: String,
    pub conflicting_aliases: IndexSet<String>,
    pub kind: ConflictingBindingKind,
}

/// Host binding target inside a [`Target`].
#[derive(Debug, Clone, PartialEq)]
pub struct HostTarget<DirectiveT> {
    pub node: HostElement,
    pub directives: Vec<DirectiveT>,
}

/// A logical target for analysis, containing a template and/or host element bindings.
#[derive(Debug, Clone, PartialEq)]
pub struct Target<DirectiveT> {
    pub template: Option<std::sync::Arc<[Node]>>,
    pub host: Option<HostTarget<DirectiveT>>,
}

impl<DirectiveT> Default for Target<DirectiveT> {
    fn default() -> Self {
        Self {
            template: None,
            host: None,
        }
    }
}

impl<DirectiveT> Target<DirectiveT> {
    pub fn from_template(nodes: impl Into<std::sync::Arc<[Node]>>) -> Self {
        Self {
            template: Some(nodes.into()),
            host: None,
        }
    }

    pub fn from_host(node: HostElement, directives: Vec<DirectiveT>) -> Self {
        Self {
            template: None,
            host: Some(HostTarget { node, directives }),
        }
    }
}

/// Statically resolvable legacy animation trigger names on a component.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LegacyAnimationTriggerNames {
    pub includes_dynamic_animations: bool,
    pub static_trigger_names: Vec<String>,
}

/// Possible ways that a directive can be matched.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum MatchSource {
    /// The directive was matched by its CSS selector.
    #[default]
    Selector,
    /// The directive was applied as a host directive.
    HostDirective,
}

/// Metadata regarding a foreign component matched by tag name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForeignComponentMeta {
    pub name: String,
}

impl ForeignComponentMeta {
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into() }
    }
}

/// Metadata trait describing a directive or component for matching against template elements.
pub trait DirectiveMeta: Clone + PartialEq {
    fn name(&self) -> &str;
    fn ref_key(&self) -> &str;
    fn selector(&self) -> Option<&str>;
    fn is_component(&self) -> bool;
    fn inputs(&self) -> &ClassPropertyMapping;
    fn outputs(&self) -> &ClassPropertyMapping;
    fn export_as(&self) -> Option<&[String]>;
    fn is_structural(&self) -> bool;
    fn ng_content_selectors(&self) -> Option<&[String]>;
    fn preserve_whitespaces(&self) -> bool;
    fn animation_trigger_names(&self) -> Option<&LegacyAnimationTriggerNames>;
    fn match_source(&self) -> MatchSource;

    /// Returns a clone of `self` with replaced `inputs` and `outputs` mappings (used when merging
    /// duplicate host directives on the same element).
    #[must_use]
    fn with_merged_bindings(
        &self,
        inputs: ClassPropertyMapping,
        outputs: ClassPropertyMapping,
    ) -> Self;
}

/// Concrete implementation of [`DirectiveMeta`] for general template binding and analysis.
#[derive(Debug, Clone, PartialEq)]
pub struct SimpleDirectiveMeta {
    pub name: String,
    pub ref_key: String,
    pub selector: Option<String>,
    pub is_component: bool,
    pub inputs: ClassPropertyMapping,
    pub outputs: ClassPropertyMapping,
    pub export_as: Option<Vec<String>>,
    pub is_structural: bool,
    pub ng_content_selectors: Option<Vec<String>>,
    pub preserve_whitespaces: bool,
    pub animation_trigger_names: Option<LegacyAnimationTriggerNames>,
    pub match_source: MatchSource,
}

impl Default for SimpleDirectiveMeta {
    fn default() -> Self {
        Self {
            name: String::new(),
            ref_key: String::new(),
            selector: None,
            is_component: false,
            inputs: ClassPropertyMapping::empty(),
            outputs: ClassPropertyMapping::empty(),
            export_as: None,
            is_structural: false,
            ng_content_selectors: None,
            preserve_whitespaces: false,
            animation_trigger_names: None,
            match_source: MatchSource::Selector,
        }
    }
}

impl DirectiveMeta for SimpleDirectiveMeta {
    fn name(&self) -> &str {
        &self.name
    }

    fn ref_key(&self) -> &str {
        &self.ref_key
    }

    fn selector(&self) -> Option<&str> {
        self.selector.as_deref()
    }

    fn is_component(&self) -> bool {
        self.is_component
    }

    fn inputs(&self) -> &ClassPropertyMapping {
        &self.inputs
    }

    fn outputs(&self) -> &ClassPropertyMapping {
        &self.outputs
    }

    fn export_as(&self) -> Option<&[String]> {
        self.export_as.as_deref()
    }

    fn is_structural(&self) -> bool {
        self.is_structural
    }

    fn ng_content_selectors(&self) -> Option<&[String]> {
        self.ng_content_selectors.as_deref()
    }

    fn preserve_whitespaces(&self) -> bool {
        self.preserve_whitespaces
    }

    fn animation_trigger_names(&self) -> Option<&LegacyAnimationTriggerNames> {
        self.animation_trigger_names.as_ref()
    }

    fn match_source(&self) -> MatchSource {
        self.match_source
    }

    fn with_merged_bindings(
        &self,
        inputs: ClassPropertyMapping,
        outputs: ClassPropertyMapping,
    ) -> Self {
        let mut copy = self.clone();
        copy.inputs = inputs;
        copy.outputs = outputs;
        copy
    }
}

/// Interface to the template binding API (`TargetBinder<D>`).
pub trait TargetBinder<D: DirectiveMeta> {
    type Bound: BoundTarget<D>;

    fn bind(&self, target: Target<D>) -> Self::Bound;
}

/// Result of binding a [`Target`], providing semantic lookup methods over directives, bindings,
/// references, variables, `@let` declarations, pipes, scopes, and `@defer` blocks.
pub trait BoundTarget<DirectiveT: DirectiveMeta> {
    fn target(&self) -> &Target<DirectiveT>;

    fn get_directives_of_node(&self, node: &DirectiveOwner) -> Option<&[DirectiveT]>;

    fn get_foreign_component(&self, element: &Element) -> Option<&ForeignComponentMeta>;

    fn get_reference_target(&self, reference: &Reference) -> Option<&ReferenceTarget<DirectiveT>>;

    fn get_consumer_of_binding(&self, binding: &BindingNode) -> Option<&BindingConsumer<DirectiveT>>;

    fn get_expression_target(&self, expr: &AST) -> Option<&TemplateEntity>;

    fn get_definition_node_of_symbol(&self, symbol: &TemplateEntity) -> Option<&ScopedNode>;

    fn get_nesting_level(&self, node: &ScopedNode) -> usize;

    fn get_entities_in_scope(&self, node: Option<&ScopedNode>) -> &[TemplateEntity];

    fn get_used_directives(&self) -> Vec<DirectiveT>;

    fn get_eagerly_used_directives(&self) -> Vec<DirectiveT>;

    fn get_used_pipes(&self) -> Vec<String>;

    fn get_eagerly_used_pipes(&self) -> Vec<String>;

    fn get_defer_blocks(&self) -> &[DeferredBlock];

    fn get_deferred_trigger_target(
        &self,
        block: &DeferredBlock,
        trigger: &DeferredTrigger,
    ) -> Option<Element>;

    fn is_deferred(&self, node: &DirectiveOwner) -> bool;

    fn get_defer_blocks_of_node(&self, node: &DirectiveOwner) -> Vec<DeferredBlock>;

    fn get_defer_blocks_of_pipe(&self, ast: &BindingPipe) -> Vec<DeferredBlock>;

    fn get_conflicting_host_directive_bindings(
        &self,
        node: &DirectiveOwner,
    ) -> Option<&[ConflictingHostDirectiveBinding<DirectiveT>]>;
}
