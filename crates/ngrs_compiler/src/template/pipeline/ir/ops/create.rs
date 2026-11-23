//! Port of `@angular/compiler/src/template/pipeline/ir/src/ops/create.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/ir/src/ops/create.ts`

use indexmap::{IndexMap, IndexSet};

use crate::core::SecurityContext;
use crate::i18n::i18n_ast as i18n;
use crate::output::output_ast as o;
use crate::render3::r3_ast as t;
use crate::util::ParseSourceSpan;

use super::super::enums::{
    AnimationKind, BindingKind, DeferOpModifierKind, DeferTriggerKind, I18nContextKind,
    I18nParamValueFlags, Namespace, OpKind, TDeferDetailsFlags, TemplateKind,
};
pub use super::super::handle::ConstIndex;
use super::super::handle::{SlotHandle, XrefId};
use super::super::operations::{Op, OpList};
use super::super::traits::{ConsumesSlotOpTrait, ConsumesVarsTrait, DEFAULT_NUM_SLOTS_USED};
use super::shared::{ListEndOp, StatementOp, VariableOp};
use super::update::{BindingExpression, UpdateOp};

/// Single or multiple [`SecurityContext`] values attached to an IR binding (`SecurityContext | SecurityContext[]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SecurityContextValue {
    Single(SecurityContext),
    Many(Vec<SecurityContext>),
}

impl SecurityContextValue {
    pub fn as_slice(&self) -> &[SecurityContext] {
        match self {
            Self::Single(ctx) => std::slice::from_ref(ctx),
            Self::Many(ctxs) => ctxs.as_slice(),
        }
    }
}

impl From<SecurityContext> for SecurityContextValue {
    fn from(value: SecurityContext) -> Self {
        Self::Single(value)
    }
}

impl From<Vec<SecurityContext>> for SecurityContextValue {
    fn from(value: Vec<SecurityContext>) -> Self {
        Self::Many(value)
    }
}

/// Representation of a local reference (`#ref="target"`) on an element or template.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LocalRef {
    pub name: String,
    pub target: String,
}

impl LocalRef {
    pub fn new(name: impl Into<String>, target: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            target: target.into(),
        }
    }
}

/// Local references on an element/container/template op (`LocalRef[] | ConstIndex | null` in TS).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocalRefs {
    Refs(Vec<LocalRef>),
    ConstIndex(ConstIndex),
    None,
}

impl Default for LocalRefs {
    fn default() -> Self {
        Self::Refs(Vec::new())
    }
}

impl LocalRefs {
    pub fn as_refs(&self) -> Option<&[LocalRef]> {
        match self {
            Self::Refs(refs) => Some(refs),
            _ => None,
        }
    }

    pub fn as_refs_mut(&mut self) -> Option<&mut Vec<LocalRef>> {
        match self {
            Self::Refs(refs) => Some(refs),
            _ => None,
        }
    }

    pub fn as_const_index(&self) -> Option<ConstIndex> {
        match self {
            Self::ConstIndex(idx) => Some(*idx),
            _ => None,
        }
    }
}

/// i18n placeholder metadata attached to template/conditional/boundary creation ops.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TemplateI18nPlaceholder {
    Tag(i18n::TagPlaceholder),
    Block(i18n::BlockPlaceholder),
}

impl From<i18n::TagPlaceholder> for TemplateI18nPlaceholder {
    fn from(v: i18n::TagPlaceholder) -> Self {
        Self::Tag(v)
    }
}

impl From<i18n::BlockPlaceholder> for TemplateI18nPlaceholder {
    fn from(v: i18n::BlockPlaceholder) -> Self {
        Self::Block(v)
    }
}

// ============================================================================
// Element / Container / Template Creation Ops
// ============================================================================

/// Logical operation representing the start of an element in the creation IR.
#[derive(Debug, Clone, PartialEq)]
pub struct ElementStartOp {
    pub xref: XrefId,
    pub handle: SlotHandle,
    pub num_slots_used: usize,
    pub tag: Option<String>,
    pub namespace: Namespace,
    pub attributes: Option<ConstIndex>,
    pub local_refs: LocalRefs,
    pub non_bindable: bool,
    pub i18n_placeholder: Option<i18n::TagPlaceholder>,
    pub start_source_span: ParseSourceSpan,
    pub whole_source_span: ParseSourceSpan,
}

impl ConsumesSlotOpTrait for ElementStartOp {
    fn handle(&self) -> &SlotHandle {
        &self.handle
    }
    fn num_slots_used(&self) -> usize {
        self.num_slots_used
    }
    fn xref(&self) -> XrefId {
        self.xref
    }
}

pub fn create_element_start_op(
    tag: impl Into<String>,
    xref: XrefId,
    namespace: Namespace,
    i18n_placeholder: Option<i18n::TagPlaceholder>,
    start_source_span: ParseSourceSpan,
    whole_source_span: ParseSourceSpan,
) -> ElementStartOp {
    ElementStartOp {
        xref,
        handle: SlotHandle::new(),
        num_slots_used: DEFAULT_NUM_SLOTS_USED,
        tag: Some(tag.into()),
        namespace,
        attributes: None,
        local_refs: LocalRefs::Refs(Vec::new()),
        non_bindable: false,
        i18n_placeholder,
        start_source_span,
        whole_source_span,
    }
}

/// Logical operation representing an element with no children in the creation IR.
#[derive(Debug, Clone, PartialEq)]
pub struct ElementOp {
    pub xref: XrefId,
    pub handle: SlotHandle,
    pub num_slots_used: usize,
    pub tag: Option<String>,
    pub namespace: Namespace,
    pub attributes: Option<ConstIndex>,
    pub local_refs: LocalRefs,
    pub non_bindable: bool,
    pub i18n_placeholder: Option<i18n::TagPlaceholder>,
    pub start_source_span: ParseSourceSpan,
    pub whole_source_span: ParseSourceSpan,
}

impl ConsumesSlotOpTrait for ElementOp {
    fn handle(&self) -> &SlotHandle {
        &self.handle
    }
    fn num_slots_used(&self) -> usize {
        self.num_slots_used
    }
    fn xref(&self) -> XrefId {
        self.xref
    }
}

/// Logical operation representing the end of an element structure in the creation IR.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElementEndOp {
    pub xref: XrefId,
    pub source_span: Option<ParseSourceSpan>,
}

pub fn create_element_end_op(xref: XrefId, source_span: Option<ParseSourceSpan>) -> ElementEndOp {
    ElementEndOp { xref, source_span }
}

/// Logical operation representing the start of an `ng-container` in the creation IR.
#[derive(Debug, Clone, PartialEq)]
pub struct ContainerStartOp {
    pub xref: XrefId,
    pub handle: SlotHandle,
    pub num_slots_used: usize,
    pub attributes: Option<ConstIndex>,
    pub local_refs: LocalRefs,
    pub non_bindable: bool,
    pub start_source_span: ParseSourceSpan,
    pub whole_source_span: ParseSourceSpan,
}

