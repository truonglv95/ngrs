//! Dynamic value tracking and visitor support for non-statically-analyzable expressions.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/partial_evaluator/src/dynamic.ts`.

use tsrs_ast::Node;
use tsrs_core::P;

use super::result::ResolvedValue;
use super::synthetic::SyntheticValue;
use crate::imports::Reference;
use crate::reflection::FunctionDefinition;

/// Reason why an expression or type node could not be determined statically.
///
/// Mirrors `DynamicValueReason` in `@angular/compiler-cli/src/ngtsc/partial_evaluator/src/dynamic.ts`.
#[derive(Debug, Clone, PartialEq)]
pub enum DynamicValueReason {
    /// Contains a sub-term that could not be determined statically (stored in `DynamicValue::inner`).
    DynamicInput,
    /// A string (such as a computed object property name or template literal span) could not be
    /// statically resolved to a primitive value.
    DynamicString,
    /// An external reference (e.g. a `.d.ts` variable/function or ambient global) could not be
    /// evaluated to a static value.
    ExternalReference(Box<Reference>),
    /// AST syntax that [`super::StaticInterpreter`] does not support evaluating.
    UnsupportedSyntax,
    /// Declaration of an `Identifier` could not be found.
    UnknownIdentifier,
    /// A value was resolved, but its type is invalid for the operation being performed
    /// (for example calling a boolean or indexing an array with a non-integer).
    InvalidExpressionType(Option<Box<ResolvedValue>>),
    /// A function call could not be evaluated because the function body is not a single `return` statement.
    ComplexFunctionCall(FunctionDefinition),
    /// Type node contains type information that cannot be statically reduced to a value.
    DynamicType,
    /// One of the inputs to evaluation is a [`SyntheticValue`].
    SyntheticInput(SyntheticValue),
    /// A circular reference was encountered while evaluating declarations or recursive calls.
    CircularReference,
    /// Fallback reason when an expression could not be statically evaluated (`UNKNOWN` in Angular).
    NotStaticallyEvaluated,
}

/// Represents a value that could not be determined statically, along with a causal trace chain.
///
/// Mirrors `DynamicValue` in `@angular/compiler-cli/src/ngtsc/partial_evaluator/src/dynamic.ts`.
#[derive(Debug, Clone, PartialEq)]
pub struct DynamicValue {
    /// AST node at which static evaluation produced this dynamic value.
    pub node: P<Node>,
    /// Reason why `node` could not be evaluated statically.
    pub reason: DynamicValueReason,
    /// Nested causal [`DynamicValue`] when `reason` is [`DynamicValueReason::DynamicInput`].
    pub inner: Option<Box<DynamicValue>>,
}

impl DynamicValue {
    /// Creates a [`DynamicValue`] caused by a nested [`DynamicValue`] (`DYNAMIC_INPUT`).
    pub fn from_dynamic_input(node: P<Node>, input: DynamicValue) -> Self {
        Self {
            node,
            reason: DynamicValueReason::DynamicInput,
            inner: Some(Box::new(input)),
        }
    }

    /// Creates a [`DynamicValue`] caused by a non-static string (`DYNAMIC_STRING`).
    pub fn from_dynamic_string(node: P<Node>) -> Self {
        Self {
            node,
            reason: DynamicValueReason::DynamicString,
            inner: None,
        }
    }

    /// Creates a [`DynamicValue`] caused by an unresolvable external declaration (`EXTERNAL_REFERENCE`).
    pub fn from_external_reference(node: P<Node>, reference: Reference) -> Self {
        Self {
            node,
            reason: DynamicValueReason::ExternalReference(Box::new(reference)),
            inner: None,
        }
    }

    /// Creates a [`DynamicValue`] caused by unsupported AST syntax (`UNSUPPORTED_SYNTAX`).
    pub fn from_unsupported_syntax(node: P<Node>) -> Self {
        Self {
            node,
            reason: DynamicValueReason::UnsupportedSyntax,
            inner: None,
        }
    }

    /// Creates a [`DynamicValue`] caused by an unresolved identifier (`UNKNOWN_IDENTIFIER`).
    pub fn from_unknown_identifier(node: P<Node>) -> Self {
        Self {
            node,
            reason: DynamicValueReason::UnknownIdentifier,
            inner: None,
        }
    }

    /// Creates a [`DynamicValue`] caused by an invalid operand/receiver type (`INVALID_EXPRESSION_TYPE`).
    pub fn from_invalid_expression_type(node: P<Node>, value: ResolvedValue) -> Self {
        Self {
            node,
            reason: DynamicValueReason::InvalidExpressionType(Some(Box::new(value))),
            inner: None,
        }
    }

