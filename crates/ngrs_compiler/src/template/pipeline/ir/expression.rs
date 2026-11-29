//! Port of `@angular/compiler/src/template/pipeline/ir/src/expression.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/ir/src/expression.ts`

use std::ops::{BitAnd, BitAndAssign, BitOr, BitOrAssign};

use crate::output::output_ast as o;
use crate::render3::r3_ast as t;
use crate::render3::view::util::CONTEXT_NAME;
use crate::util::ParseSourceSpan;

use super::enums::ExpressionKind;
use super::handle::{ConstIndex, SlotHandle, XrefId};
use super::operations::OpList;
use super::ops::create::CreateOp;
use super::ops::shared::create_statement_op;
use super::ops::update::{BindingExpression, Interpolation, UpdateOp};
use super::traits::{ConsumesVarsTrait, DependsOnSlotContextOpTrait, UsesVarOffsetTrait};

/// Context flags passed through [`transform_expressions_in_op`] and [`visit_expressions_in_op`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct VisitorContextFlag(pub u8);

impl VisitorContextFlag {
    #[allow(non_upper_case_globals)]
    pub const None: Self = Self(0b0000);
    #[allow(non_upper_case_globals)]
    pub const InChildOperation: Self = Self(0b0001);
    #[allow(non_upper_case_globals)]
    pub const InArrowFunctionOperation: Self = Self(0b0010);
    #[allow(non_upper_case_globals)]
    pub const InSafeNavigationMigration: Self = Self(0b0100);
    #[allow(non_upper_case_globals)]
    pub const InAssignmentTarget: Self = Self(0b1000);

    pub const NONE: Self = Self(0b0000);
    pub const IN_CHILD_OPERATION: Self = Self(0b0001);
    pub const IN_ARROW_FUNCTION_OPERATION: Self = Self(0b0010);
    pub const IN_SAFE_NAVIGATION_MIGRATION: Self = Self(0b0100);
    pub const IN_ASSIGNMENT_TARGET: Self = Self(0b1000);

    pub const fn bits(self) -> u8 {
        self.0
    }

    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) != 0
    }
}

impl BitOr for VisitorContextFlag {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }
}

impl BitOrAssign for VisitorContextFlag {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

impl BitAnd for VisitorContextFlag {
    type Output = Self;

    fn bitand(self, rhs: Self) -> Self::Output {
        Self(self.0 & rhs.0)
    }
}

impl BitAndAssign for VisitorContextFlag {
    fn bitand_assign(&mut self, rhs: Self) {
        self.0 &= rhs.0;
    }
}

// ============================================================================
// IR Expression Nodes
// ============================================================================

/// Logical expression representing a lexical read of a variable name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexicalReadExpr {
    pub name: String,
    pub source_span: Option<ParseSourceSpan>,
}

impl LexicalReadExpr {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            source_span: None,
        }
    }

    pub fn into_expr(self) -> o::Expression {
        IrExpression::LexicalRead(self).into_expr()
    }
}

/// Runtime operation to retrieve the value of a local reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceExpr {
    pub target: XrefId,
    pub target_slot: SlotHandle,
    pub offset: i32,
    pub source_span: Option<ParseSourceSpan>,
}

impl ReferenceExpr {
    pub fn new(target: XrefId, target_slot: SlotHandle, offset: i32) -> Self {
        Self {
            target,
            target_slot,
            offset,
            source_span: None,
        }
    }

    pub fn into_expr(self) -> o::Expression {
        IrExpression::Reference(self).into_expr()
    }
}

/// Runtime operation to render foreign content and extract its root DOM nodes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForeignContentExpr {
    pub children_view_xref: XrefId,
    pub children_view_handle: SlotHandle,
    pub foreign_component_const_index: ConstIndex,
    pub source_span: Option<ParseSourceSpan>,
}

impl ForeignContentExpr {
    pub fn new(
        children_view_xref: XrefId,
        children_view_handle: SlotHandle,
        foreign_component_const_index: ConstIndex,
    ) -> Self {
        Self {
            children_view_xref,
            children_view_handle,
            foreign_component_const_index,
            source_span: None,
        }
    }

    pub fn into_expr(self) -> o::Expression {
        IrExpression::ForeignContent(self).into_expr()
    }
}

/// Read of a boundary state (`LBoundary`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundaryStateExpr {
    pub xref: XrefId,
    pub name: Option<String>,
    pub source_span: Option<ParseSourceSpan>,
}

impl BoundaryStateExpr {
    pub fn new(xref: XrefId) -> Self {
        Self {
            xref,
            name: None,
            source_span: None,
        }
    }

    pub fn into_expr(self) -> o::Expression {
        IrExpression::BoundaryState(self).into_expr()
    }
}

/// Expression storing the value of a `@let` declaration (`ɵɵstoreLet`).
#[derive(Debug, Clone, PartialEq)]
pub struct StoreLetExpr {
    pub target: XrefId,
    pub value: Box<o::Expression>,
    pub source_span: ParseSourceSpan,
}

impl StoreLetExpr {
    pub fn new(target: XrefId, value: o::Expression, source_span: ParseSourceSpan) -> Self {
        Self {
            target,
            value: Box::new(value),
            source_span,
        }
    }

    pub fn into_expr(self) -> o::Expression {
        IrExpression::StoreLet(self).into_expr()
    }
}

impl ConsumesVarsTrait for StoreLetExpr {}

impl DependsOnSlotContextOpTrait for StoreLetExpr {
    fn target(&self) -> XrefId {
        self.target
    }
    fn source_span(&self) -> &ParseSourceSpan {
        &self.source_span
    }
}

/// Reference to a `@let` declaration read from the context view (`ɵɵreadContextLet`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextLetReferenceExpr {
    pub target: XrefId,
    pub target_slot: SlotHandle,
    pub source_span: Option<ParseSourceSpan>,
}

impl ContextLetReferenceExpr {
    pub fn new(target: XrefId, target_slot: SlotHandle) -> Self {
        Self {
            target,
            target_slot,
            source_span: None,
        }
    }

    pub fn into_expr(self) -> o::Expression {
        IrExpression::ContextLetReference(self).into_expr()
    }
}

/// Reference to a view context (usually `ctx` in a template function).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextExpr {
    pub view: XrefId,
    pub source_span: Option<ParseSourceSpan>,
}

impl ContextExpr {
    pub const fn new(view: XrefId) -> Self {
        Self {
            view,
            source_span: None,
        }
    }

    pub fn into_expr(self) -> o::Expression {
        IrExpression::Context(self).into_expr()
    }
}

/// Reference to the current view context inside a repeater track function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackContextExpr {
    pub view: XrefId,
    pub source_span: Option<ParseSourceSpan>,
}

impl TrackContextExpr {
    pub const fn new(view: XrefId) -> Self {
        Self {
            view,
            source_span: None,
        }
    }

    pub fn into_expr(self) -> o::Expression {
        IrExpression::TrackContext(self).into_expr()
    }
}

/// Runtime operation to navigate to the next view context in the view hierarchy (`ɵɵnextContext`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NextContextExpr {
    pub steps: usize,
    pub source_span: Option<ParseSourceSpan>,
}

impl Default for NextContextExpr {
    fn default() -> Self {
        Self::new()
    }
}

impl NextContextExpr {
    pub const fn new() -> Self {
        Self {
            steps: 1,
            source_span: None,
        }
    }

    pub const fn with_steps(steps: usize) -> Self {
        Self {
            steps,
            source_span: None,
        }
    }

    pub fn into_expr(self) -> o::Expression {
        IrExpression::NextContext(self).into_expr()
    }
}

/// Runtime operation to snapshot the current view context (`ɵɵgetCurrentView`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GetCurrentViewExpr {
    pub source_span: Option<ParseSourceSpan>,
}

impl GetCurrentViewExpr {
    pub const fn new() -> Self {
        Self { source_span: None }
    }

    pub fn into_expr(self) -> o::Expression {
        IrExpression::GetCurrentView(self).into_expr()
    }
}

/// Target of a [`RestoreViewExpr`] (`XrefId | o.Expression` in TypeScript).
#[derive(Debug, Clone, PartialEq)]
pub enum RestoreViewTarget {
    View(XrefId),
    Dynamic(Box<o::Expression>),
}

impl From<XrefId> for RestoreViewTarget {
    fn from(v: XrefId) -> Self {
        Self::View(v)
    }
}

impl From<o::Expression> for RestoreViewTarget {
    fn from(e: o::Expression) -> Self {
        Self::Dynamic(Box::new(e))
    }
}

/// Runtime operation to restore a snapshotted view (`ɵɵrestoreView`).
#[derive(Debug, Clone, PartialEq)]
pub struct RestoreViewExpr {
    pub view: RestoreViewTarget,
    pub source_span: Option<ParseSourceSpan>,
}

impl RestoreViewExpr {
    pub fn new(view: impl Into<RestoreViewTarget>) -> Self {
        Self {
            view: view.into(),
            source_span: None,
        }
    }

    pub fn into_expr(self) -> o::Expression {
        IrExpression::RestoreView(self).into_expr()
    }
}

/// Runtime operation to reset the current view context after `RestoreView` (`ɵɵresetView`).
#[derive(Debug, Clone, PartialEq)]
pub struct ResetViewExpr {
    pub expr: Box<o::Expression>,
    pub source_span: Option<ParseSourceSpan>,
}

impl ResetViewExpr {
    pub fn new(expr: o::Expression) -> Self {
        Self {
            expr: Box::new(expr),
            source_span: None,
        }
    }

    pub fn into_expr(self) -> o::Expression {
        IrExpression::ResetView(self).into_expr()
    }
}

/// Operation setting the value of a two-way binding (`ɵɵtwoWayBindingSet`).
#[derive(Debug, Clone, PartialEq)]
pub struct TwoWayBindingSetExpr {
    pub target: Box<o::Expression>,
    pub value: Box<o::Expression>,
    pub source_span: Option<ParseSourceSpan>,
}

impl TwoWayBindingSetExpr {
    pub fn new(target: o::Expression, value: o::Expression) -> Self {
        Self {
            target: Box::new(target),
            value: Box::new(value),
            source_span: None,
        }
    }

    pub fn into_expr(self) -> o::Expression {
        IrExpression::TwoWayBindingSet(self).into_expr()
    }
}

/// Read of a variable declared via [`VariableOp`](super::ops::shared::VariableOp).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadVariableExpr {
    pub xref: XrefId,
    pub name: Option<String>,
    pub source_span: Option<ParseSourceSpan>,
}

impl ReadVariableExpr {
    pub const fn new(xref: XrefId) -> Self {
        Self {
            xref,
            name: None,
            source_span: None,
        }
    }

    pub fn into_expr(self) -> o::Expression {
        IrExpression::ReadVariable(self).into_expr()
    }
}

