//! Port of `@angular/compiler/src/typecheck/ops/`
//!
//! Reference: `_submodules/angular/packages/compiler/src/typecheck/ops/`

pub mod base;
pub mod bindings;
pub mod boundary;
pub mod codegen;
pub mod completions;
pub mod content_projection;
pub mod context;
pub mod directive_constructor;
pub mod directive_type;
pub mod element;
pub mod events;
pub mod expression;
pub mod for_block;
pub mod host;
pub mod if_block;
pub mod inputs;
pub mod intersection_observer;
pub mod let_decl;
pub mod references;
pub mod schema;
pub mod scope;
pub mod signal_forms;
pub mod switch_block;
pub mod template;
pub mod variables;

pub use base::{CircularFallback, TcbOp};
pub use bindings::{
    TcbAttrValue, TcbBoundAttribute, TcbBoundAttributeInput, TcbDirectiveInput,
    check_split_two_way_binding, get_bound_attributes, widen_ast_binding, widen_binding,
};
pub use boundary::TcbBoundaryOp;
pub use codegen::{SpanInfo, TcbExpr, declare_variable, get_statements_block};
pub use completions::TcbComponentContextCompletionOp;
pub use content_projection::TcbControlFlowContentProjectionOp;
pub use context::{Context, TcbGenericContextBehavior};
pub use directive_constructor::{TcbDirectiveCtorCircularFallbackOp, TcbDirectiveCtorOp};
pub use directive_type::{
    TcbGenericDirectiveTypeWithAnyParamsOp, TcbNonGenericDirectiveTypeOp,
};
pub use element::TcbElementOp;
pub use events::{TcbDirectiveOutputsOp, TcbUnclaimedOutputsOp};
pub use expression::{
    ExpressionResolveHooks, TcbConditionOp, TcbExpressionOp, tcb_expression,
    unwrap_writable_signal,
};
pub use for_block::TcbForOfOp;
pub use host::TcbHostElementOp;
pub use if_block::TcbIfBlockOp;
pub use inputs::{TcbDirectiveInputsOp, TcbUnclaimedInputsOp, translate_input};
pub use intersection_observer::TcbIntersectionObserverOp;
pub use let_decl::TcbLetDeclarationOp;
pub use references::{
    LocalSymbol, TcbInvalidReferenceOp, TcbReferenceOp, TcbReferenceTarget,
};
pub use schema::TcbDomSchemaCheckerOp;
pub use scope::{Scope, TcbScopedNode};
pub use signal_forms::{
    CustomFormControlType, TcbNativeFieldOp, TcbNativeRadioButtonFieldOp,
    check_unsupported_field_bindings, custom_form_control_banned_input_fields,
    expand_bound_attributes_for_field, get_custom_field_directive_type, is_form_control,
    is_native_field,
};
pub use switch_block::TcbSwitchOp;
pub use template::{TcbTemplateBodyOp, TcbTemplateContextOp};
pub use variables::{
    TcbBlockImplicitVariableOp, TcbBlockVariableOp, TcbTemplateVariableOp,
};
