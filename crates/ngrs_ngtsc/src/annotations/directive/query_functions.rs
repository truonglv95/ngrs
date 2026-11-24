//! Signal query initializer functions (`viewChild`, `viewChild.required`, `viewChildren`,
//! `contentChild`, `contentChild.required`, `contentChildren`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/annotations/directive/src/query_functions.ts`.

use ngrs_compiler::output::output_ast::{Expression, WrappedNodeExpr};
use ngrs_compiler::render3::util::{ForwardRefHandling, create_may_be_forward_ref_expression};
use ngrs_compiler::render3::view::api::{R3QueryMetadata, R3QueryPredicate};
use tsrs_ast::{
    Kind, Node, is_expression_with_type_arguments, is_identifier, is_object_literal_expression,
    is_parenthesized_expression, is_property_access_expression,
};
use tsrs_core::P;

use crate::diagnostics::{ErrorCode, FatalDiagnosticError};
use crate::imports::ImportedSymbolsTracker;
use crate::reflection::{ClassMember, ReflectionHost, reflect_object_literal};

use super::initializer_function_access::validate_access_of_initializer_api_member;
pub use super::initializer_functions::QUERY_INITIALIZER_FNS;
use super::initializer_functions::{try_parse_initializer_api, try_unwrap_forward_ref};
use super::input_output_parse_options::is_string_literal_like;

/// Recognized signal query initializer function names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum QueryFunctionName {
    ViewChild,
    ViewChildren,
    ContentChild,
    ContentChildren,
}

impl QueryFunctionName {
    /// Parses a [`QueryFunctionName`] from its `@angular/core` function export name.
    pub fn from_function_name(name: &str) -> Option<Self> {
        match name {
            "viewChild" => Some(Self::ViewChild),
            "viewChildren" => Some(Self::ViewChildren),
            "contentChild" => Some(Self::ContentChild),
            "contentChildren" => Some(Self::ContentChildren),
            _ => None,
        }
    }

    /// Returns the `@angular/core` function name string.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ViewChild => "viewChild",
            Self::ViewChildren => "viewChildren",
            Self::ContentChild => "contentChild",
            Self::ContentChildren => "contentChildren",
        }
    }

    /// Returns `true` if this is a single-result query (`viewChild` or `contentChild`).
    #[inline]
    pub const fn is_single_query(self) -> bool {
        matches!(self, Self::ViewChild | Self::ContentChild)
    }

    /// Returns `true` if this is a view query (`viewChild` or `viewChildren`).
    #[inline]
    pub const fn is_view_query(self) -> bool {
        matches!(self, Self::ViewChild | Self::ViewChildren)
    }

    /// Default `descendants` option (`true` for all signal queries except `contentChildren`).
    #[inline]
    pub const fn default_descendants(self) -> bool {
        !matches!(self, Self::ContentChildren)
    }
}

/// Parsed signal query initializer metadata.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedSignalQuery {
    /// Which query initializer function was invoked.
    pub name: QueryFunctionName,
    /// Extracted Render3 [`R3QueryMetadata`].
    pub metadata: R3QueryMetadata,
    /// Call expression AST node.
    pub call: P<Node>,
}

/// Attempts to detect and parse a signal-based query initializer (`viewChild`, `viewChildren`,
/// `contentChild`, `contentChildren`, and `.required` variants) on `member`.
///
/// Mirrors `tryParseSignalQueryFromInitializer` in `query_functions.ts`.
pub fn try_parse_signal_query_from_initializer(
    member: &ClassMember,
    reflector: &dyn ReflectionHost,
    import_tracker: &ImportedSymbolsTracker,
) -> Result<Option<ParsedSignalQuery>, FatalDiagnosticError> {
    let Some(value) = member.value else {
        return Ok(None);
    };

    let Some(query) =
        try_parse_initializer_api(QUERY_INITIALIZER_FNS, value, reflector, import_tracker)
    else {
        return Ok(None);
    };

    validate_access_of_initializer_api_member(&query, member.access_level)?;

    let Some(query_fn_name) = QueryFunctionName::from_function_name(query.api.function_name) else {
        return Ok(None);
    };

    let args = query.call.as_call_expression().arguments().nodes();
    let Some(&predicate_node) = args.first() else {
        return Err(FatalDiagnosticError::new(
            ErrorCode::ValueHasWrongType,
            query.call,
            "No locator specified.",
        ));
    };

    let options_node = args.get(1).copied();
    if let Some(opt_node) = options_node
        && !is_object_literal_expression(opt_node)
    {
        return Err(FatalDiagnosticError::new(
            ErrorCode::ValueHasWrongType,
            opt_node,
            "Argument needs to be an object literal.",
        ));
    }

    let options = options_node.map(reflect_object_literal);
    let read = match options.as_ref().and_then(|o| o.get("read").copied()) {
        Some(read_expr) => Some(parse_read_option(read_expr)?),
        None => None,
    };
    let descendants = match options.as_ref().and_then(|o| o.get("descendants").copied()) {
        Some(desc_expr) => parse_descendants_option(desc_expr)?,
        None => query_fn_name.default_descendants(),
    };

    Ok(Some(ParsedSignalQuery {
        name: query_fn_name,
        call: query.call,
        metadata: R3QueryMetadata {
            is_signal: true,
            property_name: member.name.clone(),
            r#static: false,
            emit_distinct_changes_only: true,
            predicate: parse_locator(predicate_node, reflector),
            first: query_fn_name.is_single_query(),
            read,
            descendants,
        },
    }))
}

fn parse_locator(expression: P<Node>, reflector: &dyn ReflectionHost) -> R3QueryPredicate {
    let unwrapped = try_unwrap_forward_ref(expression, reflector);
    let target = unwrapped.unwrap_or(expression);

    if is_string_literal_like(target) {
        return R3QueryPredicate::Selectors(vec![target.text().to_owned()]);
    }

    let handling = if unwrapped.is_some() {
        ForwardRefHandling::Unwrapped
    } else {
        ForwardRefHandling::None
    };

    R3QueryPredicate::Expression(create_may_be_forward_ref_expression(
        Expression::WrappedNode(WrappedNodeExpr::new(target)),
        handling,
    ))
}

fn parse_read_option(mut value: P<Node>) -> Result<Expression, FatalDiagnosticError> {
    while is_expression_with_type_arguments(value)
        || is_parenthesized_expression(value)
        || value.kind() == Kind::AsExpression
    {
        let Some(inner) = value.expression() else {
            break;
        };
        value = inner;
    }

    if is_identifier(value)
        || (is_property_access_expression(value)
            && is_identifier(value.as_property_access_expression().expression()))
    {
        return Ok(Expression::WrappedNode(WrappedNodeExpr::new(value)));
    }

    Err(FatalDiagnosticError::new(
        ErrorCode::ValueNotLiteral,
        value,
        "Query \"read\" option expected a literal class reference.",
    ))
}

fn parse_descendants_option(value: P<Node>) -> Result<bool, FatalDiagnosticError> {
    match value.kind() {
        Kind::TrueKeyword => Ok(true),
        Kind::FalseKeyword => Ok(false),
        _ => Err(FatalDiagnosticError::new(
            ErrorCode::ValueHasWrongType,
            value,
            "Expected \"descendants\" option to be a boolean literal.",
        )),
    }
}