/// Defines and calls a memoized pure function with change-detected arguments (`ɵɵpureFunction*`).
#[derive(Debug, Clone, PartialEq)]
pub struct PureFunctionExpr {
    pub body: Option<Box<o::Expression>>,
    pub args: Vec<o::Expression>,
    pub fn_ref: Option<Box<o::Expression>>,
    pub var_offset: Option<usize>,
    pub source_span: Option<ParseSourceSpan>,
}

impl PureFunctionExpr {
    pub fn new(expression: Option<o::Expression>, args: Vec<o::Expression>) -> Self {
        Self {
            body: expression.map(Box::new),
            args,
            fn_ref: None,
            var_offset: None,
            source_span: None,
        }
    }

    pub fn into_expr(self) -> o::Expression {
        IrExpression::PureFunction(self).into_expr()
    }
}

impl ConsumesVarsTrait for PureFunctionExpr {}

impl UsesVarOffsetTrait for PureFunctionExpr {
    fn var_offset(&self) -> Option<usize> {
        self.var_offset
    }
    fn set_var_offset(&mut self, offset: Option<usize>) {
        self.var_offset = offset;
    }
}

/// Positional parameter placeholder inside a [`PureFunctionExpr`] body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PureFunctionParameterExpr {
    pub index: usize,
    pub source_span: Option<ParseSourceSpan>,
}

impl PureFunctionParameterExpr {
    pub const fn new(index: usize) -> Self {
        Self {
            index,
            source_span: None,
        }
    }

    pub fn into_expr(self) -> o::Expression {
        IrExpression::PureFunctionParameter(self).into_expr()
    }
}

/// Binding to a pipe transformation (`ɵɵpipeBind1`..`ɵɵpipeBind4`).
#[derive(Debug, Clone, PartialEq)]
pub struct PipeBindingExpr {
    pub target: XrefId,
    pub target_slot: SlotHandle,
    pub name: String,
    pub args: Vec<o::Expression>,
    pub var_offset: Option<usize>,
    pub source_span: Option<ParseSourceSpan>,
}

impl PipeBindingExpr {
    pub fn new(
        target: XrefId,
        target_slot: SlotHandle,
        name: impl Into<String>,
        args: Vec<o::Expression>,
    ) -> Self {
        Self {
            target,
            target_slot,
            name: name.into(),
            args,
            var_offset: None,
            source_span: None,
        }
    }

    pub fn into_expr(self) -> o::Expression {
        IrExpression::PipeBinding(self).into_expr()
    }
}

impl ConsumesVarsTrait for PipeBindingExpr {}

impl UsesVarOffsetTrait for PipeBindingExpr {
    fn var_offset(&self) -> Option<usize> {
        self.var_offset
    }
    fn set_var_offset(&mut self, offset: Option<usize>) {
        self.var_offset = offset;
    }
}

/// Variadic pipe binding (`ɵɵpipeBindV`).
#[derive(Debug, Clone, PartialEq)]
pub struct PipeBindingVariadicExpr {
    pub target: XrefId,
    pub target_slot: SlotHandle,
    pub name: String,
    pub args: Box<o::Expression>,
    pub num_args: usize,
    pub var_offset: Option<usize>,
    pub source_span: Option<ParseSourceSpan>,
}

impl PipeBindingVariadicExpr {
    pub fn new(
        target: XrefId,
        target_slot: SlotHandle,
        name: impl Into<String>,
        args: o::Expression,
        num_args: usize,
    ) -> Self {
        Self {
            target,
            target_slot,
            name: name.into(),
            args: Box::new(args),
            num_args,
            var_offset: None,
            source_span: None,
        }
    }

    pub fn into_expr(self) -> o::Expression {
        IrExpression::PipeBindingVariadic(self).into_expr()
    }
}

impl ConsumesVarsTrait for PipeBindingVariadicExpr {}

impl UsesVarOffsetTrait for PipeBindingVariadicExpr {
    fn var_offset(&self) -> Option<usize> {
        self.var_offset
    }
    fn set_var_offset(&mut self, offset: Option<usize>) {
        self.var_offset = offset;
    }
}

/// Safe property read (`receiver?.name`) requiring expansion into a null check.
#[derive(Debug, Clone, PartialEq)]
pub struct SafePropertyReadExpr {
    pub receiver: Box<o::Expression>,
    pub name: String,
    pub source_span: Option<ParseSourceSpan>,
}

impl SafePropertyReadExpr {
    pub fn new(receiver: o::Expression, name: impl Into<String>) -> Self {
        Self {
            receiver: Box::new(receiver),
            name: name.into(),
            source_span: None,
        }
    }

    pub fn index(&self) -> &str {
        &self.name
    }

    pub fn into_expr(self) -> o::Expression {
        IrExpression::SafePropertyRead(self).into_expr()
    }
}

/// Safe keyed read (`receiver?.[index]`) requiring expansion into a null check.
#[derive(Debug, Clone, PartialEq)]
pub struct SafeKeyedReadExpr {
    pub receiver: Box<o::Expression>,
    pub index: Box<o::Expression>,
    pub source_span: Option<ParseSourceSpan>,
}

impl SafeKeyedReadExpr {
    pub fn new(
        receiver: o::Expression,
        index: o::Expression,
        source_span: Option<ParseSourceSpan>,
    ) -> Self {
        Self {
            receiver: Box::new(receiver),
            index: Box::new(index),
            source_span,
        }
    }

    pub fn into_expr(self) -> o::Expression {
        IrExpression::SafeKeyedRead(self).into_expr()
    }
}

/// Wraps an expression to indicate legacy null-safe navigation semantics.
#[derive(Debug, Clone, PartialEq)]
pub struct SafeNavigationMigrationExpr {
    pub expr: Box<o::Expression>,
    pub source_span: Option<ParseSourceSpan>,
}

impl SafeNavigationMigrationExpr {
    pub fn new(expr: o::Expression) -> Self {
        Self {
            expr: Box::new(expr),
            source_span: None,
        }
    }

    pub fn into_expr(self) -> o::Expression {
        IrExpression::SafeNavigationMigration(self).into_expr()
    }
}

/// Intermediate safe ternary expression (`guard == null ? null : expr`).
#[derive(Debug, Clone, PartialEq)]
pub struct SafeTernaryExpr {
    pub guard: Box<o::Expression>,
    pub expr: Box<o::Expression>,
    pub source_span: Option<ParseSourceSpan>,
}

impl SafeTernaryExpr {
    pub fn new(guard: o::Expression, expr: o::Expression) -> Self {
        Self {
            guard: Box::new(guard),
            expr: Box::new(expr),
            source_span: None,
        }
    }

    pub fn into_expr(self) -> o::Expression {
        IrExpression::SafeTernary(self).into_expr()
    }
}

/// Empty expression stripped before generating final output.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EmptyExpr {
    pub source_span: Option<ParseSourceSpan>,
}

impl EmptyExpr {
    pub const fn new(source_span: Option<ParseSourceSpan>) -> Self {
        Self { source_span }
    }

    pub fn into_expr(self) -> o::Expression {
        IrExpression::Empty(self).into_expr()
    }
}

/// Assignment to a temporary variable (`(_t = expr)`).
#[derive(Debug, Clone, PartialEq)]
pub struct AssignTemporaryExpr {
    pub expr: Box<o::Expression>,
    pub xref: XrefId,
    pub name: Option<String>,
    pub source_span: Option<ParseSourceSpan>,
}

impl AssignTemporaryExpr {
    pub fn new(expr: o::Expression, xref: XrefId) -> Self {
        Self {
            expr: Box::new(expr),
            xref,
            name: None,
            source_span: None,
        }
    }

    pub fn into_expr(self) -> o::Expression {
        IrExpression::AssignTemporary(self).into_expr()
    }
}

/// Read of a temporary variable (`_t`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadTemporaryExpr {
    pub xref: XrefId,
    pub name: Option<String>,
    pub source_span: Option<ParseSourceSpan>,
}

impl ReadTemporaryExpr {
    pub const fn new(xref: XrefId) -> Self {
        Self {
            xref,
            name: None,
            source_span: None,
        }
    }

    pub fn into_expr(self) -> o::Expression {
        IrExpression::ReadTemporary(self).into_expr()
    }
}

/// Expression emitting a literal slot index once slots are allocated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotLiteralExpr {
    pub slot: SlotHandle,
    pub source_span: Option<ParseSourceSpan>,
}

impl SlotLiteralExpr {
    pub fn new(slot: SlotHandle) -> Self {
        Self {
            slot,
            source_span: None,
        }
    }

    pub fn into_expr(self) -> o::Expression {
        IrExpression::SlotLiteral(self).into_expr()
    }
}

/// Branch condition expression inside a [`ConditionalOp`](super::ops::update::ConditionalOp) or [`BoundaryOp`](super::ops::update::BoundaryOp).
#[derive(Debug, Clone, PartialEq)]
pub struct ConditionalCaseExpr {
    pub expr: Option<Box<o::Expression>>,
    pub target: XrefId,
    pub target_slot: SlotHandle,
    pub alias: Option<t::Variable>,
    pub source_span: Option<ParseSourceSpan>,
}

impl ConditionalCaseExpr {
    pub fn new(
        expr: Option<o::Expression>,
        target: XrefId,
        target_slot: SlotHandle,
        alias: Option<t::Variable>,
    ) -> Self {
        Self {
            expr: expr.map(Box::new),
            target,
            target_slot,
            alias,
            source_span: None,
        }
    }

    pub fn into_expr(self) -> o::Expression {
        IrExpression::ConditionalCase(self).into_expr()
    }
}

/// Expression that will be automatically extracted to the component `consts` array.
#[derive(Debug, Clone, PartialEq)]
pub struct ConstCollectedExpr {
    pub expr: Box<o::Expression>,
    pub source_span: Option<ParseSourceSpan>,
}

impl ConstCollectedExpr {
    pub fn new(expr: o::Expression) -> Self {
        Self {
            expr: Box::new(expr),
            source_span: None,
        }
    }

    pub fn into_expr(self) -> o::Expression {
        IrExpression::ConstCollected(self).into_expr()
    }
}

/// Arrow function expression inside template IR (`ɵɵarrowFunction`).
#[derive(Debug, Clone, PartialEq)]
pub struct ArrowFunctionExpr {
    pub parameters: Vec<o::FnParam>,
    pub body: Box<o::Expression>,
    pub ops: OpList<UpdateOp>,
    pub var_offset: Option<usize>,
    pub context_name: &'static str,
    pub current_view_name: &'static str,
    pub source_span: Option<ParseSourceSpan>,
}

