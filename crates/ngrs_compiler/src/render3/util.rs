//! Port of `@angular/compiler/src/render3/util.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/util.ts`

use std::any::Any;
use std::fmt;

use crate::output::abstract_emitter::escape_identifier;
use crate::output::output_ast::{
    ArrowFunctionExpr, BinaryOperator, BinaryOperatorExpr, DYNAMIC_TYPE, Expression, ExternalExpr,
    ExternalReference, LeadingComment, Statement, Type, TypeModifier, TypeofExpr, WrappedNode,
    WrappedNodeExpr, expression_type, import_expr, leading_comment, literal, literal_arr,
};
use crate::render3::r3_ast::Variable;
use crate::render3::r3_identifiers::Identifiers;
use crate::util::{ParseError, ParseSourceSpan};

/// Checks whether `name` matches Angular's `IDENTIFIER_PATTERN` (`/^[$A-Z_][0-9A-Z_$]*$/i`).
pub fn is_valid_identifier(name: &str) -> bool {
    let bytes = name.as_bytes();
    let Some((&first, rest)) = bytes.split_first() else {
        return false;
    };
    let valid_start = first.is_ascii_alphabetic() || first == b'$' || first == b'_';
    if !valid_start {
        return false;
    }
    rest.iter()
        .all(|&b| b.is_ascii_alphanumeric() || b == b'$' || b == b'_')
}

/// Matches `/^let\s+([\S\s]*)/`, returning `(full_prefix_byte_len, rest)` when matched.
pub fn match_let_pattern(expr: &str) -> Option<(usize, &str)> {
    let after_let = expr.strip_prefix("let")?;
    let mut ws_len = 0usize;
    for ch in after_let.chars() {
        if ch.is_whitespace() {
            ws_len += ch.len_utf8();
        } else {
            break;
        }
    }
    if ws_len == 0 {
        return None;
    }
    let prefix_len = "let".len() + ws_len;
    Some((prefix_len, &expr[prefix_len..]))
}

/// Splits `s` into `(leading_whitespace, first_non_ws_chunk)` matching `/(\s*)(\S+)(\s*)/`.
fn split_surrounding_whitespace(s: &str) -> Option<(&str, &str)> {
    let mut ws_end = 0usize;
    for ch in s.chars() {
        if ch.is_whitespace() {
            ws_end += ch.len_utf8();
        } else {
            break;
        }
    }
    if ws_end >= s.len() {
        return None;
    }
    let mut non_ws_end = ws_end;
    for ch in s[ws_end..].chars() {
        if !ch.is_whitespace() {
            non_ws_end += ch.len_utf8();
        } else {
            break;
        }
    }
    Some((&s[..ws_end], &s[ws_end..non_ws_end]))
}

/// Parses the `let` parameter of a `@for` or `@error` block.
pub fn parse_let_parameters<F>(
    source_span: &ParseSourceSpan,
    expression: &str,
    span: &ParseSourceSpan,
    context: &mut Vec<Variable>,
    errors: &mut Vec<ParseError>,
    mut validate_let: F,
    message_prefix: &str,
    default_implicit_variable_name: Option<&str>,
) where
    F: FnMut(&str, &str, &ParseSourceSpan, &mut Vec<ParseError>, &[Variable]),
{
    let parts: Vec<&str> = expression.split(',').collect();
    let mut start_span = span.start.clone();

    for part in parts {
        let expression_parts: Vec<&str> = part.split('=').collect();
        let name = expression_parts[0].trim();
        let variable_name = if expression_parts.len() == 2 {
            expression_parts[1].trim()
        } else if expression_parts.len() == 1 {
            default_implicit_variable_name.unwrap_or("")
        } else {
            ""
        };

        if name.is_empty() || variable_name.is_empty() {
            errors.push(ParseError::new(
                source_span.clone(),
                format!(
                    "Invalid {message_prefix} \"let\" parameter. Parameter should match the pattern \"<name> = <variable name>\""
                ),
            ));
        } else if !is_valid_identifier(name) {
            errors.push(ParseError::new(
                source_span.clone(),
                "\"let\" parameter must be a valid JavaScript identifier",
            ));
        } else {
            validate_let(name, variable_name, source_span, errors, context);

            let key_span = if let Some((key_leading_ws, key_name)) =
                split_surrounding_whitespace(expression_parts[0])
            {
                ParseSourceSpan::new(
                    start_span.move_by(key_leading_ws.len() as isize),
                    start_span.move_by((key_leading_ws.len() + key_name.len()) as isize),
                )
            } else {
                span.clone()
            };

            let value_span = if expression_parts.len() == 2 {
                split_surrounding_whitespace(expression_parts[1]).map(
                    |(val_leading_ws, implicit)| {
                        let base = expression_parts[0].len() + 1 + val_leading_ws.len();
                        ParseSourceSpan::new(
                            start_span.move_by(base as isize),
                            start_span.move_by((base + implicit.len()) as isize),
                        )
                    },
                )
            } else {
                None
            };

            let variable_end = value_span
                .as_ref()
                .map_or_else(|| key_span.end.clone(), |vs| vs.end.clone());
            let variable_span = ParseSourceSpan::new(key_span.start.clone(), variable_end);
            context.push(Variable::new(
                name,
                variable_name,
                variable_span,
                key_span,
                value_span,
            ));
        }

        start_span = start_span.move_by((part.len() + 1) as isize);
    }
}

