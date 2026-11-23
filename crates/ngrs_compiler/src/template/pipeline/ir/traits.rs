//! Port of `@angular/compiler/src/template/pipeline/ir/src/traits.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/ir/src/traits.ts`

use crate::output::output_ast as o;
use crate::util::ParseSourceSpan;

use super::expression::{IrExpression, as_ir_expression};
use super::handle::{SlotHandle, XrefId};
use super::ops::create::CreateOp;
use super::ops::update::UpdateOp;

/// Default number of slots consumed by `ConsumesSlotOpTrait` implementors (`TRAIT_CONSUMES_SLOT`).
pub const DEFAULT_NUM_SLOTS_USED: usize = 1;

/// Marks an operation as requiring allocation of one or more runtime data slots for storage.
pub trait ConsumesSlotOpTrait {
    /// Handle to the assigned data slot (starting index if `num_slots_used > 1`).
    fn handle(&self) -> &SlotHandle;

    /// Number of slots used by this operation (default `1`).
    fn num_slots_used(&self) -> usize;

    /// `XrefId` of this operation linking slot producers to slot consumers.
    fn xref(&self) -> XrefId;
}

/// Marks an operation or expression as depending on the runtime's implicit slot context being
/// `advance()`'d to `target` prior to execution.
pub trait DependsOnSlotContextOpTrait {
    /// `XrefId` of the `ConsumesSlotOpTrait` operation that the implicit slot context must point to.
    fn target(&self) -> XrefId;

    /// Source span associated with the dependent binding/operation.
    fn source_span(&self) -> &ParseSourceSpan;
}

/// Marker trait indicating that an operation or expression consumes variable storage space (`vars`).
pub trait ConsumesVarsTrait {}

/// Trait indicating that an expression requires knowledge of the number of variable storage slots
/// used prior to it (`varOffset`).
pub trait UsesVarOffsetTrait {
    fn var_offset(&self) -> Option<usize>;
    fn set_var_offset(&mut self, offset: Option<usize>);
}

/// Tests whether a [`CreateOp`] implements [`ConsumesSlotOpTrait`].
pub fn has_consumes_slot_trait(op: &CreateOp) -> bool {
    op.as_consumes_slot().is_some()
}

/// Tests whether an [`UpdateOp`] implements [`DependsOnSlotContextOpTrait`].
pub fn has_depends_on_slot_context_trait(op: &UpdateOp) -> bool {
    op.as_depends_on_slot_context().is_some()
}

/// Tests whether an Output AST [`o::Expression`] (potentially wrapping an [`IrExpression`])
/// implements [`DependsOnSlotContextOpTrait`].
pub fn has_depends_on_slot_context_trait_expr(expr: &o::Expression) -> bool {
    as_ir_expression(expr).is_some_and(|ir_expr| ir_expr.as_depends_on_slot_context().is_some())
}

/// Tests whether a [`CreateOp`] implements [`ConsumesVarsTrait`].
pub const fn has_consumes_vars_trait_create_op(op: &CreateOp) -> bool {
    matches!(op, CreateOp::RepeaterCreate(_))
}

/// Tests whether an [`UpdateOp`] implements [`ConsumesVarsTrait`].
pub const fn has_consumes_vars_trait_update_op(op: &UpdateOp) -> bool {
    matches!(
        op,
        UpdateOp::InterpolateText(_)
            | UpdateOp::Property(_)
            | UpdateOp::TwoWayProperty(_)
            | UpdateOp::StyleProp(_)
            | UpdateOp::ClassProp(_)
            | UpdateOp::StyleMap(_)
            | UpdateOp::ClassMap(_)
            | UpdateOp::Attribute(_)
            | UpdateOp::DomProperty(_)
            | UpdateOp::Conditional(_)
            | UpdateOp::Boundary(_)
            | UpdateOp::DeferWhen(_)
            | UpdateOp::I18nExpression(_)
            | UpdateOp::StoreLet(_)
    )
}

/// Tests whether an [`IrExpression`] implements [`ConsumesVarsTrait`].
pub const fn has_consumes_vars_trait_ir_expr(expr: &IrExpression) -> bool {
    matches!(
        expr,
        IrExpression::StoreLet(_)
            | IrExpression::PureFunction(_)
            | IrExpression::PipeBinding(_)
            | IrExpression::PipeBindingVariadic(_)
            | IrExpression::ArrowFunction(_)
    )
}

/// Tests whether an [`o::Expression`] wraps an [`IrExpression`] implementing [`ConsumesVarsTrait`].
pub fn has_consumes_vars_trait_expr(expr: &o::Expression) -> bool {
    as_ir_expression(expr).is_some_and(has_consumes_vars_trait_ir_expr)
}

/// Tests whether an [`IrExpression`] implements [`UsesVarOffsetTrait`].
pub const fn has_uses_var_offset_trait(expr: &IrExpression) -> bool {
    matches!(
        expr,
        IrExpression::PureFunction(_)
            | IrExpression::PipeBinding(_)
            | IrExpression::PipeBindingVariadic(_)
            | IrExpression::ArrowFunction(_)
    )
}

/// Tests whether an [`o::Expression`] wraps an [`IrExpression`] implementing [`UsesVarOffsetTrait`].
pub fn has_uses_var_offset_trait_expr(expr: &o::Expression) -> bool {
    as_ir_expression(expr).is_some_and(has_uses_var_offset_trait)
}