impl ArrowFunctionExpr {
    pub fn new(parameters: Vec<o::FnParam>, body: o::Expression) -> Self {
        let return_span = body.source_span().cloned();
        let mut ops = OpList::new();
        ops.push(UpdateOp::from(create_statement_op(o::Statement::Return(
            o::ReturnStmt::new(body.clone(), return_span, Vec::new()),
        ))));
        Self {
            parameters,
            body: Box::new(body),
            ops,
            var_offset: None,
            context_name: CONTEXT_NAME,
            current_view_name: "view",
            source_span: None,
        }
    }

    pub fn into_expr(self) -> o::Expression {
        IrExpression::ArrowFunction(self).into_expr()
    }
}

impl ConsumesVarsTrait for ArrowFunctionExpr {}

impl UsesVarOffsetTrait for ArrowFunctionExpr {
    fn var_offset(&self) -> Option<usize> {
        self.var_offset
    }
    fn set_var_offset(&mut self, offset: Option<usize>) {
        self.var_offset = offset;
    }
}

/// Placeholder for an expression invalid in its context (`ɵɵinvalid`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InvalidExpr {
    pub source_span: Option<ParseSourceSpan>,
}

impl InvalidExpr {
    pub const fn new(source_span: Option<ParseSourceSpan>) -> Self {
        Self { source_span }
    }

    pub fn into_expr(self) -> o::Expression {
        IrExpression::Invalid(self).into_expr()
    }
}

// ============================================================================
// IrExpression Enum & Output AST Bridge
// ============================================================================

/// Logical IR expression enum bridged seamlessly into [`o::Expression`] via [`o::WrappedNodeExpr`].
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum IrExpression {
    LexicalRead(LexicalReadExpr),
    Reference(ReferenceExpr),
    ForeignContent(ForeignContentExpr),
    BoundaryState(BoundaryStateExpr),
    Context(ContextExpr),
    NextContext(NextContextExpr),
    GetCurrentView(GetCurrentViewExpr),
    RestoreView(RestoreViewExpr),
    ResetView(ResetViewExpr),
    ReadVariable(ReadVariableExpr),
    PureFunction(PureFunctionExpr),
    PureFunctionParameter(PureFunctionParameterExpr),
    PipeBinding(PipeBindingExpr),
    PipeBindingVariadic(PipeBindingVariadicExpr),
    SafePropertyRead(SafePropertyReadExpr),
    SafeKeyedRead(SafeKeyedReadExpr),
    SafeNavigationMigration(SafeNavigationMigrationExpr),
    SafeTernary(SafeTernaryExpr),
    Empty(EmptyExpr),
    AssignTemporary(AssignTemporaryExpr),
    ReadTemporary(ReadTemporaryExpr),
    SlotLiteral(SlotLiteralExpr),
    ConditionalCase(ConditionalCaseExpr),
    ConstCollected(ConstCollectedExpr),
    TwoWayBindingSet(TwoWayBindingSetExpr),
    ContextLetReference(ContextLetReferenceExpr),
    StoreLet(StoreLetExpr),
    TrackContext(TrackContextExpr),
    ArrowFunction(ArrowFunctionExpr),
    Invalid(InvalidExpr),
}

impl IrExpression {
    pub const fn kind(&self) -> ExpressionKind {
        match self {
            Self::LexicalRead(_) => ExpressionKind::LexicalRead,
            Self::Reference(_) => ExpressionKind::Reference,
            Self::ForeignContent(_) => ExpressionKind::ForeignContent,
            Self::BoundaryState(_) => ExpressionKind::BoundaryState,
            Self::Context(_) => ExpressionKind::Context,
            Self::NextContext(_) => ExpressionKind::NextContext,
            Self::GetCurrentView(_) => ExpressionKind::GetCurrentView,
            Self::RestoreView(_) => ExpressionKind::RestoreView,
            Self::ResetView(_) => ExpressionKind::ResetView,
            Self::ReadVariable(_) => ExpressionKind::ReadVariable,
            Self::PureFunction(_) => ExpressionKind::PureFunctionExpr,
            Self::PureFunctionParameter(_) => ExpressionKind::PureFunctionParameterExpr,
            Self::PipeBinding(_) => ExpressionKind::PipeBinding,
            Self::PipeBindingVariadic(_) => ExpressionKind::PipeBindingVariadic,
            Self::SafePropertyRead(_) => ExpressionKind::SafePropertyRead,
            Self::SafeKeyedRead(_) => ExpressionKind::SafeKeyedRead,
            Self::SafeNavigationMigration(_) => ExpressionKind::SafeNavigationMigration,
            Self::SafeTernary(_) => ExpressionKind::SafeTernaryExpr,
            Self::Empty(_) => ExpressionKind::EmptyExpr,
            Self::AssignTemporary(_) => ExpressionKind::AssignTemporaryExpr,
            Self::ReadTemporary(_) => ExpressionKind::ReadTemporaryExpr,
            Self::SlotLiteral(_) => ExpressionKind::SlotLiteralExpr,
            Self::ConditionalCase(_) => ExpressionKind::ConditionalCase,
            Self::ConstCollected(_) => ExpressionKind::ConstCollected,
            Self::TwoWayBindingSet(_) => ExpressionKind::TwoWayBindingSet,
            Self::ContextLetReference(_) => ExpressionKind::ContextLetReference,
            Self::StoreLet(_) => ExpressionKind::StoreLet,
            Self::TrackContext(_) => ExpressionKind::TrackContext,
            Self::ArrowFunction(_) => ExpressionKind::ArrowFunction,
            Self::Invalid(_) => ExpressionKind::InvalidExpr,
        }
    }

    pub fn source_span(&self) -> Option<&ParseSourceSpan> {
        match self {
            Self::LexicalRead(e) => e.source_span.as_ref(),
            Self::Reference(e) => e.source_span.as_ref(),
            Self::ForeignContent(e) => e.source_span.as_ref(),
            Self::BoundaryState(e) => e.source_span.as_ref(),
            Self::Context(e) => e.source_span.as_ref(),
            Self::NextContext(e) => e.source_span.as_ref(),
            Self::GetCurrentView(e) => e.source_span.as_ref(),
            Self::RestoreView(e) => e.source_span.as_ref(),
            Self::ResetView(e) => e.source_span.as_ref(),
            Self::ReadVariable(e) => e.source_span.as_ref(),
            Self::PureFunction(e) => e.source_span.as_ref(),
            Self::PureFunctionParameter(e) => e.source_span.as_ref(),
            Self::PipeBinding(e) => e.source_span.as_ref(),
            Self::PipeBindingVariadic(e) => e.source_span.as_ref(),
            Self::SafePropertyRead(e) => e.source_span.as_ref(),
            Self::SafeKeyedRead(e) => e.source_span.as_ref(),
            Self::SafeNavigationMigration(e) => e.source_span.as_ref(),
            Self::SafeTernary(e) => e.source_span.as_ref(),
            Self::Empty(e) => e.source_span.as_ref(),
            Self::AssignTemporary(e) => e.source_span.as_ref(),
            Self::ReadTemporary(e) => e.source_span.as_ref(),
            Self::SlotLiteral(e) => e.source_span.as_ref(),
            Self::ConditionalCase(e) => e.source_span.as_ref(),
            Self::ConstCollected(e) => e.source_span.as_ref(),
            Self::TwoWayBindingSet(e) => e.source_span.as_ref(),
            Self::ContextLetReference(e) => e.source_span.as_ref(),
            Self::StoreLet(e) => Some(&e.source_span),
            Self::TrackContext(e) => e.source_span.as_ref(),
            Self::ArrowFunction(e) => e.source_span.as_ref(),
            Self::Invalid(e) => e.source_span.as_ref(),
        }
    }

    pub fn as_depends_on_slot_context(&self) -> Option<&dyn DependsOnSlotContextOpTrait> {
        match self {
            Self::StoreLet(e) => Some(e),
            _ => None,
        }
    }

    pub fn as_uses_var_offset(&self) -> Option<&dyn UsesVarOffsetTrait> {
        match self {
            Self::PureFunction(e) => Some(e),
            Self::PipeBinding(e) => Some(e),
            Self::PipeBindingVariadic(e) => Some(e),
            Self::ArrowFunction(e) => Some(e),
            _ => None,
        }
    }

    pub fn as_uses_var_offset_mut(&mut self) -> Option<&mut dyn UsesVarOffsetTrait> {
        match self {
            Self::PureFunction(e) => Some(e),
            Self::PipeBinding(e) => Some(e),
            Self::PipeBindingVariadic(e) => Some(e),
            Self::ArrowFunction(e) => Some(e),
            _ => None,
        }
    }

    /// Wraps this [`IrExpression`] into an Output AST [`o::Expression`] (`WrappedNodeExpr`).
    pub fn into_expr(self) -> o::Expression {
        let span = self.source_span().cloned();
        o::Expression::WrappedNode(o::WrappedNodeExpr::from_wrapped(
            o::WrappedNode::new_ir(self),
            None,
            span,
            Vec::new(),
        ))
    }

