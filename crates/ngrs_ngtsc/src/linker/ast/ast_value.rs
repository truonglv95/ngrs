//! Typed AST value and object literal wrappers (`AstValue`, `AstObject`).
//!
//! 1:1 port of `@angular/compiler-cli/linker/src/ast/ast_value.ts`.

use std::fmt;

use indexmap::IndexMap;
use ngrs_compiler::output::output_ast::{Expression, WrappedNodeExpr};
use tsrs_ast::Node;
use tsrs_core::P;

use super::super::fatal_linker_error::FatalLinkerError;
use super::ast_host::{AstHost, Range};

/// Helper wrapping an object literal AST expression along with an [`AstHost`], exposing typed
/// property extraction methods.
///
/// Mirrors `AstObject<T, TExpression>` in `@angular/compiler-cli/linker/src/ast/ast_value.ts`.
pub struct AstObject<'h, TExpression: Copy = P<Node>> {
    /// The underlying object literal AST expression.
    pub expression: TExpression,
    obj: IndexMap<String, TExpression>,
    host: &'h dyn AstHost<TExpression>,
}

impl<TExpression: Copy> Clone for AstObject<'_, TExpression> {
    fn clone(&self) -> Self {
        Self {
            expression: self.expression,
            obj: self.obj.clone(),
            host: self.host,
        }
    }
}

impl<TExpression: Copy + fmt::Debug> fmt::Debug for AstObject<'_, TExpression> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AstObject")
            .field("expression", &self.expression)
            .field("obj", &self.obj)
            .finish_non_exhaustive()
    }
}

impl<TExpression: Copy + PartialEq> PartialEq for AstObject<'_, TExpression> {
    fn eq(&self, other: &Self) -> bool {
        self.expression == other.expression && self.obj == other.obj
    }
}

impl<TExpression: Copy + Eq> Eq for AstObject<'_, TExpression> {}

impl<'h, TExpression: Copy> AstObject<'h, TExpression> {
    /// Parses `expression` as an object literal using `host`.
    pub fn parse(
        expression: TExpression,
        host: &'h dyn AstHost<TExpression>,
    ) -> Result<Self, FatalLinkerError> {
        let obj = host.parse_object_literal(expression)?;
        Ok(Self {
            expression,
            obj,
            host,
        })
    }

    /// Returns `true` if the object has a property called `property_name`.
    #[inline]
    pub fn has(&self, property_name: &str) -> bool {
        self.obj.contains_key(property_name)
    }

    /// Returns the `f64` number value of the property called `property_name`, or errors if missing
    /// or not a numeric literal.
    pub fn get_number(&self, property_name: &str) -> Result<f64, FatalLinkerError>
    where
        Self: ErrorNodeProvider<TExpression>,
    {
        let prop = self.get_required_property(property_name)?;
        self.host.parse_numeric_literal(prop)
    }

    /// Returns the string value of the property called `property_name`, or errors if missing or
    /// not a string literal.
    pub fn get_string(&self, property_name: &str) -> Result<String, FatalLinkerError>
    where
        Self: ErrorNodeProvider<TExpression>,
    {
        let prop = self.get_required_property(property_name)?;
        self.host.parse_string_literal(prop)
    }

    /// Returns the boolean value of the property called `property_name`, or errors if missing or
    /// not a boolean literal.
    pub fn get_boolean(&self, property_name: &str) -> Result<bool, FatalLinkerError>
    where
        Self: ErrorNodeProvider<TExpression>,
    {
        let prop = self.get_required_property(property_name)?;
        self.host.parse_boolean_literal(prop)
    }

    /// Returns the nested [`AstObject`] parsed from the property called `property_name`, or errors
    /// if missing or not an object literal.
    pub fn get_object(&self, property_name: &str) -> Result<AstObject<'h, TExpression>, FatalLinkerError>
    where
        Self: ErrorNodeProvider<TExpression>,
    {
        let expr = self.get_required_property(property_name)?;
        let obj = self.host.parse_object_literal(expr)?;
        Ok(AstObject {
            expression: expr,
            obj,
            host: self.host,
        })
    }

    /// Returns a `Vec<AstValue>` parsed from the array property called `property_name`, or errors
    /// if missing or not an array literal.
    pub fn get_array(&self, property_name: &str) -> Result<Vec<AstValue<'h, TExpression>>, FatalLinkerError>
    where
        Self: ErrorNodeProvider<TExpression>,
    {
        let expr = self.get_required_property(property_name)?;
        let arr = self.host.parse_array_literal(expr)?;
        Ok(arr
            .into_iter()
            .map(|entry| AstValue::new(entry, self.host))
            .collect())
    }

    /// Returns the raw `TExpression` value of the property called `property_name`, or errors if
    /// missing.
    pub fn get_node(&self, property_name: &str) -> Result<TExpression, FatalLinkerError>
    where
        Self: ErrorNodeProvider<TExpression>,
    {
        self.get_required_property(property_name)
    }