    /// Creates an [`DynamicValueReason::InvalidExpressionType`] without an offending value payload.
    pub fn from_invalid_expression(node: P<Node>) -> Self {
        Self {
            node,
            reason: DynamicValueReason::InvalidExpressionType(None),
            inner: None,
        }
    }

    /// Creates a [`DynamicValue`] caused by a multi-statement or non-trivial function body (`COMPLEX_FUNCTION_CALL`).
    pub fn from_complex_function_call(node: P<Node>, fn_def: FunctionDefinition) -> Self {
        Self {
            node,
            reason: DynamicValueReason::ComplexFunctionCall(fn_def),
            inner: None,
        }
    }

    /// Creates a [`DynamicValue`] caused by a non-static `TypeNode` (`DYNAMIC_TYPE`).
    pub fn from_dynamic_type(node: P<Node>) -> Self {
        Self {
            node,
            reason: DynamicValueReason::DynamicType,
            inner: None,
        }
    }

    /// Creates a [`DynamicValue`] caused by further evaluation of a [`SyntheticValue`] (`SYNTHETIC_INPUT`).
    pub fn from_synthetic_input(node: P<Node>, value: SyntheticValue) -> Self {
        Self {
            node,
            reason: DynamicValueReason::SyntheticInput(value),
            inner: None,
        }
    }

    /// Creates a [`DynamicValue`] caused by a circular declaration or call cycle.
    pub fn from_circular_reference(node: P<Node>) -> Self {
        Self {
            node,
            reason: DynamicValueReason::CircularReference,
            inner: None,
        }
    }

    /// Creates a generic [`DynamicValueReason::NotStaticallyEvaluated`] value.
    pub fn from_not_statically_evaluated(node: P<Node>) -> Self {
        Self {
            node,
            reason: DynamicValueReason::NotStaticallyEvaluated,
            inner: None,
        }
    }

    /// Alias of [`Self::from_not_statically_evaluated`] matching Angular's `DynamicValue.fromUnknown`.
    #[inline]
    pub fn from_unknown(node: P<Node>) -> Self {
        Self::from_not_statically_evaluated(node)
    }

    /// Returns `true` if `self.reason` is [`DynamicValueReason::DynamicInput`].
    #[inline]
    pub fn is_from_dynamic_input(&self) -> bool {
        matches!(self.reason, DynamicValueReason::DynamicInput)
    }

    /// Returns `true` if `self.reason` is [`DynamicValueReason::DynamicString`].
    #[inline]
    pub fn is_from_dynamic_string(&self) -> bool {
        matches!(self.reason, DynamicValueReason::DynamicString)
    }

    /// Returns `true` if `self.reason` is [`DynamicValueReason::ExternalReference`].
    #[inline]
    pub fn is_from_external_reference(&self) -> bool {
        matches!(self.reason, DynamicValueReason::ExternalReference(_))
    }

    /// Returns `true` if `self.reason` is [`DynamicValueReason::UnsupportedSyntax`].
    #[inline]
    pub fn is_from_unsupported_syntax(&self) -> bool {
        matches!(self.reason, DynamicValueReason::UnsupportedSyntax)
    }

    /// Returns `true` if `self.reason` is [`DynamicValueReason::UnknownIdentifier`].
    #[inline]
    pub fn is_from_unknown_identifier(&self) -> bool {
        matches!(self.reason, DynamicValueReason::UnknownIdentifier)
    }

    /// Returns `true` if `self.reason` is [`DynamicValueReason::InvalidExpressionType`].
    #[inline]
    pub fn is_from_invalid_expression_type(&self) -> bool {
        matches!(self.reason, DynamicValueReason::InvalidExpressionType(_))
    }

    /// Returns `true` if `self.reason` is [`DynamicValueReason::ComplexFunctionCall`].
    #[inline]
    pub fn is_from_complex_function_call(&self) -> bool {
        matches!(self.reason, DynamicValueReason::ComplexFunctionCall(_))
    }

    /// Returns `true` if `self.reason` is [`DynamicValueReason::DynamicType`].
    #[inline]
    pub fn is_from_dynamic_type(&self) -> bool {
        matches!(self.reason, DynamicValueReason::DynamicType)
    }

    /// Returns `true` if `self.reason` is [`DynamicValueReason::SyntheticInput`].
    #[inline]
    pub fn is_from_synthetic_input(&self) -> bool {
        matches!(self.reason, DynamicValueReason::SyntheticInput(_))
    }

    /// Returns `true` if `self.reason` is [`DynamicValueReason::CircularReference`].
    #[inline]
    pub fn is_from_circular_reference(&self) -> bool {
        matches!(self.reason, DynamicValueReason::CircularReference)
    }