    /// Structural equivalence check matching `ExpressionBase.isEquivalent` in TypeScript.
    pub fn is_equivalent(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::LexicalRead(a), Self::LexicalRead(b)) => a.name == b.name,
            (Self::Reference(a), Self::Reference(b)) => a.target == b.target,
            (Self::ForeignContent(a), Self::ForeignContent(b)) => {
                a.children_view_xref == b.children_view_xref
                    && a.foreign_component_const_index == b.foreign_component_const_index
            }
            (Self::BoundaryState(a), Self::BoundaryState(b)) => a.xref == b.xref,
            (Self::StoreLet(a), Self::StoreLet(b)) => {
                a.target == b.target && ir_expr_is_equivalent(&a.value, &b.value)
            }
            (Self::ContextLetReference(a), Self::ContextLetReference(b)) => a.target == b.target,
            (Self::Context(a), Self::Context(b)) => a.view == b.view,
            (Self::TrackContext(a), Self::TrackContext(b)) => a.view == b.view,
            (Self::NextContext(a), Self::NextContext(b)) => a.steps == b.steps,
            (Self::GetCurrentView(_), Self::GetCurrentView(_))
            | (Self::Empty(_), Self::Empty(_))
            | (Self::Invalid(_), Self::Invalid(_)) => true,
            (Self::RestoreView(a), Self::RestoreView(b)) => match (&a.view, &b.view) {
                (RestoreViewTarget::View(x), RestoreViewTarget::View(y)) => x == y,
                (RestoreViewTarget::Dynamic(x), RestoreViewTarget::Dynamic(y)) => {
                    ir_expr_is_equivalent(x, y)
                }
                _ => false,
            },
            (Self::ResetView(a), Self::ResetView(b)) => ir_expr_is_equivalent(&a.expr, &b.expr),
            (Self::TwoWayBindingSet(a), Self::TwoWayBindingSet(b)) => {
                ir_expr_is_equivalent(&a.target, &b.target)
                    && ir_expr_is_equivalent(&a.value, &b.value)
            }
            (Self::ReadVariable(a), Self::ReadVariable(b)) => a.xref == b.xref,
            (Self::PureFunction(a), Self::PureFunction(b)) => {
                a.args.len() == b.args.len()
                    && match (&a.body, &b.body) {
                        (Some(ba), Some(bb)) => ir_expr_is_equivalent(ba, bb),
                        _ => false,
                    }
                    && a.args
                        .iter()
                        .zip(b.args.iter())
                        .all(|(x, y)| ir_expr_is_equivalent(x, y))
            }
            (Self::PureFunctionParameter(a), Self::PureFunctionParameter(b)) => a.index == b.index,
            (Self::SafeNavigationMigration(a), Self::SafeNavigationMigration(b)) => {
                ir_expr_is_equivalent(&a.expr, &b.expr)
            }
            (Self::ReadTemporary(a), Self::ReadTemporary(b)) => a.xref == b.xref,
            (Self::SlotLiteral(a), Self::SlotLiteral(b)) => a.slot.ptr_eq(&b.slot) || a.slot == b.slot,
            (Self::ConditionalCase(a), Self::ConditionalCase(b)) => match (&a.expr, &b.expr) {
                (None, None) => true,
                (Some(x), Some(y)) => ir_expr_is_equivalent(x, y),
                _ => false,
            },
            (Self::ConstCollected(a), Self::ConstCollected(b)) => {
                ir_expr_is_equivalent(&a.expr, &b.expr)
            }
            (Self::ArrowFunction(a), Self::ArrowFunction(b)) => {
                o::are_all_equivalent(&a.parameters, &b.parameters)
                    && ir_expr_is_equivalent(&a.body, &b.body)
            }
            // PipeBinding, PipeBindingVariadic, SafePropertyRead, SafeKeyedRead, SafeTernary,
            // AssignTemporary return false in TypeScript.
            _ => false,
        }
    }

    /// Constant check matching `ExpressionBase.isConstant` in TypeScript.
    pub fn is_constant(&self) -> bool {
        match self {
            Self::PureFunctionParameter(_)
            | Self::Empty(_)
            | Self::SlotLiteral(_)
            | Self::ConditionalCase(_)
            | Self::Invalid(_) => true,
            Self::SafeNavigationMigration(e) => ir_expr_is_constant(&e.expr),
            Self::ConstCollected(e) => ir_expr_is_constant(&e.expr),
            _ => false,
        }
    }

    /// Transforms child expressions inside this [`IrExpression`] (`transformInternalExpressions`).
    pub fn transform_internal_expressions<F>(&mut self, transform: &mut F, flags: VisitorContextFlag)
    where
        F: FnMut(o::Expression, VisitorContextFlag) -> o::Expression,
    {
        match self {
            Self::StoreLet(e) => {
                *e.value =
                    transform_expressions_in_expression(take_expr(&mut e.value), transform, flags);
            }
            Self::RestoreView(e) => {
                if let RestoreViewTarget::Dynamic(expr) = &mut e.view {
                    **expr =
                        transform_expressions_in_expression(take_expr(expr), transform, flags);
                }
            }
            Self::ResetView(e) => {
                *e.expr =
                    transform_expressions_in_expression(take_expr(&mut e.expr), transform, flags);
            }
            Self::TwoWayBindingSet(e) => {
                *e.target =
                    transform_expressions_in_expression(take_expr(&mut e.target), transform, flags);
                *e.value =
                    transform_expressions_in_expression(take_expr(&mut e.value), transform, flags);
            }
            Self::PureFunction(e) => {
                if let Some(body) = &mut e.body {
                    **body = transform_expressions_in_expression(
                        take_expr(body),
                        transform,
                        flags | VisitorContextFlag::InChildOperation,
                    );
                } else if let Some(fn_ref) = &mut e.fn_ref {
                    **fn_ref =
                        transform_expressions_in_expression(take_expr(fn_ref), transform, flags);
                }
                for arg in &mut e.args {
                    *arg = transform_expressions_in_expression(take_expr(arg), transform, flags);
                }
            }
            Self::PipeBinding(e) => {
                for arg in &mut e.args {
                    *arg = transform_expressions_in_expression(take_expr(arg), transform, flags);
                }
            }
            Self::PipeBindingVariadic(e) => {
                *e.args =
                    transform_expressions_in_expression(take_expr(&mut e.args), transform, flags);
            }
            Self::SafePropertyRead(e) => {
                *e.receiver = transform_expressions_in_expression(
                    take_expr(&mut e.receiver),
                    transform,
                    flags,
                );
            }
            Self::SafeKeyedRead(e) => {
                *e.receiver = transform_expressions_in_expression(
                    take_expr(&mut e.receiver),
                    transform,
                    flags,
                );
                *e.index =
                    transform_expressions_in_expression(take_expr(&mut e.index), transform, flags);
            }
            Self::SafeNavigationMigration(e) => {
                *e.expr = transform_expressions_in_expression(
                    take_expr(&mut e.expr),
                    transform,
                    flags | VisitorContextFlag::InSafeNavigationMigration,
                );
            }
            Self::SafeTernary(e) => {
                *e.guard =
                    transform_expressions_in_expression(take_expr(&mut e.guard), transform, flags);
                *e.expr =
                    transform_expressions_in_expression(take_expr(&mut e.expr), transform, flags);
            }
            Self::AssignTemporary(e) => {
                *e.expr =
                    transform_expressions_in_expression(take_expr(&mut e.expr), transform, flags);
            }
            Self::ConditionalCase(e) => {
                if let Some(case_expr) = &mut e.expr {
                    **case_expr =
                        transform_expressions_in_expression(take_expr(case_expr), transform, flags);
                }
            }
            Self::ConstCollected(e) => {
                *e.expr = transform(take_expr(&mut e.expr), flags);
            }
            Self::ArrowFunction(e) => {
                let inner_flags = flags
                    | VisitorContextFlag::InChildOperation
                    | VisitorContextFlag::InArrowFunctionOperation;
                e.ops.for_each_mut(|op| {
                    transform_expressions_in_update_op(op, transform, inner_flags);
                });
            }
            Self::LexicalRead(_)
            | Self::Reference(_)
            | Self::ForeignContent(_)
            | Self::BoundaryState(_)
            | Self::Context(_)
            | Self::TrackContext(_)
            | Self::NextContext(_)
            | Self::GetCurrentView(_)
            | Self::ReadVariable(_)
            | Self::PureFunctionParameter(_)
            | Self::Empty(_)
            | Self::ReadTemporary(_)
            | Self::SlotLiteral(_)
            | Self::ContextLetReference(_)
            | Self::Invalid(_) => {}
        }
    }

    /// Visits child expressions inside this [`IrExpression`] read-only without cloning.
    pub fn visit_internal_expressions<F>(&self, visitor: &mut F, flags: VisitorContextFlag)
    where
        F: FnMut(&o::Expression, VisitorContextFlag),
    {
        match self {
            Self::StoreLet(e) => {
                visit_expressions_in_expression(&e.value, visitor, flags);
            }
            Self::RestoreView(e) => {
                if let RestoreViewTarget::Dynamic(expr) = &e.view {
                    visit_expressions_in_expression(expr, visitor, flags);
                }
            }
            Self::ResetView(e) => {
                visit_expressions_in_expression(&e.expr, visitor, flags);
            }
            Self::TwoWayBindingSet(e) => {
                visit_expressions_in_expression(&e.target, visitor, flags);
                visit_expressions_in_expression(&e.value, visitor, flags);
            }
            Self::PureFunction(e) => {
                if let Some(body) = &e.body {
                    visit_expressions_in_expression(
                        body,
                        visitor,
                        flags | VisitorContextFlag::InChildOperation,
                    );
                } else if let Some(fn_ref) = &e.fn_ref {
                    visit_expressions_in_expression(fn_ref, visitor, flags);
                }
                for arg in &e.args {
                    visit_expressions_in_expression(arg, visitor, flags);
                }
            }
            Self::PipeBinding(e) => {
                for arg in &e.args {
                    visit_expressions_in_expression(arg, visitor, flags);
                }
            }
            Self::PipeBindingVariadic(e) => {
                visit_expressions_in_expression(&e.args, visitor, flags);
            }
            Self::SafePropertyRead(e) => {
                visit_expressions_in_expression(&e.receiver, visitor, flags);
            }
            Self::SafeKeyedRead(e) => {
                visit_expressions_in_expression(&e.receiver, visitor, flags);
                visit_expressions_in_expression(&e.index, visitor, flags);
            }
            Self::SafeNavigationMigration(e) => {
                visit_expressions_in_expression(
                    &e.expr,
                    visitor,
                    flags | VisitorContextFlag::InSafeNavigationMigration,
                );
            }
            Self::SafeTernary(e) => {
                visit_expressions_in_expression(&e.guard, visitor, flags);
                visit_expressions_in_expression(&e.expr, visitor, flags);
            }
            Self::AssignTemporary(e) => {
                visit_expressions_in_expression(&e.expr, visitor, flags);
            }
            Self::ConditionalCase(e) => {
                if let Some(case_expr) = &e.expr {
                    visit_expressions_in_expression(case_expr, visitor, flags);
                }
            }
            Self::ConstCollected(e) => {
                visitor(&e.expr, flags);
            }
            Self::ArrowFunction(e) => {
                let inner_flags = flags
                    | VisitorContextFlag::InChildOperation
                    | VisitorContextFlag::InArrowFunctionOperation;
                for op in &e.ops {
                    visit_expressions_in_update_op_with_flags(op, visitor, inner_flags);
                }
            }
            Self::LexicalRead(_)
            | Self::Reference(_)
            | Self::ForeignContent(_)
            | Self::BoundaryState(_)
            | Self::Context(_)
            | Self::TrackContext(_)
            | Self::NextContext(_)
            | Self::GetCurrentView(_)
            | Self::ReadVariable(_)
            | Self::PureFunctionParameter(_)
            | Self::Empty(_)
            | Self::ReadTemporary(_)
            | Self::SlotLiteral(_)
            | Self::ContextLetReference(_)
            | Self::Invalid(_) => {}
        }
    }
}

macro_rules! impl_from_ir_expr {
    ($($variant:ident($ty:ty)),* $(,)?) => {
        $(
            impl From<$ty> for IrExpression {
                fn from(e: $ty) -> Self {
                    Self::$variant(e)
                }
            }

            impl From<$ty> for o::Expression {
                fn from(e: $ty) -> Self {
                    IrExpression::$variant(e).into_expr()
                }
            }
        )*
    };
}