    /// Returns an [`AstValue`] wrapping the value of the property called `property_name`, or
    /// errors if missing.
    pub fn get_value(&self, property_name: &str) -> Result<AstValue<'h, TExpression>, FatalLinkerError>
    where
        Self: ErrorNodeProvider<TExpression>,
    {
        let prop = self.get_required_property(property_name)?;
        Ok(AstValue::new(prop, self.host))
    }

    /// Fallibly maps every `(AstValue, key)` entry in this object literal into an insertion-ordered
    /// [`IndexMap`].
    ///
    /// Mirrors `AstObject.toLiteral` in `@angular/compiler-cli/linker/src/ast/ast_value.ts`.
    pub fn to_literal<V, F>(&self, mut mapper: F) -> Result<IndexMap<String, V>, FatalLinkerError>
    where
        F: FnMut(AstValue<'h, TExpression>, &str) -> Result<V, FatalLinkerError>,
    {
        let mut result = IndexMap::with_capacity(self.obj.len());
        for (key, &expression) in &self.obj {
            let mapped = mapper(AstValue::new(expression, self.host), key)?;
            result.insert(key.clone(), mapped);
        }
        Ok(result)
    }

    /// Fallibly maps every property value in this object literal into an insertion-ordered
    /// [`IndexMap`].
    ///
    /// Mirrors `AstObject.toMap` in `@angular/compiler-cli/linker/src/ast/ast_value.ts`.
    pub fn to_map<V, F>(&self, mut mapper: F) -> Result<IndexMap<String, V>, FatalLinkerError>
    where
        F: FnMut(AstValue<'h, TExpression>) -> Result<V, FatalLinkerError>,
    {
        let mut result = IndexMap::with_capacity(self.obj.len());
        for (key, &expression) in &self.obj {
            let mapped = mapper(AstValue::new(expression, self.host))?;
            result.insert(key.clone(), mapped);
        }
        Ok(result)
    }

    fn get_required_property(&self, property_name: &str) -> Result<TExpression, FatalLinkerError>
    where
        Self: ErrorNodeProvider<TExpression>,
    {
        self.obj.get(property_name).copied().ok_or_else(|| {
            FatalLinkerError::new(
                self.error_node(),
                format!("Expected property '{property_name}' to be present."),
            )
        })
    }
}

impl AstObject<'_, P<Node>> {
    /// Returns an Output AST [`Expression::WrappedNode`] wrapping the property called
    /// `property_name`, or errors if missing.
    ///
    /// Mirrors `AstObject.getOpaque` in `@angular/compiler-cli/linker/src/ast/ast_value.ts`.
    pub fn get_opaque(&self, property_name: &str) -> Result<Expression, FatalLinkerError> {
        let node = self.get_required_property(property_name)?;
        Ok(Expression::WrappedNode(WrappedNodeExpr::new(node)))
    }

    /// Returns the [`WrappedNodeExpr`] directly for `property_name`.
    pub fn get_wrapped_node(&self, property_name: &str) -> Result<WrappedNodeExpr, FatalLinkerError> {
        let node = self.get_required_property(property_name)?;
        Ok(WrappedNodeExpr::new(node))
    }
}

/// Internal helper converting `TExpression` into `Option<P<Node>>` for [`FatalLinkerError`] when
/// `TExpression` is `P<Node>` (and `None` for custom mock expression types in unit tests).
pub trait ErrorNodeProvider<TExpression> {
    fn error_node(&self) -> Option<P<Node>>;
}

impl ErrorNodeProvider<P<Node>> for AstObject<'_, P<Node>> {
    #[inline]
    fn error_node(&self) -> Option<P<Node>> {
        Some(self.expression)
    }
}

/// Helper wrapping a single AST `expression` along with an [`AstHost`], exposing typed inspection
/// and extraction methods.
///
/// Mirrors `AstValue<T, TExpression>` in `@angular/compiler-cli/linker/src/ast/ast_value.ts`.
#[derive(Clone, Copy)]
pub struct AstValue<'h, TExpression: Copy = P<Node>> {
    /// The underlying AST expression node.
    pub expression: TExpression,
    host: &'h dyn AstHost<TExpression>,
}

impl<TExpression: Copy + fmt::Debug> fmt::Debug for AstValue<'_, TExpression> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AstValue")
            .field("expression", &self.expression)
            .finish_non_exhaustive()
    }
}

impl<TExpression: Copy + PartialEq> PartialEq for AstValue<'_, TExpression> {
    fn eq(&self, other: &Self) -> bool {
        self.expression == other.expression
    }
}

impl<TExpression: Copy + Eq> Eq for AstValue<'_, TExpression> {}

impl<'h, TExpression: Copy> AstValue<'h, TExpression> {
    /// Creates a new [`AstValue`] wrapping `expression` and `host`.
    #[inline]
    pub fn new(expression: TExpression, host: &'h dyn AstHost<TExpression>) -> Self {
        Self { expression, host }
    }

    /// Returns the symbol name of this expression, or `None` if it is not a symbol.
    #[inline]
    pub fn get_symbol_name(&self) -> Option<String> {
        self.host.get_symbol_name(self.expression)
    }

