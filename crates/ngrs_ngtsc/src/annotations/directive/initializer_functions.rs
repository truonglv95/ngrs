//! Angular signal & initializer API function descriptors and AST call recognizer
//! (`try_parse_initializer_api`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/annotations/directive/src/initializer_functions.ts`.

use tsrs_ast::{
    Kind, Node, is_arrow_function, is_block, is_call_expression, is_function_expression,
    is_identifier, is_parenthesized_expression, is_property_access_expression, is_return_statement,
};
use tsrs_core::P;

use crate::reflection::ReflectionHost;
pub use crate::validation::rules::initializer_api::{
    ALL_INITIALIZER_FNS, INPUT_INITIALIZER_FN, InitializerApiFunction, InitializerFunctionMetadata,
    MODEL_INITIALIZER_FN, OUTPUT_INITIALIZER_FNS, QUERY_INITIALIZER_FNS, REQUIRED_INITIALIZER_FNS,
    try_parse_initializer_api,
};

/// Unwraps outer `AsExpression` (`x as T`) and `ParenthesizedExpression` (`(x)`) wrappers.
///
/// Mirrors `unwrapExpression` in `@angular/compiler-cli/src/ngtsc/annotations/common/src/util.ts`.
#[inline]
pub fn unwrap_expression(mut node: P<Node>) -> P<Node> {
    while node.kind() == Kind::AsExpression || is_parenthesized_expression(node) {
        let Some(inner) = node.expression() else {
            break;
        };
        node = inner;
    }
    node
}

/// Expands the callback argument of `forwardRef(() => Target)` or `forwardRef(function() { return Target; })`.
pub fn expand_forward_ref(arg: P<Node>) -> Option<P<Node>> {
    let arg = unwrap_expression(arg);
    if !is_arrow_function(arg) && !is_function_expression(arg) {
        return None;
    }
    let body = arg.body()?;
    if is_block(body) {
        let stmts = body.statements();
        if stmts.len() != 1 {
            return None;
        }
        let stmt = stmts[0];
        if !is_return_statement(stmt) {
            return None;
        }
        stmt.expression()
    } else {
        Some(body)
    }
}

/// Unwraps a `forwardRef(() => Expr)` call imported from `@angular/core`, returning the inner
/// expression if matched.
///
/// Mirrors `tryUnwrapForwardRef` in `@angular/compiler-cli/src/ngtsc/annotations/common/src/util.ts`.
pub fn try_unwrap_forward_ref(node: P<Node>, reflector: &dyn ReflectionHost) -> Option<P<Node>> {
    try_unwrap_forward_ref_with_core(node, reflector, false)
}

/// Variant of [`try_unwrap_forward_ref`] accepting `is_core` for compiling `@angular/core` itself.
pub fn try_unwrap_forward_ref_with_core(
    node: P<Node>,
    reflector: &dyn ReflectionHost,
    is_core: bool,
) -> Option<P<Node>> {
    let node = unwrap_expression(node);
    if !is_call_expression(node) {
        return None;
    }
    let call = node.as_call_expression();
    let args = call.arguments().nodes();
    if args.len() != 1 {
        return None;
    }

    let callee = call.expression();
    let fn_id = if is_property_access_expression(callee) {
        callee.as_property_access_expression().name()
    } else {
        callee
    };
    if !is_identifier(fn_id) {
        return None;
    }

    let expr = expand_forward_ref(args[0])?;

    if is_core && fn_id.text() == "forwardRef" && reflector.get_import_of_identifier(fn_id).is_none()
    {
        return Some(expr);
    }

    let imp = reflector.get_import_of_identifier(fn_id)?;
    if imp.from != "@angular/core" || imp.name != "forwardRef" {
        return None;
    }

    Some(expr)
}