impl_from_ir_expr!(
    LexicalRead(LexicalReadExpr),
    Reference(ReferenceExpr),
    ForeignContent(ForeignContentExpr),
    BoundaryState(BoundaryStateExpr),
    Context(ContextExpr),
    NextContext(NextContextExpr),
    GetCurrentView(GetCurrentViewExpr),
    RestoreView(RestoreViewExpr),
    ResetView(ResetViewExpr),
    ReadVariable(ReadVariableExpr),
    PureFunction(PureFunctionExpr),
    PureFunctionParameter(PureFunctionParameterExpr),
    PipeBinding(PipeBindingExpr),
    PipeBindingVariadic(PipeBindingVariadicExpr),
    SafePropertyRead(SafePropertyReadExpr),
    SafeKeyedRead(SafeKeyedReadExpr),
    SafeNavigationMigration(SafeNavigationMigrationExpr),
    SafeTernary(SafeTernaryExpr),
    Empty(EmptyExpr),
    AssignTemporary(AssignTemporaryExpr),
    ReadTemporary(ReadTemporaryExpr),
    SlotLiteral(SlotLiteralExpr),
    ConditionalCase(ConditionalCaseExpr),
    ConstCollected(ConstCollectedExpr),
    TwoWayBindingSet(TwoWayBindingSetExpr),
    ContextLetReference(ContextLetReferenceExpr),
    StoreLet(StoreLetExpr),
    TrackContext(TrackContextExpr),
    ArrowFunction(ArrowFunctionExpr),
    Invalid(InvalidExpr),
);

impl From<IrExpression> for o::Expression {
    fn from(expr: IrExpression) -> Self {
        expr.into_expr()
    }
}

// ============================================================================
// IR / Output AST Inspection & Transformation Helpers
// ============================================================================

/// Returns `true` if `expr` is an [`o::Expression`] wrapping a logical [`IrExpression`].
#[inline]
pub fn is_ir_expression(expr: &o::Expression) -> bool {
    as_ir_expression(expr).is_some()
}

/// Downcasts an [`o::WrappedNodeExpr`] to `&IrExpression` if it wraps an IR expression.
#[inline]
fn as_ir_expression_wrapped(wrapped: &o::WrappedNodeExpr) -> Option<&IrExpression> {
    wrapped.node.as_ir()
}

/// Downcasts an [`o::Expression`] to `&IrExpression` if it wraps an IR expression.
#[inline]
pub fn as_ir_expression(expr: &o::Expression) -> Option<&IrExpression> {
    let o::Expression::WrappedNode(wrapped) = expr else {
        return None;
    };
    wrapped.node.as_ir()
}

/// Mutably downcasts an [`o::Expression`] to `&mut IrExpression` in place without cloning.
#[inline]
pub fn as_ir_expression_mut(expr: &mut o::Expression) -> Option<&mut IrExpression> {
    let o::Expression::WrappedNode(wrapped) = expr else {
        return None;
    };
    wrapped.node.as_ir_mut()
}

#[inline]
fn take_expr(slot: &mut o::Expression) -> o::Expression {
    std::mem::replace(slot, o::NULL_EXPR)
}

/// Extracts an owned [`IrExpression`] from `expr` without cloning, or returns `Err(expr)` if not
/// an IR expression.
#[inline]
pub fn unwrap_ir_expression(expr: o::Expression) -> Result<IrExpression, o::Expression> {
    match expr {
        o::Expression::WrappedNode(wrapped) => match wrapped.node.into_ir() {
            Ok(ir_box) => Ok(*ir_box),
            Err(node) => Err(o::Expression::WrappedNode(o::WrappedNodeExpr {
                node,
                r#type: wrapped.r#type,
                source_span: wrapped.source_span,
                leading_comments: wrapped.leading_comments,
            })),
        },
        other => Err(other),
    }
}

/// Checks whether `expr` is a string literal (`LiteralExpr` with `LiteralValue::String`).
pub fn is_string_literal(expr: &o::Expression) -> bool {
    matches!(
        expr,
        o::Expression::Literal(lit) if matches!(lit.value, o::LiteralValue::String(_))
    )
}

/// Equivalence check for [`o::Expression`] trees that may contain [`IrExpression`] nodes.
pub fn ir_expr_is_equivalent(a: &o::Expression, b: &o::Expression) -> bool {
    if let (Some(ir_a), Some(ir_b)) = (as_ir_expression(a), as_ir_expression(b)) {
        return ir_a.is_equivalent(ir_b);
    }
    match (a, b) {
        (o::Expression::BinaryOperator(x), o::Expression::BinaryOperator(y)) => {
            x.operator == y.operator
                && ir_expr_is_equivalent(&x.lhs, &y.lhs)
                && ir_expr_is_equivalent(&x.rhs, &y.rhs)
        }
        (o::Expression::UnaryOperator(x), o::Expression::UnaryOperator(y)) => {
            x.operator == y.operator
                && x.is_prefix == y.is_prefix
                && ir_expr_is_equivalent(&x.expr, &y.expr)
        }
        (o::Expression::ReadProp(x), o::Expression::ReadProp(y)) => {
            x.name == y.name
                && x.is_optional == y.is_optional
                && ir_expr_is_equivalent(&x.receiver, &y.receiver)
        }
        (o::Expression::ReadKey(x), o::Expression::ReadKey(y)) => {
            x.is_optional == y.is_optional
                && ir_expr_is_equivalent(&x.receiver, &y.receiver)
                && ir_expr_is_equivalent(&x.index, &y.index)
        }
        (o::Expression::InvokeFunction(x), o::Expression::InvokeFunction(y)) => {
            x.pure == y.pure
                && ir_expr_is_equivalent(&x.fn_expr, &y.fn_expr)
                && o::are_all_equivalent_predicate(&x.args, &y.args, ir_expr_is_equivalent)
        }
        (o::Expression::LiteralArray(x), o::Expression::LiteralArray(y)) => {
            o::are_all_equivalent_predicate(&x.entries, &y.entries, ir_expr_is_equivalent)
        }
        (o::Expression::Conditional(x), o::Expression::Conditional(y)) => {
            ir_expr_is_equivalent(&x.condition, &y.condition)
                && ir_expr_is_equivalent(&x.true_case, &y.true_case)
                && match (&x.false_case, &y.false_case) {
                    (Some(fx), Some(fy)) => ir_expr_is_equivalent(fx, fy),
                    (None, None) => true,
                    _ => false,
                }
        }
        (o::Expression::Not(x), o::Expression::Not(y)) => {
            ir_expr_is_equivalent(&x.condition, &y.condition)
        }
        (o::Expression::Parenthesized(x), o::Expression::Parenthesized(y)) => {
            ir_expr_is_equivalent(&x.expr, &y.expr)
        }
        _ => a.is_equivalent(b),
    }
}

/// Constant check for [`o::Expression`] trees that may contain [`IrExpression`] nodes.
pub fn ir_expr_is_constant(expr: &o::Expression) -> bool {
    if let Some(ir_expr) = as_ir_expression(expr) {
        return ir_expr.is_constant();
    }
    match expr {
        o::Expression::Typeof(e) => ir_expr_is_constant(&e.expr),
        o::Expression::Void(e) => ir_expr_is_constant(&e.expr),
        o::Expression::Parenthesized(e) => ir_expr_is_constant(&e.expr),
        o::Expression::SpreadElement(e) => ir_expr_is_constant(&e.expression),
        o::Expression::LiteralArray(e) => e.entries.iter().all(ir_expr_is_constant),
        o::Expression::LiteralMap(e) => e.entries.iter().all(|entry| match entry {
            o::LiteralMapEntry::Property(p) => ir_expr_is_constant(&p.value),
            o::LiteralMapEntry::Spread(s) => ir_expr_is_constant(&s.expression),
        }),
        _ => expr.is_constant(),
    }
}

fn transform_expressions_in_interpolation<F>(
    interpolation: &mut Interpolation,
    transform: &mut F,
    flags: VisitorContextFlag,
) where
    F: FnMut(o::Expression, VisitorContextFlag) -> o::Expression,
{
    for expr in &mut interpolation.expressions {
        *expr = transform_expressions_in_expression(take_expr(expr), transform, flags);
    }
}

fn transform_binding_expression<F>(
    binding_expr: &mut BindingExpression,
    transform: &mut F,
    flags: VisitorContextFlag,
) where
    F: FnMut(o::Expression, VisitorContextFlag) -> o::Expression,
{
    match binding_expr {
        BindingExpression::Interpolation(interp) => {
            transform_expressions_in_interpolation(interp, transform, flags);
        }
        BindingExpression::Expression(expr) => {
            *expr = transform_expressions_in_expression(take_expr(expr), transform, flags);
        }
    }
}

fn visit_expressions_in_interpolation<F>(
    interpolation: &Interpolation,
    visitor: &mut F,
    flags: VisitorContextFlag,
) where
    F: FnMut(&o::Expression, VisitorContextFlag),
{
    for expr in &interpolation.expressions {
        visit_expressions_in_expression(expr, visitor, flags);
    }
}

fn visit_binding_expression<F>(
    binding_expr: &BindingExpression,
    visitor: &mut F,
    flags: VisitorContextFlag,
) where
    F: FnMut(&o::Expression, VisitorContextFlag),
{
    match binding_expr {
        BindingExpression::Interpolation(interp) => {
            visit_expressions_in_interpolation(interp, visitor, flags);
        }
        BindingExpression::Expression(expr) => {
            visit_expressions_in_expression(expr, visitor, flags);
        }
    }
}