    /// Returns `true` if this value is a numeric literal.
    #[inline]
    pub fn is_number(&self) -> bool {
        self.host.is_numeric_literal(self.expression)
    }

    /// Parses the `f64` number from this value, or errors if it is not a numeric literal.
    #[inline]
    pub fn get_number(&self) -> Result<f64, FatalLinkerError> {
        self.host.parse_numeric_literal(self.expression)
    }

    /// Returns `true` if this value is a string literal.
    #[inline]
    pub fn is_string(&self) -> bool {
        self.host.is_string_literal(self.expression)
    }

    /// Parses the string from this value, or errors if it is not a string literal.
    #[inline]
    pub fn get_string(&self) -> Result<String, FatalLinkerError> {
        self.host.parse_string_literal(self.expression)
    }

    /// Returns `true` if this value is a boolean literal (including `!0` and `!1`).
    #[inline]
    pub fn is_boolean(&self) -> bool {
        self.host.is_boolean_literal(self.expression)
    }

    /// Parses the boolean from this value, or errors if it is not a boolean literal.
    #[inline]
    pub fn get_boolean(&self) -> Result<bool, FatalLinkerError> {
        self.host.parse_boolean_literal(self.expression)
    }

    /// Returns `true` if this value is an object literal.
    #[inline]
    pub fn is_object(&self) -> bool {
        self.host.is_object_literal(self.expression)
    }

    /// Parses this value into an [`AstObject`], or errors if it is not an object literal.
    #[inline]
    pub fn get_object(&self) -> Result<AstObject<'h, TExpression>, FatalLinkerError> {
        AstObject::parse(self.expression, self.host)
    }

    /// Returns `true` if this value is an array literal.
    #[inline]
    pub fn is_array(&self) -> bool {
        self.host.is_array_literal(self.expression)
    }

    /// Returns `true` if this value is `null`.
    #[inline]
    pub fn is_null(&self) -> bool {
        self.host.is_null(self.expression)
    }

    /// Parses this value into a `Vec<AstValue>`, or errors if it is not an array literal.
    pub fn get_array(&self) -> Result<Vec<AstValue<'h, TExpression>>, FatalLinkerError> {
        let arr = self.host.parse_array_literal(self.expression)?;
        Ok(arr
            .into_iter()
            .map(|entry| AstValue::new(entry, self.host))
            .collect())
    }

    /// Returns `true` if this value is a function expression or arrow function.
    #[inline]
    pub fn is_function(&self) -> bool {
        self.host.is_function_expression(self.expression)
    }

    /// Extracts the return value expression as an [`AstValue`] from this function expression, or
    /// errors if it is not a single-return function.
    pub fn get_function_return_value(&self) -> Result<AstValue<'h, TExpression>, FatalLinkerError> {
        let ret = self.host.parse_return_value(self.expression)?;
        Ok(AstValue::new(ret, self.host))
    }

    /// Extracts the parameter expressions as [`AstValue`]s from this function expression, or
    /// errors if it is not a function.
    pub fn get_function_parameters(
        &self,
    ) -> Result<Vec<AstValue<'h, TExpression>>, FatalLinkerError> {
        let params = self.host.parse_parameters(self.expression)?;
        Ok(params
            .into_iter()
            .map(|param| AstValue::new(param, self.host))
            .collect())
    }

    /// Returns `true` if this value is a call expression.
    #[inline]
    pub fn is_call_expression(&self) -> bool {
        self.host.is_call_expression(self.expression)
    }

    /// Extracts the callee expression of this call expression as an [`AstValue`], or errors if not
    /// a call expression.
    pub fn get_callee(&self) -> Result<AstValue<'h, TExpression>, FatalLinkerError> {
        let callee = self.host.parse_callee(self.expression)?;
        Ok(AstValue::new(callee, self.host))
    }

    /// Extracts the arguments of this call expression as [`AstValue`]s, or errors if not a call
    /// expression or if spread syntax is used.
    pub fn get_arguments(&self) -> Result<Vec<AstValue<'h, TExpression>>, FatalLinkerError> {
        let args = self.host.parse_arguments(self.expression)?;
        Ok(args
            .into_iter()
            .map(|arg| AstValue::new(arg, self.host))
            .collect())
    }

    /// Returns the source [`Range`] of this value in the original source file.
    #[inline]
    pub fn get_range(&self) -> Result<Range, FatalLinkerError> {
        self.host.get_range(self.expression)
    }
}

impl AstValue<'_, P<Node>> {
    /// Returns this `P<Node>` expression wrapped in an Output AST [`Expression::WrappedNode`].
    ///
    /// Mirrors `AstValue.getOpaque` in `@angular/compiler-cli/linker/src/ast/ast_value.ts`.
    #[inline]
    pub fn get_opaque(&self) -> Expression {
        Expression::WrappedNode(WrappedNodeExpr::new(self.expression))
    }

    /// Returns the [`WrappedNodeExpr`] directly for this value.
    #[inline]
    pub fn get_wrapped_node(&self) -> WrappedNodeExpr {
        WrappedNodeExpr::new(self.expression)
    }
}
