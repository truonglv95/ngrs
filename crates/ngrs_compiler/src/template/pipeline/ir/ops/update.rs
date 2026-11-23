//! Port of `@angular/compiler/src/template/pipeline/ir/src/ops/update.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/ir/src/ops/update.ts`

use crate::i18n::i18n_ast as i18n;
use crate::output::output_ast as o;
use crate::util::ParseSourceSpan;

use super::super::enums::{
    AnimationBindingKind, AnimationKind, BindingKind, DeferOpModifierKind, I18nExpressionFor,
    I18nParamResolutionTime, OpKind, TemplateKind,
};
use super::super::expression::ConditionalCaseExpr;
use super::super::handle::{SlotHandle, XrefId};
use super::super::operations::Op;
use super::super::traits::{ConsumesVarsTrait, DependsOnSlotContextOpTrait};
use super::create::SecurityContextValue;
use super::host::DomPropertyOp;
use super::shared::{ListEndOp, StatementOp, VariableOp};

/// String interpolation value (`A{{b}}C{{d}}E` -> `strings: ["A", "C", "E"]`, `expressions: [b, d]`).
#[derive(Debug, Clone, PartialEq)]
pub struct Interpolation {
    pub strings: Vec<String>,
    pub expressions: Vec<o::Expression>,
    pub i18n_placeholders: Vec<String>,
}

impl Interpolation {
    pub fn new(
        strings: Vec<String>,
        expressions: Vec<o::Expression>,
        i18n_placeholders: Vec<String>,
    ) -> Self {
        assert!(
            i18n_placeholders.is_empty() || i18n_placeholders.len() == expressions.len(),
            "Expected {} placeholders to match interpolation expression count, but got {}",
            expressions.len(),
            i18n_placeholders.len()
        );
        Self {
            strings,
            expressions,
            i18n_placeholders,
        }
    }
}

/// Bound value on a property/attribute/style/class/animation op (`o.Expression | Interpolation`).
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum BindingExpression {
    Expression(o::Expression),
    Interpolation(Interpolation),
}

impl BindingExpression {
    pub fn as_expression(&self) -> Option<&o::Expression> {
        match self {
            Self::Expression(e) => Some(e),
            Self::Interpolation(_) => None,
        }
    }

    pub fn as_interpolation(&self) -> Option<&Interpolation> {
        match self {
            Self::Expression(_) => None,
            Self::Interpolation(i) => Some(i),
        }
    }
}

impl From<o::Expression> for BindingExpression {
    fn from(expr: o::Expression) -> Self {
        Self::Expression(expr)
    }
}

impl From<Interpolation> for BindingExpression {
    fn from(interp: Interpolation) -> Self {
        Self::Interpolation(interp)
    }
}

// ============================================================================
// Update Operation Structs
// ============================================================================

#[derive(Debug, Clone, PartialEq)]
pub struct InterpolateTextOp {
    pub target: XrefId,
    pub interpolation: Interpolation,
    pub source_span: ParseSourceSpan,
}

impl DependsOnSlotContextOpTrait for InterpolateTextOp {
    fn target(&self) -> XrefId {
        self.target
    }
    fn source_span(&self) -> &ParseSourceSpan {
        &self.source_span
    }
}

impl ConsumesVarsTrait for InterpolateTextOp {}

pub fn create_interpolate_text_op(
    xref: XrefId,
    interpolation: Interpolation,
    source_span: ParseSourceSpan,
) -> InterpolateTextOp {
    InterpolateTextOp {
        target: xref,
        interpolation,
        source_span,
    }
}

/// Intermediate binding op not yet specialized into property, attribute, style, etc.
#[derive(Debug, Clone, PartialEq)]
pub struct BindingOp {
    pub target: XrefId,
    pub binding_kind: BindingKind,
    pub name: String,
    pub expression: BindingExpression,
    pub unit: Option<String>,
    pub security_context: SecurityContextValue,
    pub is_text_attribute: bool,
    pub is_structural_template_attribute: bool,
    pub template_kind: Option<TemplateKind>,
    pub i18n_context: Option<XrefId>,
    pub i18n_message: Option<i18n::Message>,
    pub source_span: ParseSourceSpan,
}