impl ConsumesSlotOpTrait for ContainerStartOp {
    fn handle(&self) -> &SlotHandle {
        &self.handle
    }
    fn num_slots_used(&self) -> usize {
        self.num_slots_used
    }
    fn xref(&self) -> XrefId {
        self.xref
    }
}

/// Logical operation representing an empty `ng-container` in the creation IR.
#[derive(Debug, Clone, PartialEq)]
pub struct ContainerOp {
    pub xref: XrefId,
    pub handle: SlotHandle,
    pub num_slots_used: usize,
    pub attributes: Option<ConstIndex>,
    pub local_refs: LocalRefs,
    pub non_bindable: bool,
    pub start_source_span: ParseSourceSpan,
    pub whole_source_span: ParseSourceSpan,
}

impl ConsumesSlotOpTrait for ContainerOp {
    fn handle(&self) -> &SlotHandle {
        &self.handle
    }
    fn num_slots_used(&self) -> usize {
        self.num_slots_used
    }
    fn xref(&self) -> XrefId {
        self.xref
    }
}

/// Logical operation representing the end of an `ng-container` in the creation IR.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerEndOp {
    pub xref: XrefId,
    pub source_span: ParseSourceSpan,
}

/// Logical operation representing a foreign component in the creation IR.
#[derive(Debug, Clone, PartialEq)]
pub struct ForeignComponentOp {
    pub xref: XrefId,
    pub handle: SlotHandle,
    pub num_slots_used: usize,
    pub const_index: ConstIndex,
    pub props: IndexMap<String, o::Expression>,
    pub source_span: Option<ParseSourceSpan>,
}

impl ConsumesSlotOpTrait for ForeignComponentOp {
    fn handle(&self) -> &SlotHandle {
        &self.handle
    }
    fn num_slots_used(&self) -> usize {
        self.num_slots_used
    }
    fn xref(&self) -> XrefId {
        self.xref
    }
}

pub fn create_foreign_component_op(
    xref: XrefId,
    const_index: ConstIndex,
    props: IndexMap<String, o::Expression>,
    source_span: Option<ParseSourceSpan>,
) -> ForeignComponentOp {
    ForeignComponentOp {
        xref,
        handle: SlotHandle::new(),
        num_slots_used: DEFAULT_NUM_SLOTS_USED,
        const_index,
        props,
        source_span,
    }
}

/// Logical operation representing a projected `@content` block for a foreign component.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentOp {
    pub target: XrefId,
    pub property_name: String,
    pub view: XrefId,
    pub start_source_span: ParseSourceSpan,
    pub source_span: ParseSourceSpan,
}

pub fn create_content_op(
    target: XrefId,
    view: XrefId,
    property_name: impl Into<String>,
    start_source_span: ParseSourceSpan,
    source_span: ParseSourceSpan,
) -> ContentOp {
    ContentOp {
        target,
        property_name: property_name.into(),
        view,
        start_source_span,
        source_span,
    }
}

/// Logical operation representing an embedded view declaration in the creation IR.
#[derive(Debug, Clone, PartialEq)]
pub struct TemplateOp {
    pub xref: XrefId,
    pub handle: SlotHandle,
    pub num_slots_used: usize,
    pub template_kind: TemplateKind,
    pub tag: Option<String>,
    pub function_name_suffix: String,
    pub decls: Option<usize>,
    pub vars: Option<usize>,
    pub attributes: Option<ConstIndex>,
    pub local_refs: LocalRefs,
    pub non_bindable: bool,
    pub namespace: Namespace,
    pub i18n_placeholder: Option<TemplateI18nPlaceholder>,
    pub start_source_span: ParseSourceSpan,
    pub whole_source_span: ParseSourceSpan,
}

impl ConsumesSlotOpTrait for TemplateOp {
    fn handle(&self) -> &SlotHandle {
        &self.handle
    }
    fn num_slots_used(&self) -> usize {
        self.num_slots_used
    }
    fn xref(&self) -> XrefId {
        self.xref
    }
}

#[allow(clippy::too_many_arguments)]
pub fn create_template_op(
    xref: XrefId,
    template_kind: TemplateKind,
    tag: Option<String>,
    function_name_suffix: impl Into<String>,
    namespace: Namespace,
    i18n_placeholder: Option<TemplateI18nPlaceholder>,
    start_source_span: ParseSourceSpan,
    whole_source_span: ParseSourceSpan,
) -> TemplateOp {
    TemplateOp {
        xref,
        handle: SlotHandle::new(),
        num_slots_used: DEFAULT_NUM_SLOTS_USED,
        template_kind,
        tag,
        function_name_suffix: function_name_suffix.into(),
        decls: None,
        vars: None,
        attributes: None,
        local_refs: LocalRefs::Refs(Vec::new()),
        non_bindable: false,
        namespace,
        i18n_placeholder,
        start_source_span,
        whole_source_span,
    }
}

/// Creation op for the primary branch of a conditional (`@if` or `@switch`).
#[derive(Debug, Clone, PartialEq)]
pub struct ConditionalCreateOp {
    pub xref: XrefId,
    pub handle: SlotHandle,
    pub num_slots_used: usize,
    pub template_kind: TemplateKind,
    pub tag: Option<String>,
    pub function_name_suffix: String,
    pub decls: Option<usize>,
    pub vars: Option<usize>,
    pub attributes: Option<ConstIndex>,
    pub local_refs: LocalRefs,
    pub non_bindable: bool,
    pub namespace: Namespace,
    pub i18n_placeholder: Option<TemplateI18nPlaceholder>,
    pub start_source_span: ParseSourceSpan,
    pub whole_source_span: ParseSourceSpan,
}

impl ConsumesSlotOpTrait for ConditionalCreateOp {
    fn handle(&self) -> &SlotHandle {
        &self.handle
    }
    fn num_slots_used(&self) -> usize {
        self.num_slots_used
    }
    fn xref(&self) -> XrefId {
        self.xref
    }
}

#[allow(clippy::too_many_arguments)]
pub fn create_conditional_create_op(
    xref: XrefId,
    template_kind: TemplateKind,
    tag: Option<String>,
    function_name_suffix: impl Into<String>,
    namespace: Namespace,
    i18n_placeholder: Option<TemplateI18nPlaceholder>,
    start_source_span: ParseSourceSpan,
    whole_source_span: ParseSourceSpan,
) -> ConditionalCreateOp {
    ConditionalCreateOp {
        xref,
        handle: SlotHandle::new(),
        num_slots_used: DEFAULT_NUM_SLOTS_USED,
        template_kind,
        tag,
        function_name_suffix: function_name_suffix.into(),
        decls: None,
        vars: None,
        attributes: None,
        local_refs: LocalRefs::Refs(Vec::new()),
        non_bindable: false,
        namespace,
        i18n_placeholder,
        start_source_span,
        whole_source_span,
    }
}