/// Transforms all expressions in a [`CreateOp`] in-place using `transform`.
pub fn transform_expressions_in_create_op<F>(
    op: &mut CreateOp,
    transform: &mut F,
    flags: VisitorContextFlag,
) where
    F: FnMut(o::Expression, VisitorContextFlag) -> o::Expression,
{
    match op {
        CreateOp::Statement(s) => {
            transform_expressions_in_statement(&mut s.statement, transform, flags);
        }
        CreateOp::Variable(v) => {
            v.initializer =
                transform_expressions_in_expression(take_expr(&mut v.initializer), transform, flags);
        }
        CreateOp::AnimationString(a) => {
            transform_binding_expression(&mut a.expression, transform, flags);
        }
        CreateOp::Animation(a) => {
            let child_flags = flags | VisitorContextFlag::InChildOperation;
            a.handler_ops.for_each_mut(|inner| {
                transform_expressions_in_update_op(inner, transform, child_flags);
            });
        }
        CreateOp::AnimationListener(l) => {
            let child_flags = flags | VisitorContextFlag::InChildOperation;
            l.handler_ops.for_each_mut(|inner| {
                transform_expressions_in_update_op(inner, transform, child_flags);
            });
        }
        CreateOp::Listener(l) => {
            let child_flags = flags | VisitorContextFlag::InChildOperation;
            l.handler_ops.for_each_mut(|inner| {
                transform_expressions_in_update_op(inner, transform, child_flags);
            });
        }
        CreateOp::TwoWayListener(l) => {
            let child_flags = flags | VisitorContextFlag::InChildOperation;
            l.handler_ops.for_each_mut(|inner| {
                transform_expressions_in_update_op(inner, transform, child_flags);
            });
        }
        CreateOp::ExtractedAttribute(attr) => {
            if let Some(expr) = &mut attr.expression {
                *expr = transform_expressions_in_expression(take_expr(expr), transform, flags);
            }
            if let Some(tv) = &mut attr.trusted_value_fn {
                *tv = transform_expressions_in_expression(take_expr(tv), transform, flags);
            }
        }
        CreateOp::RepeaterCreate(rep) => {
            if let Some(track_ops) = &mut rep.track_by_ops {
                let child_flags = flags | VisitorContextFlag::InChildOperation;
                track_ops.for_each_mut(|inner| {
                    transform_expressions_in_update_op(inner, transform, child_flags);
                });
            } else {
                rep.track =
                    transform_expressions_in_expression(take_expr(&mut rep.track), transform, flags);
            }
            if let Some(track_fn) = &mut rep.track_by_fn {
                *track_fn =
                    transform_expressions_in_expression(take_expr(track_fn), transform, flags);
            }
        }
        CreateOp::Defer(d) => {
            if let Some(lc) = &mut d.loading_config {
                *lc = transform_expressions_in_expression(take_expr(lc), transform, flags);
            }
            if let Some(pc) = &mut d.placeholder_config {
                *pc = transform_expressions_in_expression(take_expr(pc), transform, flags);
            }
            if let Some(rf) = &mut d.resolver_fn {
                *rf = transform_expressions_in_expression(take_expr(rf), transform, flags);
            }
        }
        CreateOp::I18nMessage(msg) => {
            for (_, expr) in &mut msg.params {
                *expr = transform_expressions_in_expression(take_expr(expr), transform, flags);
            }
            for (_, expr) in &mut msg.postprocessing_params {
                *expr = transform_expressions_in_expression(take_expr(expr), transform, flags);
            }
        }
        CreateOp::ForeignComponent(fc) => {
            for (_, expr) in &mut fc.props {
                *expr = transform_expressions_in_expression(take_expr(expr), transform, flags);
            }
        }
        CreateOp::ListEnd(_)
        | CreateOp::Element(_)
        | CreateOp::ElementStart(_)
        | CreateOp::ElementEnd(_)
        | CreateOp::Container(_)
        | CreateOp::ContainerStart(_)
        | CreateOp::ContainerEnd(_)
        | CreateOp::Template(_)
        | CreateOp::EnableBindings(_)
        | CreateOp::DisableBindings(_)
        | CreateOp::Text(_)
        | CreateOp::Pipe(_)
        | CreateOp::Namespace(_)
        | CreateOp::ProjectionDef(_)
        | CreateOp::EnableIncrementalHydrationRuntime(_)
        | CreateOp::Projection(_)
        | CreateOp::Content(_)
        | CreateOp::DeferOn(_)
        | CreateOp::ConditionalCreate(_)
        | CreateOp::ConditionalBranchCreate(_)
        | CreateOp::I18n(_)
        | CreateOp::I18nStart(_)
        | CreateOp::I18nEnd(_)
        | CreateOp::IcuStart(_)
        | CreateOp::IcuEnd(_)
        | CreateOp::IcuPlaceholder(_)
        | CreateOp::I18nContext(_)
        | CreateOp::I18nAttributes(_)
        | CreateOp::DeclareLet(_)
        | CreateOp::SourceLocation(_)
        | CreateOp::ControlCreate(_)
        | CreateOp::BoundaryCreate(_)
        | CreateOp::BoundaryErrorCreate(_) => {}
    }
}

/// Transforms all expressions in an [`UpdateOp`] in-place using `transform`.
pub fn transform_expressions_in_update_op<F>(
    op: &mut UpdateOp,
    transform: &mut F,
    flags: VisitorContextFlag,
) where
    F: FnMut(o::Expression, VisitorContextFlag) -> o::Expression,
{
    match op {
        UpdateOp::StyleProp(s) => {
            transform_binding_expression(&mut s.expression, transform, flags);
        }
        UpdateOp::StyleMap(s) => {
            transform_binding_expression(&mut s.expression, transform, flags);
        }
        UpdateOp::ClassProp(c) => {
            c.expression =
                transform_expressions_in_expression(take_expr(&mut c.expression), transform, flags);
        }
        UpdateOp::ClassMap(c) => {
            transform_binding_expression(&mut c.expression, transform, flags);
        }
        UpdateOp::AnimationBinding(a) => {
            transform_binding_expression(&mut a.expression, transform, flags);
        }
        UpdateOp::Binding(b) => {
            transform_binding_expression(&mut b.expression, transform, flags);
        }
        UpdateOp::Property(p) => {
            transform_binding_expression(&mut p.expression, transform, flags);
            if let Some(san) = &mut p.sanitizer {
                *san = transform_expressions_in_expression(take_expr(san), transform, flags);
            }
        }
        UpdateOp::DomProperty(p) => {
            transform_binding_expression(&mut p.expression, transform, flags);
            if let Some(san) = &mut p.sanitizer {
                *san = transform_expressions_in_expression(take_expr(san), transform, flags);
            }
        }
        UpdateOp::Attribute(a) => {
            transform_binding_expression(&mut a.expression, transform, flags);
            if let Some(san) = &mut a.sanitizer {
                *san = transform_expressions_in_expression(take_expr(san), transform, flags);
            }
        }
        UpdateOp::TwoWayProperty(p) => {
            p.expression =
                transform_expressions_in_expression(take_expr(&mut p.expression), transform, flags);
            if let Some(san) = &mut p.sanitizer {
                *san = transform_expressions_in_expression(take_expr(san), transform, flags);
            }
        }
        UpdateOp::I18nExpression(e) => {
            e.expression =
                transform_expressions_in_expression(take_expr(&mut e.expression), transform, flags);
        }
        UpdateOp::InterpolateText(t) => {
            transform_expressions_in_interpolation(&mut t.interpolation, transform, flags);
        }
        UpdateOp::Statement(s) => {
            transform_expressions_in_statement(&mut s.statement, transform, flags);
        }
        UpdateOp::Variable(v) => {
            v.initializer =
                transform_expressions_in_expression(take_expr(&mut v.initializer), transform, flags);
        }
        UpdateOp::Conditional(c) => {
            for cond in &mut c.conditions {
                if let Some(expr) = &mut cond.expr {
                    **expr =
                        transform_expressions_in_expression(take_expr(expr), transform, flags);
                }
            }
            if let Some(proc_expr) = &mut c.processed {
                *proc_expr =
                    transform_expressions_in_expression(take_expr(proc_expr), transform, flags);
            }
            if let Some(ctx_val) = &mut c.context_value {
                *ctx_val =
                    transform_expressions_in_expression(take_expr(ctx_val), transform, flags);
            }
        }
        UpdateOp::Boundary(b) => {
            for cond in &mut b.conditions {
                if let Some(expr) = &mut cond.expr {
                    **expr =
                        transform_expressions_in_expression(take_expr(expr), transform, flags);
                }
            }
            if let Some(proc_expr) = &mut b.processed {
                *proc_expr =
                    transform_expressions_in_expression(take_expr(proc_expr), transform, flags);
            }
        }
        UpdateOp::Repeater(r) => {
            r.collection =
                transform_expressions_in_expression(take_expr(&mut r.collection), transform, flags);
        }
        UpdateOp::DeferWhen(w) => {
            w.expr = transform_expressions_in_expression(take_expr(&mut w.expr), transform, flags);
        }
        UpdateOp::StoreLet(s) => {
            s.value =
                transform_expressions_in_expression(take_expr(&mut s.value), transform, flags);
        }
        UpdateOp::ListEnd(_) | UpdateOp::Advance(_) | UpdateOp::I18nApply(_) | UpdateOp::Control(_) => {}
    }
}

/// Visits all expressions in a [`CreateOp`] read-only without cloning.
pub fn visit_expressions_in_create_op<F>(op: &CreateOp, mut visitor: F)
where
    F: FnMut(&o::Expression, VisitorContextFlag),
{
    let flags = VisitorContextFlag::None;
    match op {
        CreateOp::Statement(s) => {
            visit_expressions_in_statement(&s.statement, &mut visitor, flags);
        }
        CreateOp::Variable(v) => {
            visit_expressions_in_expression(&v.initializer, &mut visitor, flags);
        }
        CreateOp::AnimationString(a) => {
            visit_binding_expression(&a.expression, &mut visitor, flags);
        }
        CreateOp::Animation(a) => {
            let child_flags = flags | VisitorContextFlag::InChildOperation;
            for inner in &a.handler_ops {
                visit_expressions_in_update_op_with_flags(inner, &mut visitor, child_flags);
            }
        }
        CreateOp::AnimationListener(l) => {
            let child_flags = flags | VisitorContextFlag::InChildOperation;
            for inner in &l.handler_ops {
                visit_expressions_in_update_op_with_flags(inner, &mut visitor, child_flags);
            }
        }
        CreateOp::Listener(l) => {
            let child_flags = flags | VisitorContextFlag::InChildOperation;
            for inner in &l.handler_ops {
                visit_expressions_in_update_op_with_flags(inner, &mut visitor, child_flags);
            }
        }
        CreateOp::TwoWayListener(l) => {
            let child_flags = flags | VisitorContextFlag::InChildOperation;
            for inner in &l.handler_ops {
                visit_expressions_in_update_op_with_flags(inner, &mut visitor, child_flags);
            }
        }
        CreateOp::ExtractedAttribute(attr) => {
            if let Some(expr) = &attr.expression {
                visit_expressions_in_expression(expr, &mut visitor, flags);
            }
            if let Some(tv) = &attr.trusted_value_fn {
                visit_expressions_in_expression(tv, &mut visitor, flags);
            }
        }
        CreateOp::RepeaterCreate(rep) => {
            if let Some(track_ops) = &rep.track_by_ops {
                let child_flags = flags | VisitorContextFlag::InChildOperation;
                for inner in track_ops {
                    visit_expressions_in_update_op_with_flags(inner, &mut visitor, child_flags);
                }
            } else {
                visit_expressions_in_expression(&rep.track, &mut visitor, flags);
            }
            if let Some(track_fn) = &rep.track_by_fn {
                visit_expressions_in_expression(track_fn, &mut visitor, flags);
            }
        }
        CreateOp::Defer(d) => {
            if let Some(lc) = &d.loading_config {
                visit_expressions_in_expression(lc, &mut visitor, flags);
            }
            if let Some(pc) = &d.placeholder_config {
                visit_expressions_in_expression(pc, &mut visitor, flags);
            }
            if let Some(rf) = &d.resolver_fn {
                visit_expressions_in_expression(rf, &mut visitor, flags);
            }
        }
        CreateOp::I18nMessage(msg) => {
            for (_, expr) in &msg.params {
                visit_expressions_in_expression(expr, &mut visitor, flags);
            }
            for (_, expr) in &msg.postprocessing_params {
                visit_expressions_in_expression(expr, &mut visitor, flags);
            }
        }
        CreateOp::ForeignComponent(fc) => {
            for (_, expr) in &fc.props {
                visit_expressions_in_expression(expr, &mut visitor, flags);
            }
        }
        CreateOp::ListEnd(_)
        | CreateOp::Element(_)
        | CreateOp::ElementStart(_)
        | CreateOp::ElementEnd(_)
        | CreateOp::Container(_)
        | CreateOp::ContainerStart(_)
        | CreateOp::ContainerEnd(_)
        | CreateOp::Template(_)
        | CreateOp::EnableBindings(_)
        | CreateOp::DisableBindings(_)
        | CreateOp::Text(_)
        | CreateOp::Pipe(_)
        | CreateOp::Namespace(_)
        | CreateOp::ProjectionDef(_)
        | CreateOp::EnableIncrementalHydrationRuntime(_)
        | CreateOp::Projection(_)
        | CreateOp::Content(_)
        | CreateOp::DeferOn(_)
        | CreateOp::ConditionalCreate(_)
        | CreateOp::ConditionalBranchCreate(_)
        | CreateOp::I18n(_)
        | CreateOp::I18nStart(_)
        | CreateOp::I18nEnd(_)
        | CreateOp::IcuStart(_)
        | CreateOp::IcuEnd(_)
        | CreateOp::IcuPlaceholder(_)
        | CreateOp::I18nContext(_)
        | CreateOp::I18nAttributes(_)
        | CreateOp::DeclareLet(_)
        | CreateOp::SourceLocation(_)
        | CreateOp::ControlCreate(_)
        | CreateOp::BoundaryCreate(_)
        | CreateOp::BoundaryErrorCreate(_) => {}
    }
}

