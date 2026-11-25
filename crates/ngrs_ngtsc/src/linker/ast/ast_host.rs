//! AST-agnostic host trait and source range representation (`AstHost`, `Range`).
//!
//! 1:1 port of `@angular/compiler-cli/linker/src/ast/ast_host.ts`.

use indexmap::IndexMap;

use super::super::fatal_linker_error::FatalLinkerError;

/// The location of the start and end of an expression in the original source file.
///
/// Mirrors `Range` in `@angular/compiler-cli/linker/src/ast/ast_host.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Range {
    /// 0-based byte offset of the range start in the source file text.
    pub start_pos: usize,
    /// 0-based line index of the range start in the source file text.
    pub start_line: usize,
    /// 0-based UTF-16 column position of the range start in the source file text.
    pub start_col: usize,
    /// 0-based byte offset of the range end in the source file text.
    pub end_pos: usize,
}

/// An abstraction for extracting static metadata from an AST while remaining agnostic to the
/// underlying AST representation.
///
/// Mirrors `AstHost<TExpression>` in `@angular/compiler-cli/linker/src/ast/ast_host.ts`.
pub trait AstHost<TExpression: Copy> {
    /// Gets the name of the symbol represented by `node`, or `None` if it is not a symbol.
    fn get_symbol_name(&self, node: TExpression) -> Option<String>;

    /// Returns `true` if `node` is a string literal, or `false` otherwise.
    fn is_string_literal(&self, node: TExpression) -> bool;

    /// Parses the string value from `str_node`, or errors if it is not a string literal.
    fn parse_string_literal(&self, str_node: TExpression) -> Result<String, FatalLinkerError>;

    /// Returns `true` if `node` is a numeric literal, or `false` otherwise.
    fn is_numeric_literal(&self, node: TExpression) -> bool;

    /// Parses the numeric value from `num`, or errors if it is not a numeric literal.
    fn parse_numeric_literal(&self, num: TExpression) -> Result<f64, FatalLinkerError>;

    /// Returns `true` if `node` can be considered a boolean literal (including minified `!0` and
    /// `!1`).
    fn is_boolean_literal(&self, node: TExpression) -> bool;

    /// Parses the boolean value from `bool_node` (including minified `!0` -> `true` and `!1` ->
    /// `false`), or errors if it is not a boolean literal.
    fn parse_boolean_literal(&self, bool_node: TExpression) -> Result<bool, FatalLinkerError>;

    /// Returns `true` if `node` corresponds to `null`.
    fn is_null(&self, node: TExpression) -> bool;

    /// Returns `true` if `node` is an array literal, or `false` otherwise.
    fn is_array_literal(&self, node: TExpression) -> bool;

    /// Parses an array of expressions from `array`, or errors if it is not a dense non-spread
    /// array literal.
    fn parse_array_literal(&self, array: TExpression)
        -> Result<Vec<TExpression>, FatalLinkerError>;

    /// Returns `true` if `node` is an object literal, or `false` otherwise.
    fn is_object_literal(&self, node: TExpression) -> bool;

    /// Parses `obj` into an insertion-ordered map of property names to property value expressions,
    /// or errors if it is not an object literal of property assignments.
    fn parse_object_literal(
        &self,
        obj: TExpression,
    ) -> Result<IndexMap<String, TExpression>, FatalLinkerError>;

    /// Returns `true` if `node` is a function expression or arrow function, or `false` otherwise.
    fn is_function_expression(&self, node: TExpression) -> bool;

    /// Computes the returned value expression of `fn_node` by inspecting its concise body or
    /// single `return` statement, or errors if not possible.
    fn parse_return_value(&self, fn_node: TExpression) -> Result<TExpression, FatalLinkerError>;

    /// Returns the parameter identifier expressions of `fn_node`, or errors if not a function or
    /// if any parameter is non-identifier / rest.
    fn parse_parameters(&self, fn_node: TExpression) -> Result<Vec<TExpression>, FatalLinkerError>;

    /// Returns `true` if `node` is a call expression, or `false` otherwise.
    fn is_call_expression(&self, node: TExpression) -> bool;

    /// Returns the callee expression of `call`, or errors if `call` is not a call expression.
    fn parse_callee(&self, call: TExpression) -> Result<TExpression, FatalLinkerError>;

    /// Returns the argument expressions of `call`, or errors if `call` is not a call expression or
    /// uses spread arguments.
    fn parse_arguments(&self, call: TExpression) -> Result<Vec<TExpression>, FatalLinkerError>;

    /// Computes the source location [`Range`] of `node` in the original source file.
    fn get_range(&self, node: TExpression) -> Result<Range, FatalLinkerError>;
}

impl<TExpression: Copy, H: AstHost<TExpression> + ?Sized> AstHost<TExpression> for &H {
    fn get_symbol_name(&self, node: TExpression) -> Option<String> {
        (**self).get_symbol_name(node)
    }

    fn is_string_literal(&self, node: TExpression) -> bool {
        (**self).is_string_literal(node)
    }

    fn parse_string_literal(&self, str_node: TExpression) -> Result<String, FatalLinkerError> {
        (**self).parse_string_literal(str_node)
    }

    fn is_numeric_literal(&self, node: TExpression) -> bool {
        (**self).is_numeric_literal(node)
    }

    fn parse_numeric_literal(&self, num: TExpression) -> Result<f64, FatalLinkerError> {
        (**self).parse_numeric_literal(num)
    }

    fn is_boolean_literal(&self, node: TExpression) -> bool {
        (**self).is_boolean_literal(node)
    }

    fn parse_boolean_literal(&self, bool_node: TExpression) -> Result<bool, FatalLinkerError> {
        (**self).parse_boolean_literal(bool_node)
    }

    fn is_null(&self, node: TExpression) -> bool {
        (**self).is_null(node)
    }

    fn is_array_literal(&self, node: TExpression) -> bool {
        (**self).is_array_literal(node)
    }

    fn parse_array_literal(
        &self,
        array: TExpression,
    ) -> Result<Vec<TExpression>, FatalLinkerError> {
        (**self).parse_array_literal(array)
    }

    fn is_object_literal(&self, node: TExpression) -> bool {
        (**self).is_object_literal(node)
    }

    fn parse_object_literal(
        &self,
        obj: TExpression,
    ) -> Result<IndexMap<String, TExpression>, FatalLinkerError> {
        (**self).parse_object_literal(obj)
    }

    fn is_function_expression(&self, node: TExpression) -> bool {
        (**self).is_function_expression(node)
    }

    fn parse_return_value(&self, fn_node: TExpression) -> Result<TExpression, FatalLinkerError> {
        (**self).parse_return_value(fn_node)
    }

    fn parse_parameters(&self, fn_node: TExpression) -> Result<Vec<TExpression>, FatalLinkerError> {
        (**self).parse_parameters(fn_node)
    }

    fn is_call_expression(&self, node: TExpression) -> bool {
        (**self).is_call_expression(node)
    }

    fn parse_callee(&self, call: TExpression) -> Result<TExpression, FatalLinkerError> {
        (**self).parse_callee(call)
    }

    fn parse_arguments(&self, call: TExpression) -> Result<Vec<TExpression>, FatalLinkerError> {
        (**self).parse_arguments(call)
    }

    fn get_range(&self, node: TExpression) -> Result<Range, FatalLinkerError> {
        (**self).get_range(node)
    }
}