/// Creation op for a subsequent branch (`@else`, `@else if`, `@case`, `@default`) of a conditional.
#[derive(Debug, Clone, PartialEq)]
pub struct ConditionalBranchCreateOp {
    pub xref: XrefId,
    pub handle: SlotHandle,
    pub num_slots_used: usize,
    pub template_kind: TemplateKind,
    pub tag: Option<String>,
    pub function_name_suffix: String,
    pub decls: Option<usize>,
    pub vars: Option<usize>,
    pub attributes: Option<ConstIndex>,
    pub local_refs: LocalRefs,
    pub non_bindable: bool,
    pub namespace: Namespace,
    pub i18n_placeholder: Option<TemplateI18nPlaceholder>,
    pub start_source_span: ParseSourceSpan,
    pub whole_source_span: ParseSourceSpan,
}

impl ConsumesSlotOpTrait for ConditionalBranchCreateOp {
    fn handle(&self) -> &SlotHandle {
        &self.handle
    }
    fn num_slots_used(&self) -> usize {
        self.num_slots_used
    }
    fn xref(&self) -> XrefId {
        self.xref
    }
}

#[allow(clippy::too_many_arguments)]
pub fn create_conditional_branch_create_op(
    xref: XrefId,
    template_kind: TemplateKind,
    tag: Option<String>,
    function_name_suffix: impl Into<String>,
    namespace: Namespace,
    i18n_placeholder: Option<TemplateI18nPlaceholder>,
    start_source_span: ParseSourceSpan,
    whole_source_span: ParseSourceSpan,
) -> ConditionalBranchCreateOp {
    ConditionalBranchCreateOp {
        xref,
        handle: SlotHandle::new(),
        num_slots_used: DEFAULT_NUM_SLOTS_USED,
        template_kind,
        tag,
        function_name_suffix: function_name_suffix.into(),
        decls: None,
        vars: None,
        attributes: None,
        local_refs: LocalRefs::Refs(Vec::new()),
        non_bindable: false,
        namespace,
        i18n_placeholder,
        start_source_span,
        whole_source_span,
    }
}

/// Creation op for an `@boundary` block.
#[derive(Debug, Clone, PartialEq)]
pub struct BoundaryCreateOp {
    pub xref: XrefId,
    pub handle: SlotHandle,
    pub num_slots_used: usize,
    pub template_kind: TemplateKind,
    pub tag: Option<String>,
    pub function_name_suffix: String,
    pub decls: Option<usize>,
    pub vars: Option<usize>,
    pub attributes: Option<ConstIndex>,
    pub local_refs: LocalRefs,
    pub non_bindable: bool,
    pub namespace: Namespace,
    pub i18n_placeholder: Option<TemplateI18nPlaceholder>,
    pub start_source_span: ParseSourceSpan,
    pub whole_source_span: ParseSourceSpan,
}

impl ConsumesSlotOpTrait for BoundaryCreateOp {
    fn handle(&self) -> &SlotHandle {
        &self.handle
    }
    fn num_slots_used(&self) -> usize {
        self.num_slots_used
    }
    fn xref(&self) -> XrefId {
        self.xref
    }
}

#[allow(clippy::too_many_arguments)]
pub fn create_boundary_create_op(
    xref: XrefId,
    template_kind: TemplateKind,
    tag: Option<String>,
    function_name_suffix: impl Into<String>,
    namespace: Namespace,
    i18n_placeholder: Option<TemplateI18nPlaceholder>,
    start_source_span: ParseSourceSpan,
    whole_source_span: ParseSourceSpan,
) -> BoundaryCreateOp {
    BoundaryCreateOp {
        xref,
        handle: SlotHandle::new(),
        num_slots_used: DEFAULT_NUM_SLOTS_USED,
        template_kind,
        tag,
        function_name_suffix: function_name_suffix.into(),
        decls: None,
        vars: None,
        attributes: None,
        local_refs: LocalRefs::Refs(Vec::new()),
        non_bindable: false,
        namespace,
        i18n_placeholder,
        start_source_span,
        whole_source_span,
    }
}

/// Creation op for an `@error` branch inside an `@boundary` block.
#[derive(Debug, Clone, PartialEq)]
pub struct BoundaryErrorCreateOp {
    pub xref: XrefId,
    pub handle: SlotHandle,
    pub num_slots_used: usize,
    pub template_kind: TemplateKind,
    pub decls: Option<usize>,
    pub vars: Option<usize>,
    pub function_name_suffix: String,
    pub i18n_placeholder: Option<TemplateI18nPlaceholder>,
    pub boundary_xref: XrefId,
    pub context_variables: Vec<t::Variable>,
    pub start_source_span: ParseSourceSpan,
    pub whole_source_span: ParseSourceSpan,
}

impl ConsumesSlotOpTrait for BoundaryErrorCreateOp {
    fn handle(&self) -> &SlotHandle {
        &self.handle
    }
    fn num_slots_used(&self) -> usize {
        self.num_slots_used
    }
    fn xref(&self) -> XrefId {
        self.xref
    }
}

#[allow(clippy::too_many_arguments)]
pub fn create_boundary_error_create_op(
    xref: XrefId,
    template_kind: TemplateKind,
    function_name_suffix: impl Into<String>,
    i18n_placeholder: Option<TemplateI18nPlaceholder>,
    start_source_span: ParseSourceSpan,
    whole_source_span: ParseSourceSpan,
    boundary_xref: XrefId,
    context_variables: Vec<t::Variable>,
) -> BoundaryErrorCreateOp {
    BoundaryErrorCreateOp {
        xref,
        handle: SlotHandle::new(),
        num_slots_used: DEFAULT_NUM_SLOTS_USED,
        template_kind,
        decls: None,
        vars: None,
        function_name_suffix: function_name_suffix.into(),
        i18n_placeholder,
        boundary_xref,
        context_variables,
        start_source_span,
        whole_source_span,
    }
}

/// Context variable names declared by a `@for` repeater block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepeaterVarNames {
    pub dollar_index: IndexSet<String>,
    pub dollar_implicit: String,
}

/// Creation op for a `@for` repeater loop.
#[derive(Debug, Clone, PartialEq)]
pub struct RepeaterCreateOp {
    pub xref: XrefId,
    pub handle: SlotHandle,
    pub num_slots_used: usize,
    pub empty_view: Option<XrefId>,
    pub track: o::Expression,
    pub track_by_ops: Option<OpList<UpdateOp>>,
    pub track_by_fn: Option<o::Expression>,
    pub var_names: RepeaterVarNames,
    pub uses_component_instance: bool,
    pub function_name_suffix: String,
    pub tag: Option<String>,
    pub empty_tag: Option<String>,
    pub attributes: Option<ConstIndex>,
    pub empty_attributes: Option<ConstIndex>,
    pub local_refs: LocalRefs,
    pub non_bindable: bool,
    pub namespace: Namespace,
    pub decls: Option<usize>,
    pub vars: Option<usize>,
    pub i18n_placeholder: Option<i18n::BlockPlaceholder>,
    pub empty_i18n_placeholder: Option<i18n::BlockPlaceholder>,
    pub start_source_span: ParseSourceSpan,
    pub whole_source_span: ParseSourceSpan,
}