/// Wraps `r#type` as an [`ExpressionType`] with `num_params` dynamic type arguments.
pub fn type_with_parameters(r#type: Expression, num_params: usize) -> Type {
    if num_params == 0 {
        return expression_type(r#type, TypeModifier::None, None);
    }
    let params = vec![DYNAMIC_TYPE; num_params];
    expression_type(r#type, TypeModifier::None, Some(params))
}

/// Pair of value and type [`Expression`]s representing a reference to a symbol.
#[derive(Debug, Clone, PartialEq)]
pub struct R3Reference {
    pub value: Expression,
    pub r#type: Expression,
}

impl R3Reference {
    pub fn new(value: Expression, r#type: Expression) -> Self {
        Self { value, r#type }
    }
}

/// Result of compiling a Render3 code unit (component, directive, pipe, injectable, etc.).
#[derive(Debug, Clone, PartialEq)]
pub struct R3CompiledExpression {
    pub expression: Expression,
    pub r#type: Type,
    pub statements: Vec<Statement>,
}

impl R3CompiledExpression {
    pub fn new(expression: Expression, r#type: Type, statements: Vec<Statement>) -> Self {
        Self {
            expression,
            r#type,
            statements,
        }
    }
}

/// Formats a property access (`accessor.name` or `accessor['...']` when `name` is not a legal JS
/// identifier).
pub fn get_safe_property_access_string(accessor: &str, name: &str) -> String {
    let escaped_name = escape_identifier(name, false, false);
    if escaped_name != name {
        format!("{accessor}[{escaped_name}]")
    } else {
        format!("{accessor}.{name}")
    }
}

/// Wraps `expr` in `(typeof ngJitMode === "undefined" || ngJitMode) && expr`.
pub fn jit_only_guarded_expression(expr: Expression) -> Expression {
    guarded_expression("ngJitMode", expr)
}

/// Wraps `expr` in `(typeof ngDevMode === "undefined" || ngDevMode) && expr`.
pub fn dev_only_guarded_expression(expr: Expression) -> Expression {
    guarded_expression("ngDevMode", expr)
}

fn guarded_expression(guard: &str, expr: Expression) -> Expression {
    let guard_expr = Expression::External(ExternalExpr::new(
        ExternalReference::new(None::<String>, Some(guard)),
        None,
        None,
        None,
    ));
    let guard_not_defined = Expression::BinaryOperator(BinaryOperatorExpr::new(
        BinaryOperator::Identical,
        Expression::Typeof(TypeofExpr::new(guard_expr.clone())),
        literal("undefined"),
        None,
        None,
        Vec::new(),
    ));
    let guard_undefined_or_true = Expression::BinaryOperator(BinaryOperatorExpr::new(
        BinaryOperator::Or,
        guard_not_defined,
        guard_expr,
        None,
        None,
        Vec::new(),
    ));
    Expression::BinaryOperator(BinaryOperatorExpr::new(
        BinaryOperator::And,
        guard_undefined_or_true,
        expr,
        None,
        None,
        Vec::new(),
    ))
}

/// Wraps an opaque host value into an [`R3Reference`] where both `value` and `r#type` are a
/// [`WrappedNodeExpr`].
pub fn wrap_reference<T: Any + fmt::Debug + Send + Sync>(value: T) -> R3Reference {
    let wrapped = Expression::WrappedNode(WrappedNodeExpr::new(value));
    R3Reference {
        value: wrapped.clone(),
        r#type: wrapped,
    }
}

/// Wraps an existing [`WrappedNode`] into an [`R3Reference`].
pub fn wrap_reference_node(node: WrappedNode) -> R3Reference {
    let wrapped = Expression::WrappedNode(WrappedNodeExpr::from_wrapped(
        node,
        None,
        None,
        Vec::new(),
    ));
    R3Reference {
        value: wrapped.clone(),
        r#type: wrapped,
    }
}

/// Converts a slice of [`R3Reference`]s into a literal array (or `() => [...]` when
/// `should_forward_declare` is `true`).
pub fn refs_to_array(refs: &[R3Reference], should_forward_declare: bool) -> Expression {
    let values = literal_arr(refs.iter().map(|r| r.value.clone()).collect());
    if should_forward_declare {
        Expression::ArrowFunction(ArrowFunctionExpr::new(
            Vec::new(),
            values,
            Some(DYNAMIC_TYPE),
            None,
        ))
    } else {
        values
    }
}

/// Creates a `/* @ts-ignore */` multiline leading comment with a trailing newline.
pub fn ts_ignore_comment() -> LeadingComment {
    leading_comment("@ts-ignore", true, true)
}

/// Checks whether `key` contains `-` or `.`, requiring quotes in an object literal.
pub fn is_unsafe_object_key(key: &str) -> bool {
    key.contains(['-', '.'])
}

/// Specifies how a `forwardRef` has been handled in a [`MaybeForwardRefExpression`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ForwardRefHandling {
    /// The expression was not wrapped in a `forwardRef()` call in the first place.
    #[default]
    None,
    /// The expression is still wrapped in a `forwardRef()` call.
    Wrapped,
    /// The expression was wrapped in a `forwardRef()` call but has since been unwrapped.
    Unwrapped,
}

/// Describes an expression that may have been wrapped in a `forwardRef()` guard.
#[derive(Debug, Clone, PartialEq)]
pub struct MaybeForwardRefExpression<T = Expression> {
    pub expression: T,
    pub forward_ref: ForwardRefHandling,
}

impl<T> MaybeForwardRefExpression<T> {
    pub fn new(expression: T, forward_ref: ForwardRefHandling) -> Self {
        Self {
            expression,
            forward_ref,
        }
    }
}

/// Creates a [`MaybeForwardRefExpression`].
pub fn create_may_be_forward_ref_expression<T>(
    expression: T,
    forward_ref: ForwardRefHandling,
) -> MaybeForwardRefExpression<T> {
    MaybeForwardRefExpression::new(expression, forward_ref)
}

/// Alias for [`create_may_be_forward_ref_expression`].
pub fn create_maybe_forward_ref_expression<T>(
    expression: T,
    forward_ref: ForwardRefHandling,
) -> MaybeForwardRefExpression<T> {
    MaybeForwardRefExpression::new(expression, forward_ref)
}

/// Converts a [`MaybeForwardRefExpression`] to an [`Expression`], wrapping in `forwardRef(() => expr)`
/// if `forward_ref == ForwardRefHandling::Unwrapped`.
pub fn convert_from_maybe_forward_ref_expression(
    maybe: &MaybeForwardRefExpression<Expression>,
) -> Expression {
    match maybe.forward_ref {
        ForwardRefHandling::None | ForwardRefHandling::Wrapped => maybe.expression.clone(),
        ForwardRefHandling::Unwrapped => generate_forward_ref(maybe.expression.clone()),
    }
}

/// Generates `forwardRef(() => expr)`.
pub fn generate_forward_ref(expr: Expression) -> Expression {
    let closure = Expression::ArrowFunction(ArrowFunctionExpr::new(
        Vec::new(),
        expr,
        Some(DYNAMIC_TYPE),
        None,
    ));
    import_expr(Identifiers::forward_ref()).call_fn(vec![closure])
}