/// Visits all expressions in an [`UpdateOp`] read-only without cloning.
pub fn visit_expressions_in_update_op<F>(op: &UpdateOp, mut visitor: F)
where
    F: FnMut(&o::Expression, VisitorContextFlag),
{
    visit_expressions_in_update_op_with_flags(op, &mut visitor, VisitorContextFlag::None);
}

fn visit_expressions_in_update_op_with_flags<F>(
    op: &UpdateOp,
    visitor: &mut F,
    flags: VisitorContextFlag,
) where
    F: FnMut(&o::Expression, VisitorContextFlag),
{
    match op {
        UpdateOp::StyleProp(s) => {
            visit_binding_expression(&s.expression, visitor, flags);
        }
        UpdateOp::StyleMap(s) => {
            visit_binding_expression(&s.expression, visitor, flags);
        }
        UpdateOp::ClassProp(c) => {
            visit_expressions_in_expression(&c.expression, visitor, flags);
        }
        UpdateOp::ClassMap(c) => {
            visit_binding_expression(&c.expression, visitor, flags);
        }
        UpdateOp::AnimationBinding(a) => {
            visit_binding_expression(&a.expression, visitor, flags);
        }
        UpdateOp::Binding(b) => {
            visit_binding_expression(&b.expression, visitor, flags);
        }
        UpdateOp::Property(p) => {
            visit_binding_expression(&p.expression, visitor, flags);
            if let Some(san) = &p.sanitizer {
                visit_expressions_in_expression(san, visitor, flags);
            }
        }
        UpdateOp::DomProperty(p) => {
            visit_binding_expression(&p.expression, visitor, flags);
            if let Some(san) = &p.sanitizer {
                visit_expressions_in_expression(san, visitor, flags);
            }
        }
        UpdateOp::Attribute(a) => {
            visit_binding_expression(&a.expression, visitor, flags);
            if let Some(san) = &a.sanitizer {
                visit_expressions_in_expression(san, visitor, flags);
            }
        }
        UpdateOp::TwoWayProperty(p) => {
            visit_expressions_in_expression(&p.expression, visitor, flags);
            if let Some(san) = &p.sanitizer {
                visit_expressions_in_expression(san, visitor, flags);
            }
        }
        UpdateOp::I18nExpression(e) => {
            visit_expressions_in_expression(&e.expression, visitor, flags);
        }
        UpdateOp::InterpolateText(t) => {
            visit_expressions_in_interpolation(&t.interpolation, visitor, flags);
        }
        UpdateOp::Statement(s) => {
            visit_expressions_in_statement(&s.statement, visitor, flags);
        }
        UpdateOp::Variable(v) => {
            visit_expressions_in_expression(&v.initializer, visitor, flags);
        }
        UpdateOp::Conditional(c) => {
            for cond in &c.conditions {
                if let Some(expr) = &cond.expr {
                    visit_expressions_in_expression(expr, visitor, flags);
                }
            }
            if let Some(proc_expr) = &c.processed {
                visit_expressions_in_expression(proc_expr, visitor, flags);
            }
            if let Some(ctx_val) = &c.context_value {
                visit_expressions_in_expression(ctx_val, visitor, flags);
            }
        }
        UpdateOp::Boundary(b) => {
            for cond in &b.conditions {
                if let Some(expr) = &cond.expr {
                    visit_expressions_in_expression(expr, visitor, flags);
                }
            }
            if let Some(proc_expr) = &b.processed {
                visit_expressions_in_expression(proc_expr, visitor, flags);
            }
        }
        UpdateOp::Repeater(r) => {
            visit_expressions_in_expression(&r.collection, visitor, flags);
        }
        UpdateOp::DeferWhen(w) => {
            visit_expressions_in_expression(&w.expr, visitor, flags);
        }
        UpdateOp::StoreLet(s) => {
            visit_expressions_in_expression(&s.value, visitor, flags);
        }
        UpdateOp::ListEnd(_) | UpdateOp::Advance(_) | UpdateOp::I18nApply(_) | UpdateOp::Control(_) => {}
    }
}

/// Visits all expressions in `expr` (both Output AST and wrapped [`IrExpression`]s) bottom-up without cloning.
pub fn visit_expressions_in_expression<F>(
    expr: &o::Expression,
    visitor: &mut F,
    flags: VisitorContextFlag,
) where
    F: FnMut(&o::Expression, VisitorContextFlag),
{
    match expr {
        o::Expression::WrappedNode(wrapped) => {
            if let Some(ir_expr) = as_ir_expression_wrapped(wrapped) {
                ir_expr.visit_internal_expressions(visitor, flags);
            }
        }
        o::Expression::BinaryOperator(b) => {
            visit_expressions_in_expression(&b.lhs, visitor, flags);
            visit_expressions_in_expression(&b.rhs, visitor, flags);
        }
        o::Expression::UnaryOperator(u) => {
            visit_expressions_in_expression(&u.expr, visitor, flags);
        }
        o::Expression::ReadProp(p) => {
            visit_expressions_in_expression(&p.receiver, visitor, flags);
        }
        o::Expression::ReadKey(k) => {
            visit_expressions_in_expression(&k.receiver, visitor, flags);
            visit_expressions_in_expression(&k.index, visitor, flags);
        }
        o::Expression::WriteVar(w) => {
            visit_expressions_in_expression(&w.value, visitor, flags);
        }
        o::Expression::WriteProp(w) => {
            visit_expressions_in_expression(&w.receiver, visitor, flags);
            visit_expressions_in_expression(&w.value, visitor, flags);
        }
        o::Expression::WriteKey(w) => {
            visit_expressions_in_expression(&w.receiver, visitor, flags);
            visit_expressions_in_expression(&w.index, visitor, flags);
            visit_expressions_in_expression(&w.value, visitor, flags);
        }
        o::Expression::InvokeFunction(call) => {
            visit_expressions_in_expression(&call.fn_expr, visitor, flags);
            for arg in &call.args {
                visit_expressions_in_expression(arg, visitor, flags);
            }
        }
        o::Expression::Instantiate(inst) => {
            visit_expressions_in_expression(&inst.class_expr, visitor, flags);
            for arg in &inst.args {
                visit_expressions_in_expression(arg, visitor, flags);
            }
        }
        o::Expression::LiteralArray(arr) => {
            for entry in &arr.entries {
                visit_expressions_in_expression(entry, visitor, flags);
            }
        }
        o::Expression::LiteralMap(map) => {
            for entry in &map.entries {
                match entry {
                    o::LiteralMapEntry::Spread(s) => {
                        visit_expressions_in_expression(&s.expression, visitor, flags);
                    }
                    o::LiteralMapEntry::Property(p) => {
                        visit_expressions_in_expression(&p.value, visitor, flags);
                    }
                }
            }
        }
        o::Expression::Conditional(c) => {
            visit_expressions_in_expression(&c.condition, visitor, flags);
            visit_expressions_in_expression(&c.true_case, visitor, flags);
            if let Some(fc) = &c.false_case {
                visit_expressions_in_expression(fc, visitor, flags);
            }
        }
        o::Expression::Typeof(t) => {
            visit_expressions_in_expression(&t.expr, visitor, flags);
        }
        o::Expression::Void(v) => {
            visit_expressions_in_expression(&v.expr, visitor, flags);
        }
        o::Expression::Localized(loc) => {
            for e in &loc.expressions {
                visit_expressions_in_expression(e, visitor, flags);
            }
        }
        o::Expression::Not(n) => {
            visit_expressions_in_expression(&n.condition, visitor, flags);
        }
        o::Expression::TaggedTemplateLiteral(t) => {
            visit_expressions_in_expression(&t.tag, visitor, flags);
            for e in &t.template.expressions {
                visit_expressions_in_expression(e, visitor, flags);
            }
        }
        o::Expression::ArrowFunction(arrow) => {
            let child_flags = flags | VisitorContextFlag::InChildOperation;
            match &arrow.body {
                o::ArrowFunctionBody::Statements(stmts) => {
                    for stmt in stmts {
                        visit_expressions_in_statement(stmt, visitor, child_flags);
                    }
                }
                o::ArrowFunctionBody::Expr(body) => {
                    visit_expressions_in_expression(body, visitor, child_flags);
                }
            }
        }
        o::Expression::TemplateLiteral(tpl) => {
            for e in &tpl.expressions {
                visit_expressions_in_expression(e, visitor, flags);
            }
        }
        o::Expression::Parenthesized(p) => {
            visit_expressions_in_expression(&p.expr, visitor, flags);
        }
        o::Expression::SpreadElement(s) => {
            visit_expressions_in_expression(&s.expression, visitor, flags);
        }
        o::Expression::Comma(c) => {
            for part in &c.parts {
                visit_expressions_in_expression(part, visitor, flags);
            }
        }
        o::Expression::DynamicImport(d) => {
            if let o::DynamicImportUrl::Expr(url_expr) = &d.url {
                visit_expressions_in_expression(url_expr, visitor, flags);
            }
        }
        o::Expression::Function(f) => {
            for stmt in &f.statements {
                visit_expressions_in_statement(stmt, visitor, flags);
            }
        }
        o::Expression::ReadVar(_)
        | o::Expression::External(_)
        | o::Expression::Literal(_)
        | o::Expression::RegularExpressionLiteral(_)
        | o::Expression::TemplateLiteralElement(_)
        | o::Expression::Fixup(_) => {}
    }

    visitor(expr, flags);
}