impl ConsumesSlotOpTrait for RepeaterCreateOp {
    fn handle(&self) -> &SlotHandle {
        &self.handle
    }
    fn num_slots_used(&self) -> usize {
        self.num_slots_used
    }
    fn xref(&self) -> XrefId {
        self.xref
    }
}

impl ConsumesVarsTrait for RepeaterCreateOp {}

#[allow(clippy::too_many_arguments)]
pub fn create_repeater_create_op(
    primary_view: XrefId,
    empty_view: Option<XrefId>,
    tag: Option<String>,
    track: o::Expression,
    var_names: RepeaterVarNames,
    empty_tag: Option<String>,
    i18n_placeholder: Option<i18n::BlockPlaceholder>,
    empty_i18n_placeholder: Option<i18n::BlockPlaceholder>,
    start_source_span: ParseSourceSpan,
    whole_source_span: ParseSourceSpan,
) -> RepeaterCreateOp {
    let num_slots_used = if empty_view.is_none() { 2 } else { 3 };
    RepeaterCreateOp {
        xref: primary_view,
        handle: SlotHandle::new(),
        num_slots_used,
        empty_view,
        track,
        track_by_ops: None,
        track_by_fn: None,
        var_names,
        uses_component_instance: false,
        function_name_suffix: "For".to_string(),
        tag,
        empty_tag,
        attributes: None,
        empty_attributes: None,
        local_refs: LocalRefs::Refs(Vec::new()),
        non_bindable: false,
        namespace: Namespace::HTML,
        decls: None,
        vars: None,
        i18n_placeholder,
        empty_i18n_placeholder,
        start_source_span,
        whole_source_span,
    }
}

// ============================================================================
// Bindings Control, Text, Animations, Listeners, Pipes, Namespaces, Projection
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisableBindingsOp {
    pub xref: XrefId,
}