    /// Returns `true` if `self.reason` is [`DynamicValueReason::NotStaticallyEvaluated`].
    #[inline]
    pub fn is_from_unknown(&self) -> bool {
        matches!(self.reason, DynamicValueReason::NotStaticallyEvaluated)
    }

    /// Returns the nested [`DynamicValue`] when `is_from_dynamic_input()` is `true`.
    #[inline]
    pub fn dynamic_input(&self) -> Option<&DynamicValue> {
        self.inner.as_deref()
    }

    /// Returns the [`Reference`] when `self.reason` is [`DynamicValueReason::ExternalReference`].
    #[inline]
    pub fn external_reference(&self) -> Option<&Reference> {
        match &self.reason {
            DynamicValueReason::ExternalReference(r) => Some(r.as_ref()),
            _ => None,
        }
    }

    /// Returns the offending [`ResolvedValue`] when `self.reason` is [`DynamicValueReason::InvalidExpressionType`].
    #[inline]
    pub fn invalid_expression_value(&self) -> Option<&ResolvedValue> {
        match &self.reason {
            DynamicValueReason::InvalidExpressionType(Some(v)) => Some(v.as_ref()),
            _ => None,
        }
    }

    /// Returns the [`FunctionDefinition`] when `self.reason` is [`DynamicValueReason::ComplexFunctionCall`].
    #[inline]
    pub fn complex_function(&self) -> Option<&FunctionDefinition> {
        match &self.reason {
            DynamicValueReason::ComplexFunctionCall(fn_def) => Some(fn_def),
            _ => None,
        }
    }

    /// Returns the [`SyntheticValue`] when `self.reason` is [`DynamicValueReason::SyntheticInput`].
    #[inline]
    pub fn synthetic_input(&self) -> Option<&SyntheticValue> {
        match &self.reason {
            DynamicValueReason::SyntheticInput(s) => Some(s),
            _ => None,
        }
    }

    /// Dispatches `self` to a [`DynamicValueVisitor`].
    pub fn accept<R>(&self, visitor: &mut impl DynamicValueVisitor<R>) -> R {
        match &self.reason {
            DynamicValueReason::DynamicInput => {
                if let Some(inner) = self.inner.as_deref() {
                    visitor.visit_dynamic_input(self, inner)
                } else {
                    visitor.visit_unknown(self)
                }
            }
            DynamicValueReason::DynamicString => visitor.visit_dynamic_string(self),
            DynamicValueReason::ExternalReference(ref_) => {
                visitor.visit_external_reference(self, ref_)
            }
            DynamicValueReason::UnsupportedSyntax => visitor.visit_unsupported_syntax(self),
            DynamicValueReason::UnknownIdentifier => visitor.visit_unknown_identifier(self),
            DynamicValueReason::InvalidExpressionType(_) => {
                visitor.visit_invalid_expression_type(self)
            }
            DynamicValueReason::ComplexFunctionCall(fn_def) => {
                visitor.visit_complex_function_call(self, fn_def)
            }
            DynamicValueReason::DynamicType => visitor.visit_dynamic_type(self),
            DynamicValueReason::SyntheticInput(syn) => visitor.visit_synthetic_input(self, syn),
            DynamicValueReason::CircularReference => visitor.visit_circular_reference(self),
            DynamicValueReason::NotStaticallyEvaluated => visitor.visit_unknown(self),
        }
    }
}

/// Visitor over [`DynamicValue`] variants, mirroring `DynamicValueVisitor<R>` in `dynamic.ts`.
pub trait DynamicValueVisitor<R> {
    fn visit_dynamic_input(&mut self, value: &DynamicValue, input: &DynamicValue) -> R;
    fn visit_dynamic_string(&mut self, value: &DynamicValue) -> R;
    fn visit_external_reference(&mut self, value: &DynamicValue, ref_: &Reference) -> R;
    fn visit_unsupported_syntax(&mut self, value: &DynamicValue) -> R;
    fn visit_unknown_identifier(&mut self, value: &DynamicValue) -> R;
    fn visit_invalid_expression_type(&mut self, value: &DynamicValue) -> R;
    fn visit_complex_function_call(&mut self, value: &DynamicValue, fn_def: &FunctionDefinition)
    -> R;
    fn visit_dynamic_type(&mut self, value: &DynamicValue) -> R;
    fn visit_synthetic_input(&mut self, value: &DynamicValue, synthetic: &SyntheticValue) -> R;
    fn visit_circular_reference(&mut self, value: &DynamicValue) -> R {
        self.visit_unknown(value)
    }
    fn visit_unknown(&mut self, value: &DynamicValue) -> R;
}
