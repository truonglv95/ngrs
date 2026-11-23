//! Port of `@angular/compiler/src/typecheck/`
//!
//! Reference: `_submodules/angular/packages/compiler/src/typecheck/`

pub mod api;
pub mod comments;
pub mod expression;
pub mod host_bindings;
pub mod oob;
pub mod ops;
pub mod schema;
pub mod type_check_block;

#[cfg(test)]
mod tests;

pub use api::{
    BaseInputsCache, TcbComponentMetadata, TcbDiagnosticBehavior, TcbDirectiveMetadata,
    TcbEnvironment, TcbInputMapping, TcbPipeMetadata, TcbReferenceKey, TcbReferenceMetadata,
    TcbTypeCheckBlockMetadata, TcbTypeParameter, TemplateGuardMeta, TemplateGuardType,
    TypeCheckId, TypeCheckingConfig, TypeCtorFields, TypeCtorMetadata,
};
pub use comments::{
    CommentTriviaType, ExpressionIdentifier, IGNORE_FOR_DIAGNOSTICS_MARKER,
    format_absolute_span_comment, format_expression_identifier_body, format_parse_span_comment,
    format_span_comment_body, has_expression_identifier_comment, is_ignore_for_diagnostics_comment,
    parse_directive_id_from_comment, parse_span_comment,
};
pub use expression::ast_to_tcb_expr;
pub use host_bindings::{
    HOST_BINDING_GUARD_COMMENT_TEXT, HostBindingDecorator, HostElementOwnerType,
    HostListenerDecorator, HostObjectLiteralBinding, SourceNode, StaticSourceNode,
    StaticSourceNodeKind, create_host_bindings_block_guard, create_host_element,
};
pub use oob::{
    ControlFlowProjectionNode, ElementOrTemplate, FormFieldUnsupportedNode,
    NoopOutOfBandDiagnosticRecorder, OutOfBandDiagnosticCategory, OutOfBandDiagnosticRecorder,
    ReferenceDeferredTrigger, SplitTwoWayOutputConsumer, TcbDirectiveSummary,
};
pub use ops::{Context, Scope, TcbExpr, TcbGenericContextBehavior, TcbOp};
pub use schema::{DomSchemaChecker, NoopDomSchemaChecker};
pub use type_check_block::{generate_type_check_block, generate_type_ctor_declaration_fn};