#[allow(clippy::too_many_arguments)]
pub fn create_binding_op(
    target: XrefId,
    kind: BindingKind,
    name: impl Into<String>,
    expression: impl Into<BindingExpression>,
    unit: Option<String>,
    security_context: impl Into<SecurityContextValue>,
    is_text_attribute: bool,
    is_structural_template_attribute: bool,
    template_kind: Option<TemplateKind>,
    i18n_message: Option<i18n::Message>,
    source_span: ParseSourceSpan,
) -> BindingOp {
    BindingOp {
        target,
        binding_kind: kind,
        name: name.into(),
        expression: expression.into(),
        unit,
        security_context: security_context.into(),
        is_text_attribute,
        is_structural_template_attribute,
        template_kind,
        i18n_context: None,
        i18n_message,
        source_span,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PropertyOp {
    pub target: XrefId,
    pub name: String,
    pub expression: BindingExpression,
    pub binding_kind: BindingKind,
    pub security_context: SecurityContextValue,
    pub sanitizer: Option<o::Expression>,
    pub is_structural_template_attribute: bool,
    pub template_kind: Option<TemplateKind>,
    pub i18n_context: Option<XrefId>,
    pub i18n_message: Option<i18n::Message>,
    pub source_span: ParseSourceSpan,
}

impl DependsOnSlotContextOpTrait for PropertyOp {
    fn target(&self) -> XrefId {
        self.target
    }
    fn source_span(&self) -> &ParseSourceSpan {
        &self.source_span
    }
}

impl ConsumesVarsTrait for PropertyOp {}

#[allow(clippy::too_many_arguments)]
pub fn create_property_op(
    target: XrefId,
    name: impl Into<String>,
    expression: impl Into<BindingExpression>,
    binding_kind: BindingKind,
    security_context: impl Into<SecurityContextValue>,
    is_structural_template_attribute: bool,
    template_kind: Option<TemplateKind>,
    i18n_context: Option<XrefId>,
    i18n_message: Option<i18n::Message>,
    source_span: ParseSourceSpan,
) -> PropertyOp {
    PropertyOp {
        target,
        name: name.into(),
        expression: expression.into(),
        binding_kind,
        security_context: security_context.into(),
        sanitizer: None,
        is_structural_template_attribute,
        template_kind,
        i18n_context,
        i18n_message,
        source_span,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TwoWayPropertyOp {
    pub target: XrefId,
    pub name: String,
    pub expression: o::Expression,
    pub security_context: SecurityContextValue,
    pub sanitizer: Option<o::Expression>,
    pub is_structural_template_attribute: bool,
    pub template_kind: Option<TemplateKind>,
    pub i18n_context: Option<XrefId>,
    pub i18n_message: Option<i18n::Message>,
    pub source_span: ParseSourceSpan,
}

impl DependsOnSlotContextOpTrait for TwoWayPropertyOp {
    fn target(&self) -> XrefId {
        self.target
    }
    fn source_span(&self) -> &ParseSourceSpan {
        &self.source_span
    }
}

impl ConsumesVarsTrait for TwoWayPropertyOp {}

#[allow(clippy::too_many_arguments)]
pub fn create_two_way_property_op(
    target: XrefId,
    name: impl Into<String>,
    expression: o::Expression,
    security_context: impl Into<SecurityContextValue>,
    is_structural_template_attribute: bool,
    template_kind: Option<TemplateKind>,
    i18n_context: Option<XrefId>,
    i18n_message: Option<i18n::Message>,
    source_span: ParseSourceSpan,
) -> TwoWayPropertyOp {
    TwoWayPropertyOp {
        target,
        name: name.into(),
        expression,
        security_context: security_context.into(),
        sanitizer: None,
        is_structural_template_attribute,
        template_kind,
        i18n_context,
        i18n_message,
        source_span,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct StylePropOp {
    pub target: XrefId,
    pub name: String,
    pub expression: BindingExpression,
    pub unit: Option<String>,
    pub source_span: ParseSourceSpan,
}

impl DependsOnSlotContextOpTrait for StylePropOp {
    fn target(&self) -> XrefId {
        self.target
    }
    fn source_span(&self) -> &ParseSourceSpan {
        &self.source_span
    }
}

impl ConsumesVarsTrait for StylePropOp {}

pub fn create_style_prop_op(
    xref: XrefId,
    name: impl Into<String>,
    expression: impl Into<BindingExpression>,
    unit: Option<String>,
    source_span: ParseSourceSpan,
) -> StylePropOp {
    StylePropOp {
        target: xref,
        name: name.into(),
        expression: expression.into(),
        unit,
        source_span,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClassPropOp {
    pub target: XrefId,
    pub name: String,
    pub expression: o::Expression,
    pub source_span: ParseSourceSpan,
}

impl DependsOnSlotContextOpTrait for ClassPropOp {
    fn target(&self) -> XrefId {
        self.target
    }
    fn source_span(&self) -> &ParseSourceSpan {
        &self.source_span
    }
}

impl ConsumesVarsTrait for ClassPropOp {}

pub fn create_class_prop_op(
    xref: XrefId,
    name: impl Into<String>,
    expression: o::Expression,
    source_span: ParseSourceSpan,
) -> ClassPropOp {
    ClassPropOp {
        target: xref,
        name: name.into(),
        expression,
        source_span,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct StyleMapOp {
    pub target: XrefId,
    pub expression: BindingExpression,
    pub source_span: ParseSourceSpan,
}

impl DependsOnSlotContextOpTrait for StyleMapOp {
    fn target(&self) -> XrefId {
        self.target
    }
    fn source_span(&self) -> &ParseSourceSpan {
        &self.source_span
    }
}

impl ConsumesVarsTrait for StyleMapOp {}

pub fn create_style_map_op(
    xref: XrefId,
    expression: impl Into<BindingExpression>,
    source_span: ParseSourceSpan,
) -> StyleMapOp {
    StyleMapOp {
        target: xref,
        expression: expression.into(),
        source_span,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClassMapOp {
    pub target: XrefId,
    pub expression: BindingExpression,
    pub source_span: ParseSourceSpan,
}

impl DependsOnSlotContextOpTrait for ClassMapOp {
    fn target(&self) -> XrefId {
        self.target
    }
    fn source_span(&self) -> &ParseSourceSpan {
        &self.source_span
    }
}

impl ConsumesVarsTrait for ClassMapOp {}

pub fn create_class_map_op(
    xref: XrefId,
    expression: impl Into<BindingExpression>,
    source_span: ParseSourceSpan,
) -> ClassMapOp {
    ClassMapOp {
        target: xref,
        expression: expression.into(),
        source_span,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AttributeOp {
    pub target: XrefId,
    pub namespace: Option<String>,
    pub name: String,
    pub expression: BindingExpression,
    pub security_context: SecurityContextValue,
    pub sanitizer: Option<o::Expression>,
    pub is_text_attribute: bool,
    pub is_structural_template_attribute: bool,
    pub template_kind: Option<TemplateKind>,
    pub i18n_context: Option<XrefId>,
    pub i18n_message: Option<i18n::Message>,
    pub source_span: ParseSourceSpan,
}

impl DependsOnSlotContextOpTrait for AttributeOp {
    fn target(&self) -> XrefId {
        self.target
    }
    fn source_span(&self) -> &ParseSourceSpan {
        &self.source_span
    }
}

impl ConsumesVarsTrait for AttributeOp {}

#[allow(clippy::too_many_arguments)]
pub fn create_attribute_op(
    target: XrefId,
    namespace: Option<String>,
    name: impl Into<String>,
    expression: impl Into<BindingExpression>,
    security_context: impl Into<SecurityContextValue>,
    is_text_attribute: bool,
    is_structural_template_attribute: bool,
    template_kind: Option<TemplateKind>,
    i18n_message: Option<i18n::Message>,
    source_span: ParseSourceSpan,
) -> AttributeOp {
    AttributeOp {
        target,
        namespace,
        name: name.into(),
        expression: expression.into(),
        security_context: security_context.into(),
        sanitizer: None,
        is_text_attribute,
        is_structural_template_attribute,
        template_kind,
        i18n_context: None,
        i18n_message,
        source_span,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdvanceOp {
    pub delta: usize,
    pub source_span: ParseSourceSpan,
}

pub fn create_advance_op(delta: usize, source_span: ParseSourceSpan) -> AdvanceOp {
    AdvanceOp { delta, source_span }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConditionalOp {
    pub target: XrefId,
    pub test: Option<o::Expression>,
    pub conditions: Vec<ConditionalCaseExpr>,
    pub processed: Option<o::Expression>,
    pub context_value: Option<o::Expression>,
    pub source_span: ParseSourceSpan,
}

impl DependsOnSlotContextOpTrait for ConditionalOp {
    fn target(&self) -> XrefId {
        self.target
    }
    fn source_span(&self) -> &ParseSourceSpan {
        &self.source_span
    }
}

impl ConsumesVarsTrait for ConditionalOp {}

pub fn create_conditional_op(
    target: XrefId,
    test: Option<o::Expression>,
    conditions: Vec<ConditionalCaseExpr>,
    source_span: ParseSourceSpan,
) -> ConditionalOp {
    ConditionalOp {
        target,
        test,
        conditions,
        processed: None,
        context_value: None,
        source_span,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BoundaryOp {
    pub target: XrefId,
    pub target_slot: SlotHandle,
    pub primary_target: XrefId,
    pub guarded: ConditionalCaseExpr,
    pub conditions: Vec<ConditionalCaseExpr>,
    pub processed: Option<o::Expression>,
    pub source_span: ParseSourceSpan,
}

impl DependsOnSlotContextOpTrait for BoundaryOp {
    fn target(&self) -> XrefId {
        self.target
    }
    fn source_span(&self) -> &ParseSourceSpan {
        &self.source_span
    }
}

impl ConsumesVarsTrait for BoundaryOp {}

pub fn create_boundary_op(
    target: XrefId,
    target_slot: SlotHandle,
    primary_target: XrefId,
    guarded: ConditionalCaseExpr,
    conditions: Vec<ConditionalCaseExpr>,
    source_span: ParseSourceSpan,
) -> BoundaryOp {
    BoundaryOp {
        target,
        target_slot,
        primary_target,
        guarded,
        conditions,
        processed: None,
        source_span,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RepeaterOp {
    pub target: XrefId,
    pub target_slot: SlotHandle,
    pub collection: o::Expression,
    pub source_span: ParseSourceSpan,
}

impl DependsOnSlotContextOpTrait for RepeaterOp {
    fn target(&self) -> XrefId {
        self.target
    }
    fn source_span(&self) -> &ParseSourceSpan {
        &self.source_span
    }
}

pub fn create_repeater_op(
    repeater_create: XrefId,
    target_slot: SlotHandle,
    collection: o::Expression,
    source_span: ParseSourceSpan,
) -> RepeaterOp {
    RepeaterOp {
        target: repeater_create,
        target_slot,
        collection,
        source_span,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnimationBindingOp {
    pub name: String,
    pub target: XrefId,
    pub animation_kind: AnimationKind,
    pub expression: BindingExpression,
    pub i18n_message: Option<XrefId>,
    pub security_context: SecurityContextValue,
    pub sanitizer: Option<o::Expression>,
    pub source_span: ParseSourceSpan,
    pub animation_binding_kind: AnimationBindingKind,
}

pub fn create_animation_binding_op(
    name: impl Into<String>,
    target: XrefId,
    animation_kind: AnimationKind,
    expression: impl Into<BindingExpression>,
    security_context: impl Into<SecurityContextValue>,
    source_span: ParseSourceSpan,
    animation_binding_kind: AnimationBindingKind,
) -> AnimationBindingOp {
    AnimationBindingOp {
        name: name.into(),
        target,
        animation_kind,
        expression: expression.into(),
        i18n_message: None,
        security_context: security_context.into(),
        sanitizer: None,
        source_span,
        animation_binding_kind,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DeferWhenOp {
    pub target: XrefId,
    pub expr: o::Expression,
    pub modifier: DeferOpModifierKind,
    pub source_span: ParseSourceSpan,
}

impl DependsOnSlotContextOpTrait for DeferWhenOp {
    fn target(&self) -> XrefId {
        self.target
    }
    fn source_span(&self) -> &ParseSourceSpan {
        &self.source_span
    }
}

impl ConsumesVarsTrait for DeferWhenOp {}

pub fn create_defer_when_op(
    target: XrefId,
    expr: o::Expression,
    modifier: DeferOpModifierKind,
    source_span: ParseSourceSpan,
) -> DeferWhenOp {
    DeferWhenOp {
        target,
        expr,
        modifier,
        source_span,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct I18nExpressionOp {
    pub context: XrefId,
    pub target: XrefId,
    pub i18n_owner: XrefId,
    pub handle: SlotHandle,
    pub expression: o::Expression,
    pub icu_placeholder: Option<XrefId>,
    pub i18n_placeholder: Option<String>,
    pub resolution_time: I18nParamResolutionTime,
    pub usage: I18nExpressionFor,
    pub name: String,
    pub source_span: ParseSourceSpan,
}

impl DependsOnSlotContextOpTrait for I18nExpressionOp {
    fn target(&self) -> XrefId {
        self.target
    }
    fn source_span(&self) -> &ParseSourceSpan {
        &self.source_span
    }
}

impl ConsumesVarsTrait for I18nExpressionOp {}

#[allow(clippy::too_many_arguments)]
pub fn create_i18n_expression_op(
    context: XrefId,
    target: XrefId,
    i18n_owner: XrefId,
    handle: SlotHandle,
    expression: o::Expression,
    icu_placeholder: Option<XrefId>,
    i18n_placeholder: Option<String>,
    resolution_time: I18nParamResolutionTime,
    usage: I18nExpressionFor,
    name: impl Into<String>,
    source_span: ParseSourceSpan,
) -> I18nExpressionOp {
    I18nExpressionOp {
        context,
        target,
        i18n_owner,
        handle,
        expression,
        icu_placeholder,
        i18n_placeholder,
        resolution_time,
        usage,
        name: name.into(),
        source_span,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct I18nApplyOp {
    pub owner: XrefId,
    pub handle: SlotHandle,
    pub source_span: ParseSourceSpan,
}

pub fn create_i18n_apply_op(
    owner: XrefId,
    handle: SlotHandle,
    source_span: ParseSourceSpan,
) -> I18nApplyOp {
    I18nApplyOp {
        owner,
        handle,
        source_span,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct StoreLetOp {
    pub target: XrefId,
    pub declared_name: String,
    pub value: o::Expression,
    pub source_span: ParseSourceSpan,
}

impl DependsOnSlotContextOpTrait for StoreLetOp {
    fn target(&self) -> XrefId {
        self.target
    }
    fn source_span(&self) -> &ParseSourceSpan {
        &self.source_span
    }
}

impl ConsumesVarsTrait for StoreLetOp {}

pub fn create_store_let_op(
    target: XrefId,
    declared_name: impl Into<String>,
    value: o::Expression,
    source_span: ParseSourceSpan,
) -> StoreLetOp {
    StoreLetOp {
        target,
        declared_name: declared_name.into(),
        value,
        source_span,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlOp {
    pub target: XrefId,
    pub source_span: ParseSourceSpan,
}

impl DependsOnSlotContextOpTrait for ControlOp {
    fn target(&self) -> XrefId {
        self.target
    }
    fn source_span(&self) -> &ParseSourceSpan {
        &self.source_span
    }
}

pub fn create_control_op(target: XrefId, source_span: ParseSourceSpan) -> ControlOp {
    ControlOp {
        target,
        source_span,
    }
}

// ============================================================================
// UpdateOp Union Enum
// ============================================================================

/// An operation usable on the update side of the IR.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum UpdateOp {
    ListEnd(ListEndOp),
    Statement(StatementOp),
    Property(PropertyOp),
    TwoWayProperty(TwoWayPropertyOp),
    Attribute(AttributeOp),
    StyleProp(StylePropOp),
    ClassProp(ClassPropOp),
    StyleMap(StyleMapOp),
    ClassMap(ClassMapOp),
    InterpolateText(InterpolateTextOp),
    Advance(AdvanceOp),
    Variable(VariableOp),
    Binding(BindingOp),
    DomProperty(DomPropertyOp),
    Conditional(ConditionalOp),
    I18nExpression(I18nExpressionOp),
    I18nApply(I18nApplyOp),
    Repeater(RepeaterOp),
    DeferWhen(DeferWhenOp),
    AnimationBinding(AnimationBindingOp),
    StoreLet(StoreLetOp),
    Control(ControlOp),
    Boundary(BoundaryOp),
}

impl Op for UpdateOp {
    fn kind(&self) -> OpKind {
        match self {
            Self::ListEnd(_) => OpKind::ListEnd,
            Self::Statement(_) => OpKind::Statement,
            Self::Property(_) => OpKind::Property,
            Self::TwoWayProperty(_) => OpKind::TwoWayProperty,
            Self::Attribute(_) => OpKind::Attribute,
            Self::StyleProp(_) => OpKind::StyleProp,
            Self::ClassProp(_) => OpKind::ClassProp,
            Self::StyleMap(_) => OpKind::StyleMap,
            Self::ClassMap(_) => OpKind::ClassMap,
            Self::InterpolateText(_) => OpKind::InterpolateText,
            Self::Advance(_) => OpKind::Advance,
            Self::Variable(_) => OpKind::Variable,
            Self::Binding(_) => OpKind::Binding,
            Self::DomProperty(_) => OpKind::DomProperty,
            Self::Conditional(_) => OpKind::Conditional,
            Self::I18nExpression(_) => OpKind::I18nExpression,
            Self::I18nApply(_) => OpKind::I18nApply,
            Self::Repeater(_) => OpKind::Repeater,
            Self::DeferWhen(_) => OpKind::DeferWhen,
            Self::AnimationBinding(_) => OpKind::AnimationBinding,
            Self::StoreLet(_) => OpKind::StoreLet,
            Self::Control(_) => OpKind::Control,
            Self::Boundary(_) => OpKind::Boundary,
        }
    }
}

impl UpdateOp {
    /// Returns a [`DependsOnSlotContextOpTrait`] trait object if this operation depends on the
    /// implicit slot context.
    pub fn as_depends_on_slot_context(&self) -> Option<&dyn DependsOnSlotContextOpTrait> {
        match self {
            Self::InterpolateText(op) => Some(op),
            Self::Property(op) => Some(op),
            Self::TwoWayProperty(op) => Some(op),
            Self::Attribute(op) => Some(op),
            Self::StyleProp(op) => Some(op),
            Self::ClassProp(op) => Some(op),
            Self::StyleMap(op) => Some(op),
            Self::ClassMap(op) => Some(op),
            Self::Conditional(op) => Some(op),
            Self::Boundary(op) => Some(op),
            Self::Repeater(op) => Some(op),
            Self::DeferWhen(op) => Some(op),
            Self::I18nExpression(op) => Some(op),
            Self::StoreLet(op) => Some(op),
            Self::Control(op) => Some(op),
            _ => None,
        }
    }
}

macro_rules! impl_from_update_op {
    ($($variant:ident($ty:ty)),* $(,)?) => {
        $(
            impl From<$ty> for UpdateOp {
                fn from(op: $ty) -> Self {
                    Self::$variant(op)
                }
            }
        )*
    };
}

impl_from_update_op!(
    ListEnd(ListEndOp),
    Statement(StatementOp),
    Property(PropertyOp),
    TwoWayProperty(TwoWayPropertyOp),
    Attribute(AttributeOp),
    StyleProp(StylePropOp),
    ClassProp(ClassPropOp),
    StyleMap(StyleMapOp),
    ClassMap(ClassMapOp),
    InterpolateText(InterpolateTextOp),
    Advance(AdvanceOp),
    Variable(VariableOp),
    Binding(BindingOp),
    DomProperty(DomPropertyOp),
    Conditional(ConditionalOp),
    I18nExpression(I18nExpressionOp),
    I18nApply(I18nApplyOp),
    Repeater(RepeaterOp),
    DeferWhen(DeferWhenOp),
    AnimationBinding(AnimationBindingOp),
    StoreLet(StoreLetOp),
    Control(ControlOp),
    Boundary(BoundaryOp),
);