pub const fn create_disable_bindings_op(xref: XrefId) -> DisableBindingsOp {
    DisableBindingsOp { xref }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnableBindingsOp {
    pub xref: XrefId,
}

pub const fn create_enable_bindings_op(xref: XrefId) -> EnableBindingsOp {
    EnableBindingsOp { xref }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextOp {
    pub xref: XrefId,
    pub handle: SlotHandle,
    pub num_slots_used: usize,
    pub initial_value: String,
    pub icu_placeholder: Option<String>,
    pub source_span: Option<ParseSourceSpan>,
}

impl ConsumesSlotOpTrait for TextOp {
    fn handle(&self) -> &SlotHandle {
        &self.handle
    }
    fn num_slots_used(&self) -> usize {
        self.num_slots_used
    }
    fn xref(&self) -> XrefId {
        self.xref
    }
}

pub fn create_text_op(
    xref: XrefId,
    initial_value: impl Into<String>,
    icu_placeholder: Option<String>,
    source_span: Option<ParseSourceSpan>,
) -> TextOp {
    TextOp {
        xref,
        handle: SlotHandle::new(),
        num_slots_used: DEFAULT_NUM_SLOTS_USED,
        initial_value: initial_value.into(),
        icu_placeholder,
        source_span,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnimationStringOp {
    pub name: String,
    pub target: XrefId,
    pub animation_kind: AnimationKind,
    pub expression: BindingExpression,
    pub i18n_message: Option<XrefId>,
    pub security_context: SecurityContextValue,
    pub sanitizer: Option<o::Expression>,
    pub source_span: ParseSourceSpan,
}

pub fn create_animation_string_op(
    name: impl Into<String>,
    target: XrefId,
    animation_kind: AnimationKind,
    expression: impl Into<BindingExpression>,
    security_context: impl Into<SecurityContextValue>,
    source_span: ParseSourceSpan,
) -> AnimationStringOp {
    AnimationStringOp {
        name: name.into(),
        target,
        animation_kind,
        expression: expression.into(),
        i18n_message: None,
        security_context: security_context.into(),
        sanitizer: None,
        source_span,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnimationOp {
    pub name: String,
    pub target: XrefId,
    pub animation_kind: AnimationKind,
    pub handler_ops: OpList<UpdateOp>,
    pub handler_fn_name: Option<String>,
    pub i18n_message: Option<XrefId>,
    pub security_context: SecurityContextValue,
    pub sanitizer: Option<o::Expression>,
    pub source_span: ParseSourceSpan,
}

pub fn create_animation_op(
    name: impl Into<String>,
    target: XrefId,
    animation_kind: AnimationKind,
    callback_ops: Vec<UpdateOp>,
    security_context: impl Into<SecurityContextValue>,
    source_span: ParseSourceSpan,
) -> AnimationOp {
    let mut handler_ops = OpList::new();
    handler_ops.push_all(callback_ops);
    AnimationOp {
        name: name.into(),
        target,
        animation_kind,
        handler_ops,
        handler_fn_name: None,
        i18n_message: None,
        security_context: security_context.into(),
        sanitizer: None,
        source_span,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ListenerOp {
    pub target: XrefId,
    pub target_slot: SlotHandle,
    pub host_listener: bool,
    pub name: String,
    pub tag: Option<String>,
    pub handler_ops: OpList<UpdateOp>,
    pub handler_fn_name: Option<String>,
    pub consumes_dollar_event: bool,
    pub is_legacy_animation_listener: bool,
    pub legacy_animation_phase: Option<String>,
    pub event_target: Option<String>,
    pub source_span: ParseSourceSpan,
}

#[allow(clippy::too_many_arguments)]
pub fn create_listener_op(
    target: XrefId,
    target_slot: SlotHandle,
    name: impl Into<String>,
    tag: Option<String>,
    handler_ops_vec: Vec<UpdateOp>,
    legacy_animation_phase: Option<String>,
    event_target: Option<String>,
    host_listener: bool,
    source_span: ParseSourceSpan,
) -> ListenerOp {
    let mut handler_ops = OpList::new();
    handler_ops.push_all(handler_ops_vec);
    let is_legacy_animation_listener = legacy_animation_phase.is_some();
    ListenerOp {
        target,
        target_slot,
        host_listener,
        name: name.into(),
        tag,
        handler_ops,
        handler_fn_name: None,
        consumes_dollar_event: false,
        is_legacy_animation_listener,
        legacy_animation_phase,
        event_target,
        source_span,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnimationListenerOp {
    pub target: XrefId,
    pub target_slot: SlotHandle,
    pub host_listener: bool,
    pub name: String,
    pub animation_kind: AnimationKind,
    pub tag: Option<String>,
    pub handler_ops: OpList<UpdateOp>,
    pub handler_fn_name: Option<String>,
    pub consumes_dollar_event: bool,
    pub event_target: Option<String>,
    pub source_span: ParseSourceSpan,
}

#[allow(clippy::too_many_arguments)]
pub fn create_animation_listener_op(
    target: XrefId,
    target_slot: SlotHandle,
    name: impl Into<String>,
    tag: Option<String>,
    handler_ops_vec: Vec<UpdateOp>,
    animation_kind: AnimationKind,
    event_target: Option<String>,
    host_listener: bool,
    source_span: ParseSourceSpan,
) -> AnimationListenerOp {
    let mut handler_ops = OpList::new();
    handler_ops.push_all(handler_ops_vec);
    AnimationListenerOp {
        target,
        target_slot,
        host_listener,
        name: name.into(),
        animation_kind,
        tag,
        handler_ops,
        handler_fn_name: None,
        consumes_dollar_event: false,
        event_target,
        source_span,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TwoWayListenerOp {
    pub target: XrefId,
    pub target_slot: SlotHandle,
    pub name: String,
    pub tag: Option<String>,
    pub handler_ops: OpList<UpdateOp>,
    pub handler_fn_name: Option<String>,
    pub source_span: ParseSourceSpan,
}

pub fn create_two_way_listener_op(
    target: XrefId,
    target_slot: SlotHandle,
    name: impl Into<String>,
    tag: Option<String>,
    handler_ops_vec: Vec<UpdateOp>,
    source_span: ParseSourceSpan,
) -> TwoWayListenerOp {
    let mut handler_ops = OpList::new();
    handler_ops.push_all(handler_ops_vec);
    TwoWayListenerOp {
        target,
        target_slot,
        name: name.into(),
        tag,
        handler_ops,
        handler_fn_name: None,
        source_span,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PipeOp {
    pub xref: XrefId,
    pub handle: SlotHandle,
    pub num_slots_used: usize,
    pub name: String,
}

impl ConsumesSlotOpTrait for PipeOp {
    fn handle(&self) -> &SlotHandle {
        &self.handle
    }
    fn num_slots_used(&self) -> usize {
        self.num_slots_used
    }
    fn xref(&self) -> XrefId {
        self.xref
    }
}

pub fn create_pipe_op(xref: XrefId, slot: SlotHandle, name: impl Into<String>) -> PipeOp {
    PipeOp {
        xref,
        handle: slot,
        num_slots_used: DEFAULT_NUM_SLOTS_USED,
        name: name.into(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NamespaceOp {
    pub active: Namespace,
}

pub const fn create_namespace_op(namespace: Namespace) -> NamespaceOp {
    NamespaceOp { active: namespace }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProjectionDefOp {
    pub def: Option<o::Expression>,
}

pub const fn create_projection_def_op(def: Option<o::Expression>) -> ProjectionDefOp {
    ProjectionDefOp { def }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnableIncrementalHydrationRuntimeOp {
    pub source_span: Option<ParseSourceSpan>,
}

pub const fn create_enable_incremental_hydration_runtime_op(
    source_span: Option<ParseSourceSpan>,
) -> EnableIncrementalHydrationRuntimeOp {
    EnableIncrementalHydrationRuntimeOp { source_span }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProjectionOp {
    pub xref: XrefId,
    pub handle: SlotHandle,
    pub num_slots_used: usize,
    pub projection_slot_index: usize,
    pub attributes: Option<o::Expression>,
    pub local_refs: Vec<String>,
    pub selector: String,
    pub i18n_placeholder: Option<i18n::TagPlaceholder>,
    pub source_span: ParseSourceSpan,
    pub fallback_view: Option<XrefId>,
    pub fallback_view_i18n_placeholder: Option<i18n::BlockPlaceholder>,
}

impl ConsumesSlotOpTrait for ProjectionOp {
    fn handle(&self) -> &SlotHandle {
        &self.handle
    }
    fn num_slots_used(&self) -> usize {
        self.num_slots_used
    }
    fn xref(&self) -> XrefId {
        self.xref
    }
}

pub fn create_projection_op(
    xref: XrefId,
    selector: impl Into<String>,
    i18n_placeholder: Option<i18n::TagPlaceholder>,
    fallback_view: Option<XrefId>,
    source_span: ParseSourceSpan,
) -> ProjectionOp {
    let num_slots_used = if fallback_view.is_none() { 1 } else { 2 };
    ProjectionOp {
        xref,
        handle: SlotHandle::new(),
        num_slots_used,
        projection_slot_index: 0,
        attributes: None,
        local_refs: Vec::new(),
        selector: selector.into(),
        i18n_placeholder,
        source_span,
        fallback_view,
        fallback_view_i18n_placeholder: None,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExtractedAttributeOp {
    pub target: XrefId,
    pub binding_kind: BindingKind,
    pub namespace: Option<String>,
    pub name: String,
    pub expression: Option<o::Expression>,
    pub i18n_context: Option<XrefId>,
    pub security_context: SecurityContextValue,
    pub trusted_value_fn: Option<o::Expression>,
    pub i18n_message: Option<i18n::Message>,
}

#[allow(clippy::too_many_arguments)]
pub fn create_extracted_attribute_op(
    target: XrefId,
    binding_kind: BindingKind,
    namespace: Option<String>,
    name: impl Into<String>,
    expression: Option<o::Expression>,
    i18n_context: Option<XrefId>,
    i18n_message: Option<i18n::Message>,
    security_context: impl Into<SecurityContextValue>,
) -> ExtractedAttributeOp {
    ExtractedAttributeOp {
        target,
        binding_kind,
        namespace,
        name: name.into(),
        expression,
        i18n_context,
        security_context: security_context.into(),
        trusted_value_fn: None,
        i18n_message,
    }
}

// ============================================================================
// Defer, @let, i18n, SourceLocation, ControlCreate
// ============================================================================

#[derive(Debug, Clone, PartialEq)]
pub struct DeferOp {
    pub xref: XrefId,
    pub handle: SlotHandle,
    pub num_slots_used: usize,
    pub main_view: XrefId,
    pub main_slot: SlotHandle,
    pub loading_view: Option<XrefId>,
    pub loading_slot: Option<SlotHandle>,
    pub placeholder_view: Option<XrefId>,
    pub placeholder_slot: Option<SlotHandle>,
    pub error_view: Option<XrefId>,
    pub error_slot: Option<SlotHandle>,
    pub placeholder_minimum_time: Option<f64>,
    pub loading_minimum_time: Option<f64>,
    pub loading_after_time: Option<f64>,
    pub placeholder_config: Option<o::Expression>,
    pub loading_config: Option<o::Expression>,
    pub own_resolver_fn: Option<o::Expression>,
    pub resolver_fn: Option<o::Expression>,
    pub flags: Option<TDeferDetailsFlags>,
    pub source_span: ParseSourceSpan,
}

impl ConsumesSlotOpTrait for DeferOp {
    fn handle(&self) -> &SlotHandle {
        &self.handle
    }
    fn num_slots_used(&self) -> usize {
        self.num_slots_used
    }
    fn xref(&self) -> XrefId {
        self.xref
    }
}

pub fn create_defer_op(
    xref: XrefId,
    main: XrefId,
    main_slot: SlotHandle,
    own_resolver_fn: Option<o::Expression>,
    resolver_fn: Option<o::Expression>,
    source_span: ParseSourceSpan,
) -> DeferOp {
    DeferOp {
        xref,
        handle: SlotHandle::new(),
        num_slots_used: 2,
        main_view: main,
        main_slot,
        loading_view: None,
        loading_slot: None,
        placeholder_view: None,
        placeholder_slot: None,
        error_view: None,
        error_slot: None,
        placeholder_minimum_time: None,
        loading_minimum_time: None,
        loading_after_time: None,
        placeholder_config: None,
        loading_config: None,
        own_resolver_fn,
        resolver_fn,
        flags: None,
        source_span,
    }
}

/// Shared target resolution fields for `hover`, `interaction`, and `viewport` defer triggers.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DeferTriggerTarget {
    pub target_name: Option<String>,
    pub target_xref: Option<XrefId>,
    pub target_slot: Option<SlotHandle>,
    pub target_view: Option<XrefId>,
    pub target_slot_view_steps: Option<isize>,
}

impl DeferTriggerTarget {
    pub fn from_reference(target_name: Option<String>) -> Self {
        Self {
            target_name,
            target_xref: None,
            target_slot: None,
            target_view: None,
            target_slot_view_steps: None,
        }
    }
}

/// Declarative `@defer` trigger representation in IR.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum DeferTrigger {
    Idle {
        timeout: Option<f64>,
    },
    Immediate,
    Never,
    Timer {
        delay: f64,
    },
    Hover {
        target: DeferTriggerTarget,
    },
    Interaction {
        target: DeferTriggerTarget,
    },
    Viewport {
        target: DeferTriggerTarget,
        options: Option<o::Expression>,
    },
}

impl DeferTrigger {
    pub const fn kind(&self) -> DeferTriggerKind {
        match self {
            Self::Idle { .. } => DeferTriggerKind::Idle,
            Self::Immediate => DeferTriggerKind::Immediate,
            Self::Never => DeferTriggerKind::Never,
            Self::Timer { .. } => DeferTriggerKind::Timer,
            Self::Hover { .. } => DeferTriggerKind::Hover,
            Self::Interaction { .. } => DeferTriggerKind::Interaction,
            Self::Viewport { .. } => DeferTriggerKind::Viewport,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DeferOnOp {
    pub defer: XrefId,
    pub trigger: DeferTrigger,
    pub modifier: DeferOpModifierKind,
    pub source_span: Option<ParseSourceSpan>,
}

pub fn create_defer_on_op(
    defer: XrefId,
    trigger: DeferTrigger,
    modifier: DeferOpModifierKind,
    source_span: Option<ParseSourceSpan>,
) -> DeferOnOp {
    DeferOnOp {
        defer,
        trigger,
        modifier,
        source_span,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclareLetOp {
    pub xref: XrefId,
    pub handle: SlotHandle,
    pub num_slots_used: usize,
    pub declared_name: String,
    pub source_span: ParseSourceSpan,
}

impl ConsumesSlotOpTrait for DeclareLetOp {
    fn handle(&self) -> &SlotHandle {
        &self.handle
    }
    fn num_slots_used(&self) -> usize {
        self.num_slots_used
    }
    fn xref(&self) -> XrefId {
        self.xref
    }
}

pub fn create_declare_let_op(
    xref: XrefId,
    declared_name: impl Into<String>,
    source_span: ParseSourceSpan,
) -> DeclareLetOp {
    DeclareLetOp {
        xref,
        handle: SlotHandle::new(),
        num_slots_used: DEFAULT_NUM_SLOTS_USED,
        declared_name: declared_name.into(),
        source_span,
    }
}

/// Value payload inside an [`I18nParamValue`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum I18nParamValueContent {
    String(String),
    Slot(usize),
    Compound { element: usize, template: usize },
}

/// Single entry in an i18n parameter map.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct I18nParamValue {
    pub value: I18nParamValueContent,
    pub sub_template_index: Option<usize>,
    pub flags: I18nParamValueFlags,
}

#[derive(Debug, Clone, PartialEq)]
pub struct I18nMessageOp {
    pub xref: XrefId,
    pub i18n_context: XrefId,
    pub i18n_block: Option<XrefId>,
    pub message: i18n::Message,
    pub message_placeholder: Option<String>,
    pub needs_postprocessing: bool,
    pub params: IndexMap<String, o::Expression>,
    pub postprocessing_params: IndexMap<String, o::Expression>,
    pub sub_messages: Vec<XrefId>,
    pub requires_extraction: Option<bool>,
}

#[allow(clippy::too_many_arguments)]
pub fn create_i18n_message_op(
    xref: XrefId,
    i18n_context: XrefId,
    i18n_block: Option<XrefId>,
    message: i18n::Message,
    message_placeholder: Option<String>,
    params: IndexMap<String, o::Expression>,
    postprocessing_params: IndexMap<String, o::Expression>,
    needs_postprocessing: bool,
) -> I18nMessageOp {
    I18nMessageOp {
        xref,
        i18n_context,
        i18n_block,
        message,
        message_placeholder,
        needs_postprocessing,
        params,
        postprocessing_params,
        sub_messages: Vec::new(),
        requires_extraction: None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct I18nOp {
    pub xref: XrefId,
    pub handle: SlotHandle,
    pub num_slots_used: usize,
    pub root: XrefId,
    pub message: i18n::Message,
    pub message_index: Option<ConstIndex>,
    pub sub_template_index: Option<usize>,
    pub context: Option<XrefId>,
    pub source_span: Option<ParseSourceSpan>,
}

impl ConsumesSlotOpTrait for I18nOp {
    fn handle(&self) -> &SlotHandle {
        &self.handle
    }
    fn num_slots_used(&self) -> usize {
        self.num_slots_used
    }
    fn xref(&self) -> XrefId {
        self.xref
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct I18nStartOp {
    pub xref: XrefId,
    pub handle: SlotHandle,
    pub num_slots_used: usize,
    pub root: XrefId,
    pub message: i18n::Message,
    pub message_index: Option<ConstIndex>,
    pub sub_template_index: Option<usize>,
    pub context: Option<XrefId>,
    pub source_span: Option<ParseSourceSpan>,
}

impl ConsumesSlotOpTrait for I18nStartOp {
    fn handle(&self) -> &SlotHandle {
        &self.handle
    }
    fn num_slots_used(&self) -> usize {
        self.num_slots_used
    }
    fn xref(&self) -> XrefId {
        self.xref
    }
}

pub fn create_i18n_start_op(
    xref: XrefId,
    message: i18n::Message,
    root: Option<XrefId>,
    source_span: Option<ParseSourceSpan>,
) -> I18nStartOp {
    I18nStartOp {
        xref,
        handle: SlotHandle::new(),
        num_slots_used: DEFAULT_NUM_SLOTS_USED,
        root: root.unwrap_or(xref),
        message,
        message_index: None,
        sub_template_index: None,
        context: None,
        source_span,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct I18nEndOp {
    pub xref: XrefId,
    pub source_span: Option<ParseSourceSpan>,
}

pub fn create_i18n_end_op(xref: XrefId, source_span: Option<ParseSourceSpan>) -> I18nEndOp {
    I18nEndOp { xref, source_span }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IcuStartOp {
    pub xref: XrefId,
    pub message: i18n::Message,
    pub message_placeholder: String,
    pub context: Option<XrefId>,
    pub source_span: Option<ParseSourceSpan>,
}

pub fn create_icu_start_op(
    xref: XrefId,
    message: i18n::Message,
    message_placeholder: impl Into<String>,
    source_span: Option<ParseSourceSpan>,
) -> IcuStartOp {
    IcuStartOp {
        xref,
        message,
        message_placeholder: message_placeholder.into(),
        context: None,
        source_span,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IcuEndOp {
    pub xref: XrefId,
}

pub const fn create_icu_end_op(xref: XrefId) -> IcuEndOp {
    IcuEndOp { xref }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IcuPlaceholderOp {
    pub xref: XrefId,
    pub name: String,
    pub strings: Vec<String>,
    pub expression_placeholders: Vec<I18nParamValue>,
}

pub fn create_icu_placeholder_op(
    xref: XrefId,
    name: impl Into<String>,
    strings: Vec<String>,
) -> IcuPlaceholderOp {
    IcuPlaceholderOp {
        xref,
        name: name.into(),
        strings,
        expression_placeholders: Vec::new(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct I18nContextOp {
    pub context_kind: I18nContextKind,
    pub xref: XrefId,
    pub i18n_block: Option<XrefId>,
    pub message: i18n::Message,
    pub params: IndexMap<String, Vec<I18nParamValue>>,
    pub postprocessing_params: IndexMap<String, Vec<I18nParamValue>>,
    pub source_span: ParseSourceSpan,
}

pub fn create_i18n_context_op(
    context_kind: I18nContextKind,
    xref: XrefId,
    i18n_block: Option<XrefId>,
    message: i18n::Message,
    source_span: ParseSourceSpan,
) -> I18nContextOp {
    assert!(
        i18n_block.is_some() || context_kind == I18nContextKind::Attr,
        "AssertionError: i18nBlock must be provided for non-attribute contexts."
    );
    I18nContextOp {
        context_kind,
        xref,
        i18n_block,
        message,
        params: IndexMap::new(),
        postprocessing_params: IndexMap::new(),
        source_span,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct I18nAttributesOp {
    pub xref: XrefId,
    pub handle: SlotHandle,
    pub num_slots_used: usize,
    pub target: XrefId,
    pub i18n_attributes_config: Option<ConstIndex>,
}

impl ConsumesSlotOpTrait for I18nAttributesOp {
    fn handle(&self) -> &SlotHandle {
        &self.handle
    }
    fn num_slots_used(&self) -> usize {
        self.num_slots_used
    }
    fn xref(&self) -> XrefId {
        self.xref
    }
}

pub fn create_i18n_attributes_op(
    xref: XrefId,
    handle: SlotHandle,
    target: XrefId,
) -> I18nAttributesOp {
    I18nAttributesOp {
        xref,
        handle,
        num_slots_used: DEFAULT_NUM_SLOTS_USED,
        target,
        i18n_attributes_config: None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElementSourceLocation {
    pub target_slot: SlotHandle,
    pub offset: usize,
    pub line: usize,
    pub column: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceLocationOp {
    pub template_path: String,
    pub locations: Vec<ElementSourceLocation>,
}

pub fn create_source_location_op(
    template_path: impl Into<String>,
    locations: Vec<ElementSourceLocation>,
) -> SourceLocationOp {
    SourceLocationOp {
        template_path: template_path.into(),
        locations,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlCreateOp {
    pub source_span: ParseSourceSpan,
}

pub fn create_control_create_op(source_span: ParseSourceSpan) -> ControlCreateOp {
    ControlCreateOp { source_span }
}

// ============================================================================
// CreateOp Union Enum
// ============================================================================

/// An operation usable on the creation side of the IR.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum CreateOp {
    ListEnd(ListEndOp),
    Statement(StatementOp),
    Element(ElementOp),
    ElementStart(ElementStartOp),
    ElementEnd(ElementEndOp),
    ForeignComponent(ForeignComponentOp),
    Container(ContainerOp),
    ContainerStart(ContainerStartOp),
    ContainerEnd(ContainerEndOp),
    Template(TemplateOp),
    EnableBindings(EnableBindingsOp),
    DisableBindings(DisableBindingsOp),
    Text(TextOp),
    Listener(ListenerOp),
    TwoWayListener(TwoWayListenerOp),
    Pipe(PipeOp),
    Variable(VariableOp),
    Namespace(NamespaceOp),
    ProjectionDef(ProjectionDefOp),
    EnableIncrementalHydrationRuntime(EnableIncrementalHydrationRuntimeOp),
    Projection(ProjectionOp),
    Content(ContentOp),
    ExtractedAttribute(ExtractedAttributeOp),
    Defer(DeferOp),
    DeferOn(DeferOnOp),
    ConditionalCreate(ConditionalCreateOp),
    ConditionalBranchCreate(ConditionalBranchCreateOp),
    RepeaterCreate(RepeaterCreateOp),
    I18nMessage(I18nMessageOp),
    I18n(I18nOp),
    I18nStart(I18nStartOp),
    I18nEnd(I18nEndOp),
    IcuStart(IcuStartOp),
    IcuEnd(IcuEndOp),
    IcuPlaceholder(IcuPlaceholderOp),
    I18nContext(I18nContextOp),
    I18nAttributes(I18nAttributesOp),
    DeclareLet(DeclareLetOp),
    AnimationListener(AnimationListenerOp),
    AnimationString(AnimationStringOp),
    Animation(AnimationOp),
    SourceLocation(SourceLocationOp),
    ControlCreate(ControlCreateOp),
    BoundaryCreate(BoundaryCreateOp),
    BoundaryErrorCreate(BoundaryErrorCreateOp),
}

impl Op for CreateOp {
    fn kind(&self) -> OpKind {
        match self {
            Self::ListEnd(_) => OpKind::ListEnd,
            Self::Statement(_) => OpKind::Statement,
            Self::Element(_) => OpKind::Element,
            Self::ElementStart(_) => OpKind::ElementStart,
            Self::ElementEnd(_) => OpKind::ElementEnd,
            Self::ForeignComponent(_) => OpKind::ForeignComponent,
            Self::Container(_) => OpKind::Container,
            Self::ContainerStart(_) => OpKind::ContainerStart,
            Self::ContainerEnd(_) => OpKind::ContainerEnd,
            Self::Template(_) => OpKind::Template,
            Self::EnableBindings(_) => OpKind::EnableBindings,
            Self::DisableBindings(_) => OpKind::DisableBindings,
            Self::Text(_) => OpKind::Text,
            Self::Listener(_) => OpKind::Listener,
            Self::TwoWayListener(_) => OpKind::TwoWayListener,
            Self::Pipe(_) => OpKind::Pipe,
            Self::Variable(_) => OpKind::Variable,
            Self::Namespace(_) => OpKind::Namespace,
            Self::ProjectionDef(_) => OpKind::ProjectionDef,
            Self::EnableIncrementalHydrationRuntime(_) => OpKind::EnableIncrementalHydrationRuntime,
            Self::Projection(_) => OpKind::Projection,
            Self::Content(_) => OpKind::Content,
            Self::ExtractedAttribute(_) => OpKind::ExtractedAttribute,
            Self::Defer(_) => OpKind::Defer,
            Self::DeferOn(_) => OpKind::DeferOn,
            Self::ConditionalCreate(_) => OpKind::ConditionalCreate,
            Self::ConditionalBranchCreate(_) => OpKind::ConditionalBranchCreate,
            Self::RepeaterCreate(_) => OpKind::RepeaterCreate,
            Self::I18nMessage(_) => OpKind::I18nMessage,
            Self::I18n(_) => OpKind::I18n,
            Self::I18nStart(_) => OpKind::I18nStart,
            Self::I18nEnd(_) => OpKind::I18nEnd,
            Self::IcuStart(_) => OpKind::IcuStart,
            Self::IcuEnd(_) => OpKind::IcuEnd,
            Self::IcuPlaceholder(_) => OpKind::IcuPlaceholder,
            Self::I18nContext(_) => OpKind::I18nContext,
            Self::I18nAttributes(_) => OpKind::I18nAttributes,
            Self::DeclareLet(_) => OpKind::DeclareLet,
            Self::AnimationListener(_) => OpKind::AnimationListener,
            Self::AnimationString(_) => OpKind::AnimationString,
            Self::Animation(_) => OpKind::Animation,
            Self::SourceLocation(_) => OpKind::SourceLocation,
            Self::ControlCreate(_) => OpKind::ControlCreate,
            Self::BoundaryCreate(_) => OpKind::BoundaryCreate,
            Self::BoundaryErrorCreate(_) => OpKind::BoundaryErrorCreate,
        }
    }
}

impl CreateOp {
    /// Returns a [`ConsumesSlotOpTrait`] trait object if this operation consumes one or more slots.
    pub fn as_consumes_slot(&self) -> Option<&dyn ConsumesSlotOpTrait> {
        match self {
            Self::Element(op) => Some(op),
            Self::ElementStart(op) => Some(op),
            Self::ForeignComponent(op) => Some(op),
            Self::Container(op) => Some(op),
            Self::ContainerStart(op) => Some(op),
            Self::Template(op) => Some(op),
            Self::Text(op) => Some(op),
            Self::Pipe(op) => Some(op),
            Self::Projection(op) => Some(op),
            Self::Defer(op) => Some(op),
            Self::ConditionalCreate(op) => Some(op),
            Self::ConditionalBranchCreate(op) => Some(op),
            Self::RepeaterCreate(op) => Some(op),
            Self::I18n(op) => Some(op),
            Self::I18nStart(op) => Some(op),
            Self::I18nAttributes(op) => Some(op),
            Self::DeclareLet(op) => Some(op),
            Self::BoundaryCreate(op) => Some(op),
            Self::BoundaryErrorCreate(op) => Some(op),
            _ => None,
        }
    }

    /// Borrows `local_refs` if this op is an element or container op (`isElementOrContainerOp`).
    pub fn local_refs(&self) -> Option<&LocalRefs> {
        match self {
            Self::Element(op) => Some(&op.local_refs),
            Self::ElementStart(op) => Some(&op.local_refs),
            Self::Container(op) => Some(&op.local_refs),
            Self::ContainerStart(op) => Some(&op.local_refs),
            Self::Template(op) => Some(&op.local_refs),
            Self::RepeaterCreate(op) => Some(&op.local_refs),
            Self::ConditionalCreate(op) => Some(&op.local_refs),
            Self::ConditionalBranchCreate(op) => Some(&op.local_refs),
            Self::BoundaryCreate(op) => Some(&op.local_refs),
            _ => None,
        }
    }
}

/// Checks whether the given operation represents the creation of an element or container.
pub fn is_element_or_container_op(op: &CreateOp) -> bool {
    matches!(
        op,
        CreateOp::Element(_)
            | CreateOp::ElementStart(_)
            | CreateOp::Container(_)
            | CreateOp::ContainerStart(_)
            | CreateOp::Template(_)
            | CreateOp::RepeaterCreate(_)
            | CreateOp::ConditionalCreate(_)
            | CreateOp::ConditionalBranchCreate(_)
            | CreateOp::BoundaryCreate(_)
    )
}

macro_rules! impl_from_create_op {
    ($($variant:ident($ty:ty)),* $(,)?) => {
        $(
            impl From<$ty> for CreateOp {
                fn from(op: $ty) -> Self {
                    Self::$variant(op)
                }
            }
        )*
    };
}

impl_from_create_op!(
    ListEnd(ListEndOp),
    Statement(StatementOp),
    Element(ElementOp),
    ElementStart(ElementStartOp),
    ElementEnd(ElementEndOp),
    ForeignComponent(ForeignComponentOp),
    Container(ContainerOp),
    ContainerStart(ContainerStartOp),
    ContainerEnd(ContainerEndOp),
    Template(TemplateOp),
    EnableBindings(EnableBindingsOp),
    DisableBindings(DisableBindingsOp),
    Text(TextOp),
    Listener(ListenerOp),
    TwoWayListener(TwoWayListenerOp),
    Pipe(PipeOp),
    Variable(VariableOp),
    Namespace(NamespaceOp),
    ProjectionDef(ProjectionDefOp),
    EnableIncrementalHydrationRuntime(EnableIncrementalHydrationRuntimeOp),
    Projection(ProjectionOp),
    Content(ContentOp),
    ExtractedAttribute(ExtractedAttributeOp),
    Defer(DeferOp),
    DeferOn(DeferOnOp),
    ConditionalCreate(ConditionalCreateOp),
    ConditionalBranchCreate(ConditionalBranchCreateOp),
    RepeaterCreate(RepeaterCreateOp),
    I18nMessage(I18nMessageOp),
    I18n(I18nOp),
    I18nStart(I18nStartOp),
    I18nEnd(I18nEndOp),
    IcuStart(IcuStartOp),
    IcuEnd(IcuEndOp),
    IcuPlaceholder(IcuPlaceholderOp),
    I18nContext(I18nContextOp),
    I18nAttributes(I18nAttributesOp),
    DeclareLet(DeclareLetOp),
    AnimationListener(AnimationListenerOp),
    AnimationString(AnimationStringOp),
    Animation(AnimationOp),
    SourceLocation(SourceLocationOp),
    ControlCreate(ControlCreateOp),
    BoundaryCreate(BoundaryCreateOp),
    BoundaryErrorCreate(BoundaryErrorCreateOp),
);