/// Visits all expressions in `stmt` read-only without cloning.
pub fn visit_expressions_in_statement<F>(
    stmt: &o::Statement,
    visitor: &mut F,
    flags: VisitorContextFlag,
) where
    F: FnMut(&o::Expression, VisitorContextFlag),
{
    match stmt {
        o::Statement::Expression(s) => {
            visit_expressions_in_expression(&s.expr, visitor, flags);
        }
        o::Statement::Return(s) => {
            visit_expressions_in_expression(&s.value, visitor, flags);
        }
        o::Statement::DeclareVar(s) => {
            if let Some(val) = &s.value {
                visit_expressions_in_expression(val, visitor, flags);
            }
        }
        o::Statement::DeclareFunction(s) => {
            for inner in &s.statements {
                visit_expressions_in_statement(inner, visitor, flags);
            }
        }
        o::Statement::If(s) => {
            visit_expressions_in_expression(&s.condition, visitor, flags);
            for case_stmt in &s.true_case {
                visit_expressions_in_statement(case_stmt, visitor, flags);
            }
            for case_stmt in &s.false_case {
                visit_expressions_in_statement(case_stmt, visitor, flags);
            }
        }
    }
}

/// Transforms all expressions in `expr` (both Output AST and wrapped [`IrExpression`]s) bottom-up.
pub fn transform_expressions_in_expression<F>(
    mut expr: o::Expression,
    transform: &mut F,
    flags: VisitorContextFlag,
) -> o::Expression
where
    F: FnMut(o::Expression, VisitorContextFlag) -> o::Expression,
{
    let non_lhs_flags = VisitorContextFlag(flags.0 & !VisitorContextFlag::InAssignmentTarget.0);
    match &mut expr {
        o::Expression::WrappedNode(wrapped) => {
            if let Some(ir_mut) = wrapped.node.as_ir_mut() {
                ir_mut.transform_internal_expressions(transform, non_lhs_flags);
                wrapped.source_span = ir_mut.source_span().cloned();
            }
        }
        o::Expression::BinaryOperator(b) => {
            let lhs_flags = if b.is_assignment() {
                non_lhs_flags | VisitorContextFlag::InAssignmentTarget
            } else {
                non_lhs_flags
            };
            *b.lhs =
                transform_expressions_in_expression(take_expr(&mut b.lhs), transform, lhs_flags);
            *b.rhs = transform_expressions_in_expression(
                take_expr(&mut b.rhs),
                transform,
                non_lhs_flags,
            );
        }
        o::Expression::UnaryOperator(u) => {
            *u.expr =
                transform_expressions_in_expression(take_expr(&mut u.expr), transform, non_lhs_flags);
        }
        o::Expression::ReadProp(p) => {
            *p.receiver = transform_expressions_in_expression(
                take_expr(&mut p.receiver),
                transform,
                non_lhs_flags,
            );
        }
        o::Expression::ReadKey(k) => {
            *k.receiver = transform_expressions_in_expression(
                take_expr(&mut k.receiver),
                transform,
                non_lhs_flags,
            );
            *k.index = transform_expressions_in_expression(
                take_expr(&mut k.index),
                transform,
                non_lhs_flags,
            );
        }
        o::Expression::WriteVar(w) => {
            *w.value = transform_expressions_in_expression(
                take_expr(&mut w.value),
                transform,
                non_lhs_flags,
            );
        }
        o::Expression::WriteProp(w) => {
            *w.receiver = transform_expressions_in_expression(
                take_expr(&mut w.receiver),
                transform,
                non_lhs_flags,
            );
            *w.value = transform_expressions_in_expression(
                take_expr(&mut w.value),
                transform,
                non_lhs_flags,
            );
        }
        o::Expression::WriteKey(w) => {
            *w.receiver = transform_expressions_in_expression(
                take_expr(&mut w.receiver),
                transform,
                non_lhs_flags,
            );
            *w.index = transform_expressions_in_expression(
                take_expr(&mut w.index),
                transform,
                non_lhs_flags,
            );
            *w.value = transform_expressions_in_expression(
                take_expr(&mut w.value),
                transform,
                non_lhs_flags,
            );
        }
        o::Expression::InvokeFunction(call) => {
            *call.fn_expr = transform_expressions_in_expression(
                take_expr(&mut call.fn_expr),
                transform,
                non_lhs_flags,
            );
            for arg in &mut call.args {
                *arg = transform_expressions_in_expression(take_expr(arg), transform, non_lhs_flags);
            }
        }
        o::Expression::Instantiate(inst) => {
            *inst.class_expr = transform_expressions_in_expression(
                take_expr(&mut inst.class_expr),
                transform,
                non_lhs_flags,
            );
            for arg in &mut inst.args {
                *arg = transform_expressions_in_expression(take_expr(arg), transform, non_lhs_flags);
            }
        }
        o::Expression::LiteralArray(arr) => {
            for entry in &mut arr.entries {
                *entry =
                    transform_expressions_in_expression(take_expr(entry), transform, non_lhs_flags);
            }
        }
        o::Expression::LiteralMap(map) => {
            for entry in &mut map.entries {
                match entry {
                    o::LiteralMapEntry::Spread(s) => {
                        s.expression = transform_expressions_in_expression(
                            take_expr(&mut s.expression),
                            transform,
                            non_lhs_flags,
                        );
                    }
                    o::LiteralMapEntry::Property(p) => {
                        p.value = transform_expressions_in_expression(
                            take_expr(&mut p.value),
                            transform,
                            non_lhs_flags,
                        );
                    }
                }
            }
        }
        o::Expression::Conditional(c) => {
            *c.condition = transform_expressions_in_expression(
                take_expr(&mut c.condition),
                transform,
                non_lhs_flags,
            );
            *c.true_case = transform_expressions_in_expression(
                take_expr(&mut c.true_case),
                transform,
                non_lhs_flags,
            );
            if let Some(fc) = &mut c.false_case {
                **fc = transform_expressions_in_expression(take_expr(fc), transform, non_lhs_flags);
            }
        }
        o::Expression::Typeof(t) => {
            *t.expr =
                transform_expressions_in_expression(take_expr(&mut t.expr), transform, non_lhs_flags);
        }
        o::Expression::Void(v) => {
            *v.expr =
                transform_expressions_in_expression(take_expr(&mut v.expr), transform, non_lhs_flags);
        }
        o::Expression::Localized(loc) => {
            for e in &mut loc.expressions {
                *e = transform_expressions_in_expression(take_expr(e), transform, non_lhs_flags);
            }
        }
        o::Expression::Not(n) => {
            *n.condition = transform_expressions_in_expression(
                take_expr(&mut n.condition),
                transform,
                non_lhs_flags,
            );
        }
        o::Expression::TaggedTemplateLiteral(t) => {
            *t.tag =
                transform_expressions_in_expression(take_expr(&mut t.tag), transform, non_lhs_flags);
            for e in &mut t.template.expressions {
                *e = transform_expressions_in_expression(take_expr(e), transform, non_lhs_flags);
            }
        }
        o::Expression::ArrowFunction(arrow) => {
            let child_flags = non_lhs_flags | VisitorContextFlag::InChildOperation;
            match &mut arrow.body {
                o::ArrowFunctionBody::Statements(stmts) => {
                    for stmt in stmts {
                        transform_expressions_in_statement(stmt, transform, child_flags);
                    }
                }
                o::ArrowFunctionBody::Expr(body) => {
                    **body =
                        transform_expressions_in_expression(take_expr(body), transform, child_flags);
                }
            }
        }
        o::Expression::TemplateLiteral(tpl) => {
            for e in &mut tpl.expressions {
                *e = transform_expressions_in_expression(take_expr(e), transform, non_lhs_flags);
            }
        }
        o::Expression::Parenthesized(p) => {
            *p.expr = transform_expressions_in_expression(take_expr(&mut p.expr), transform, flags);
        }
        o::Expression::SpreadElement(s) => {
            *s.expression = transform_expressions_in_expression(
                take_expr(&mut s.expression),
                transform,
                non_lhs_flags,
            );
        }
        o::Expression::Comma(c) => {
            for part in &mut c.parts {
                *part =
                    transform_expressions_in_expression(take_expr(part), transform, non_lhs_flags);
            }
        }
        o::Expression::DynamicImport(d) => {
            if let o::DynamicImportUrl::Expr(url_expr) = &mut d.url {
                **url_expr = transform_expressions_in_expression(
                    take_expr(url_expr),
                    transform,
                    non_lhs_flags,
                );
            }
        }
        o::Expression::Function(f) => {
            for stmt in &mut f.statements {
                transform_expressions_in_statement(stmt, transform, non_lhs_flags);
            }
        }
        o::Expression::ReadVar(_)
        | o::Expression::External(_)
        | o::Expression::Literal(_)
        | o::Expression::RegularExpressionLiteral(_)
        | o::Expression::TemplateLiteralElement(_)
        | o::Expression::Fixup(_) => {}
    }

    transform(expr, flags)
}

/// Transforms all expressions in `stmt` in-place using `transform`.
pub fn transform_expressions_in_statement<F>(
    stmt: &mut o::Statement,
    transform: &mut F,
    flags: VisitorContextFlag,
) where
    F: FnMut(o::Expression, VisitorContextFlag) -> o::Expression,
{
    match stmt {
        o::Statement::Expression(s) => {
            s.expr = transform_expressions_in_expression(take_expr(&mut s.expr), transform, flags);
        }
        o::Statement::Return(s) => {
            s.value =
                transform_expressions_in_expression(take_expr(&mut s.value), transform, flags);
        }
        o::Statement::DeclareVar(s) => {
            if let Some(val) = &mut s.value {
                *val = transform_expressions_in_expression(take_expr(val), transform, flags);
            }
        }
        o::Statement::DeclareFunction(s) => {
            for inner in &mut s.statements {
                transform_expressions_in_statement(inner, transform, flags);
            }
        }
        o::Statement::If(s) => {
            s.condition =
                transform_expressions_in_expression(take_expr(&mut s.condition), transform, flags);
            for case_stmt in &mut s.true_case {
                transform_expressions_in_statement(case_stmt, transform, flags);
            }
            for case_stmt in &mut s.false_case {
                transform_expressions_in_statement(case_stmt, transform, flags);
            }
        }
    }
}
