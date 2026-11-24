//! Static evaluation result types (`ResolvedValue`, `EnumValue`, `ResolvedModule`, `KnownFn`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/partial_evaluator/src/result.ts`.

use std::fmt;
use std::sync::Arc;

use indexmap::IndexMap;
use tsrs_ast::Node;
use tsrs_core::P;

use super::builtin::{
    ArrayConcatBuiltinFn, ArraySliceBuiltinFn, LocalizeBuiltinFn, StringConcatBuiltinFn,
};
use super::dynamic::DynamicValue;
use super::synthetic::SyntheticValue;
use crate::imports::Reference;
use crate::reflection::Declaration;

/// Ordered array of statically resolved values.
pub type ResolvedValueArray = Vec<ResolvedValue>;

/// Insertion-ordered map of property names to statically resolved values.
pub type ResolvedValueMap = IndexMap<String, ResolvedValue>;

/// Trait implemented by custom statically evaluable functions.
///
/// Mirrors `KnownFn` in `@angular/compiler-cli/src/ngtsc/partial_evaluator/src/result.ts`.
pub trait KnownFn: fmt::Debug + Send + Sync {
    /// Statically evaluates an invocation of this function at `node` with `args`.
    fn evaluate(&self, node: P<Node>, args: &[ResolvedValue]) -> ResolvedValue;
}

/// Discriminated representation of built-in and custom known functions that can be statically
/// evaluated by [`super::StaticInterpreter`].
#[derive(Clone)]
pub enum KnownFnKind {
    /// `Array.prototype.slice` bound to a receiver array.
    ArraySlice(ArraySliceBuiltinFn),
    /// `Array.prototype.concat` bound to a receiver array.
    ArrayConcat(ArrayConcatBuiltinFn),
    /// `String.prototype.concat` bound to a receiver string.
    StringConcat(StringConcatBuiltinFn),
    /// Angular `forwardRef(() => T)` helper.
    ForwardRef,
    /// Angular `$localize` runtime i18n tag/helper.
    Localize(LocalizeBuiltinFn),
    /// User-defined or extension [`KnownFn`].
    Custom(Arc<dyn KnownFn>),
}

impl KnownFnKind {
    /// Evaluates this known function at call site `node` with `args`.
    pub fn evaluate(&self, node: P<Node>, args: &[ResolvedValue]) -> ResolvedValue {
        match self {
            Self::ArraySlice(f) => f.evaluate(node, args),
            Self::ArrayConcat(f) => f.evaluate(node, args),
            Self::StringConcat(f) => f.evaluate(node, args),
            Self::ForwardRef => {
                ResolvedValue::Dynamic(Box::new(DynamicValue::from_unknown(node)))
            }
            Self::Localize(f) => f.evaluate(node, args),
            Self::Custom(f) => f.evaluate(node, args),
        }
    }
}

impl fmt::Debug for KnownFnKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ArraySlice(inner) => f.debug_tuple("ArraySlice").field(inner).finish(),
            Self::ArrayConcat(inner) => f.debug_tuple("ArrayConcat").field(inner).finish(),
            Self::StringConcat(inner) => f.debug_tuple("StringConcat").field(inner).finish(),
            Self::ForwardRef => f.write_str("ForwardRef"),
            Self::Localize(inner) => f.debug_tuple("Localize").field(inner).finish(),
            Self::Custom(inner) => f.debug_tuple("Custom").field(inner).finish(),
        }
    }
}

impl PartialEq for KnownFnKind {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::ArraySlice(a), Self::ArraySlice(b)) => a == b,
            (Self::ArrayConcat(a), Self::ArrayConcat(b)) => a == b,
            (Self::StringConcat(a), Self::StringConcat(b)) => a == b,
            (Self::ForwardRef, Self::ForwardRef) => true,
            (Self::Localize(a), Self::Localize(b)) => a == b,
            (Self::Custom(a), Self::Custom(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}

/// A value member of a TypeScript `enum`.
///
/// Holds a [`Reference`] to the `EnumDeclaration` itself, the member name, and its resolved value.
///
/// Mirrors `EnumValue` in `@angular/compiler-cli/src/ngtsc/partial_evaluator/src/result.ts`.
#[derive(Debug, Clone, PartialEq)]
pub struct EnumValue {
    /// Reference to the declaring `EnumDeclaration`.
    pub enum_ref: Reference,
    /// Name of the referenced enum member.
    pub name: String,
    /// Statically resolved underlying value of the enum member (typically `Number` or `String`).
    pub resolved: Box<ResolvedValue>,
}

impl EnumValue {
    /// Creates a new [`EnumValue`].
    pub fn new(enum_ref: Reference, name: impl Into<String>, resolved: ResolvedValue) -> Self {
        Self {
            enum_ref,
            name: name.into(),
            resolved: Box::new(resolved),
        }
    }
}

type ModuleExportEvaluator = Arc<dyn Fn(&Declaration) -> ResolvedValue + Send + Sync>;

/// A collection of publicly exported declarations from an ES module (`SourceFile`), evaluated
/// lazily upon property access or spread.
///
/// Mirrors `ResolvedModule` in `@angular/compiler-cli/src/ngtsc/partial_evaluator/src/result.ts`.
#[derive(Clone)]
pub struct ResolvedModule {
    exports: IndexMap<String, Declaration>,
    module_node: Option<P<Node>>,
    absolute_module_name: Option<String>,
    resolution_context: String,
    evaluator: Option<ModuleExportEvaluator>,
}

impl ResolvedModule {
    /// Creates a [`ResolvedModule`] backed by an explicit lazy evaluation callback.
    pub fn new(
        exports: IndexMap<String, Declaration>,
        evaluate: impl Fn(&Declaration) -> ResolvedValue + Send + Sync + 'static,
    ) -> Self {
        Self {
            exports,
            module_node: None,
            absolute_module_name: None,
            resolution_context: String::new(),
            evaluator: Some(Arc::new(evaluate)),
        }
    }

    /// Creates a [`ResolvedModule`] capturing module provenance for lazy evaluation inside
    /// [`super::StaticInterpreter`].
    pub(crate) fn from_module_context(
        exports: IndexMap<String, Declaration>,
        module_node: P<Node>,
        absolute_module_name: Option<String>,
        resolution_context: String,
    ) -> Self {
        Self {
            exports,
            module_node: Some(module_node),
            absolute_module_name,
            resolution_context,
            evaluator: None,
        }
    }

    /// Returns the raw exported declaration table of this module.
    #[inline]
    pub fn exports(&self) -> &IndexMap<String, Declaration> {
        &self.exports
    }

    #[inline]
    pub(crate) fn module_node(&self) -> Option<P<Node>> {
        self.module_node
    }

    #[inline]
    pub(crate) fn absolute_module_name(&self) -> Option<&str> {
        self.absolute_module_name.as_deref()
    }

    #[inline]
    pub(crate) fn resolution_context(&self) -> &str {
        &self.resolution_context
    }

    #[inline]
    pub(crate) fn custom_evaluator(&self) -> Option<&ModuleExportEvaluator> {
        self.evaluator.as_ref()
    }

    /// Evaluates a single named export if a standalone evaluator is attached, or returns
    /// [`ResolvedValue::Undefined`] if `name` is not exported.
    pub fn get_export(&self, name: &str) -> ResolvedValue {
        let Some(decl) = self.exports.get(name) else {
            return ResolvedValue::Undefined;
        };
        if let Some(eval) = &self.evaluator {
            eval(decl)
        } else {
            ResolvedValue::Reference(Reference::with_via_module(
                decl.node,
                decl.via_module.as_ref(),
                self.resolution_context.clone(),
            ))
        }
    }

    /// Evaluates all exports into an ordered [`ResolvedValueMap`].
    pub fn get_exports(&self) -> ResolvedValueMap {
        let mut map = IndexMap::with_capacity(self.exports.len());
        for name in self.exports.keys() {
            map.insert(name.clone(), self.get_export(name));
        }
        map
    }
}

impl fmt::Debug for ResolvedModule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ResolvedModule")
            .field("exports", &self.exports.keys().collect::<Vec<_>>())
            .field("absolute_module_name", &self.absolute_module_name)
            .finish_non_exhaustive()
    }
}

impl PartialEq for ResolvedModule {
    fn eq(&self, other: &Self) -> bool {
        self.exports == other.exports
            && self.module_node == other.module_node
            && self.absolute_module_name == other.absolute_module_name
            && self.resolution_context == other.resolution_context
    }
}

/// A value resulting from static expression or type evaluation.
///
/// Mirrors `ResolvedValue` in `@angular/compiler-cli/src/ngtsc/partial_evaluator/src/result.ts`.
#[derive(Debug, Clone, PartialEq)]
pub enum ResolvedValue {
    /// JavaScript `number` (`f64`).
    Number(f64),
    /// JavaScript `string`.
    String(String),
    /// JavaScript `boolean`.
    Boolean(bool),
    /// JavaScript `null`.
    Null,
    /// JavaScript `undefined`.
    Undefined,
    /// Array of statically resolved elements (`ResolvedValueArray`).
    Array(ResolvedValueArray),
    /// Insertion-ordered object map (`IndexMap<String, ResolvedValue>`).
    Map(ResolvedValueMap),
    /// Reference to a TypeScript AST declaration or expression node.
    Reference(Reference),
    /// Member of a TypeScript `enum` declaration.
    Enum(EnumValue),
    /// Lazily evaluated ES module namespace (`import * as ns from '...'`).
    Module(ResolvedModule),
    /// Built-in or custom statically evaluable function.
    KnownFn(KnownFnKind),
    /// Opaque value synthesized by a [`super::ForeignFunctionResolver`].
    Synthetic(SyntheticValue),
    /// Marker indicating why static evaluation could not determine a concrete value.
    Dynamic(Box<DynamicValue>),
}

impl ResolvedValue {
    /// Returns the numeric value if `self` is [`Self::Number`].
    #[inline]
    pub fn as_number(&self) -> Option<f64> {
        match self {
            Self::Number(n) => Some(*n),
            _ => None,
        }
    }

    /// Returns `true` if `self` is [`Self::Number`].
    #[inline]
    pub fn is_number(&self) -> bool {
        matches!(self, Self::Number(_))
    }

    /// Returns the string slice if `self` is [`Self::String`].
    #[inline]
    pub fn as_string(&self) -> Option<&str> {
        match self {
            Self::String(s) => Some(s.as_str()),
            _ => None,
        }
    }

    /// Consumes `self` and returns the owned `String` if `self` is [`Self::String`].
    #[inline]
    pub fn into_string(self) -> Option<String> {
        match self {
            Self::String(s) => Some(s),
            _ => None,
        }
    }

    /// Returns `true` if `self` is [`Self::String`].
    #[inline]
    pub fn is_string(&self) -> bool {
        matches!(self, Self::String(_))
    }

    /// Returns the boolean value if `self` is [`Self::Boolean`].
    #[inline]
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Boolean(b) => Some(*b),
            _ => None,
        }
    }

    /// Returns `true` if `self` is [`Self::Boolean`].
    #[inline]
    pub fn is_bool(&self) -> bool {
        matches!(self, Self::Boolean(_))
    }

    /// Returns `true` if `self` is [`Self::Null`].
    #[inline]
    pub fn is_null(&self) -> bool {
        matches!(self, Self::Null)
    }

    /// Returns `true` if `self` is [`Self::Undefined`].
    #[inline]
    pub fn is_undefined(&self) -> bool {
        matches!(self, Self::Undefined)
    }

    /// Returns `true` if `self` is [`Self::Null`] or [`Self::Undefined`].
    #[inline]
    pub fn is_null_or_undefined(&self) -> bool {
        matches!(self, Self::Null | Self::Undefined)
    }

    /// Returns the slice of elements if `self` is [`Self::Array`].
    #[inline]
    pub fn as_array(&self) -> Option<&[Self]> {
        match self {
            Self::Array(arr) => Some(arr.as_slice()),
            _ => None,
        }
    }

    /// Returns a mutable reference to the underlying `Vec` if `self` is [`Self::Array`].
    #[inline]
    pub fn as_array_mut(&mut self) -> Option<&mut ResolvedValueArray> {
        match self {
            Self::Array(arr) => Some(arr),
            _ => None,
        }
    }

    /// Consumes `self` and returns the `Vec<ResolvedValue>` if `self` is [`Self::Array`].
    #[inline]
    pub fn into_array(self) -> Option<ResolvedValueArray> {
        match self {
            Self::Array(arr) => Some(arr),
            _ => None,
        }
    }

    /// Returns `true` if `self` is [`Self::Array`].
    #[inline]
    pub fn is_array(&self) -> bool {
        matches!(self, Self::Array(_))
    }

    /// Returns a reference to the ordered map if `self` is [`Self::Map`].
    #[inline]
    pub fn as_map(&self) -> Option<&ResolvedValueMap> {
        match self {
            Self::Map(map) => Some(map),
            _ => None,
        }
    }

    /// Returns a mutable reference to the ordered map if `self` is [`Self::Map`].
    #[inline]
    pub fn as_map_mut(&mut self) -> Option<&mut ResolvedValueMap> {
        match self {
            Self::Map(map) => Some(map),
            _ => None,
        }
    }

    /// Consumes `self` and returns the ordered map if `self` is [`Self::Map`].
    #[inline]
    pub fn into_map(self) -> Option<ResolvedValueMap> {
        match self {
            Self::Map(map) => Some(map),
            _ => None,
        }
    }

    /// Returns `true` if `self` is [`Self::Map`].
    #[inline]
    pub fn is_map(&self) -> bool {
        matches!(self, Self::Map(_))
    }

    /// Returns a reference to the [`Reference`] if `self` is [`Self::Reference`].
    #[inline]
    pub fn as_reference(&self) -> Option<&Reference> {
        match self {
            Self::Reference(r) => Some(r),
            _ => None,
        }
    }

    /// Returns a mutable reference to the [`Reference`] if `self` is [`Self::Reference`].
    #[inline]
    pub fn as_reference_mut(&mut self) -> Option<&mut Reference> {
        match self {
            Self::Reference(r) => Some(r),
            _ => None,
        }
    }

    /// Consumes `self` and returns the [`Reference`] if `self` is [`Self::Reference`].
    #[inline]
    pub fn into_reference(self) -> Option<Reference> {
        match self {
            Self::Reference(r) => Some(r),
            _ => None,
        }
    }

    /// Returns `true` if `self` is [`Self::Reference`].
    #[inline]
    pub fn is_reference(&self) -> bool {
        matches!(self, Self::Reference(_))
    }

    /// Returns a reference to the [`EnumValue`] if `self` is [`Self::Enum`].
    #[inline]
    pub fn as_enum(&self) -> Option<&EnumValue> {
        match self {
            Self::Enum(e) => Some(e),
            _ => None,
        }
    }

    /// Consumes `self` and returns the [`EnumValue`] if `self` is [`Self::Enum`].
    #[inline]
    pub fn into_enum(self) -> Option<EnumValue> {
        match self {
            Self::Enum(e) => Some(e),
            _ => None,
        }
    }

    /// Returns `true` if `self` is [`Self::Enum`].
    #[inline]
    pub fn is_enum(&self) -> bool {
        matches!(self, Self::Enum(_))
    }

    /// Returns a reference to the [`ResolvedModule`] if `self` is [`Self::Module`].
    #[inline]
    pub fn as_module(&self) -> Option<&ResolvedModule> {
        match self {
            Self::Module(m) => Some(m),
            _ => None,
        }
    }

    /// Returns `true` if `self` is [`Self::Module`].
    #[inline]
    pub fn is_module(&self) -> bool {
        matches!(self, Self::Module(_))
    }

    /// Returns a reference to the [`KnownFnKind`] if `self` is [`Self::KnownFn`].
    #[inline]
    pub fn as_known_fn(&self) -> Option<&KnownFnKind> {
        match self {
            Self::KnownFn(k) => Some(k),
            _ => None,
        }
    }

    /// Returns `true` if `self` is [`Self::KnownFn`].
    #[inline]
    pub fn is_known_fn(&self) -> bool {
        matches!(self, Self::KnownFn(_))
    }

    /// Returns a reference to the [`SyntheticValue`] if `self` is [`Self::Synthetic`].
    #[inline]
    pub fn as_synthetic(&self) -> Option<&SyntheticValue> {
        match self {
            Self::Synthetic(s) => Some(s),
            _ => None,
        }
    }

    /// Returns `true` if `self` is [`Self::Synthetic`].
    #[inline]
    pub fn is_synthetic(&self) -> bool {
        matches!(self, Self::Synthetic(_))
    }

    /// Returns a reference to the [`DynamicValue`] if `self` is [`Self::Dynamic`].
    #[inline]
    pub fn as_dynamic(&self) -> Option<&DynamicValue> {
        match self {
            Self::Dynamic(d) => Some(d.as_ref()),
            _ => None,
        }
    }

    /// Consumes `self` and returns the [`DynamicValue`] if `self` is [`Self::Dynamic`].
    #[inline]
    pub fn into_dynamic(self) -> Option<DynamicValue> {
        match self {
            Self::Dynamic(d) => Some(*d),
            _ => None,
        }
    }

    /// Returns `true` if `self` is [`Self::Dynamic`].
    #[inline]
    pub fn is_dynamic(&self) -> bool {
        matches!(self, Self::Dynamic(_))
    }

    /// Evaluates JavaScript `ToBoolean` truthiness for statically resolved values.
    pub fn is_truthy(&self) -> bool {
        match self {
            Self::Boolean(b) => *b,
            Self::Number(n) => *n != 0.0 && !n.is_nan(),
            Self::String(s) => !s.is_empty(),
            Self::Null | Self::Undefined => false,
            Self::Enum(ev) => ev.resolved.is_truthy(),
            Self::Array(_)
            | Self::Map(_)
            | Self::Reference(_)
            | Self::Module(_)
            | Self::KnownFn(_)
            | Self::Synthetic(_)
            | Self::Dynamic(_) => true,
        }
    }
}

/// Formats an `f64` according to ECMAScript `Number::toString(10)` conventions for common values.
pub(crate) fn js_number_to_string(n: f64) -> String {
    if n.is_nan() {
        return "NaN".to_owned();
    }
    if n.is_infinite() {
        return if n.is_sign_positive() {
            "Infinity".to_owned()
        } else {
            "-Infinity".to_owned()
        };
    }
    if n == 0.0 {
        return "0".to_owned();
    }
    if n.fract() == 0.0 && n.abs() < 1e20 {
        format!("{n:.0}")
    } else {
        n.to_string()
    }
}

/// Converts primitive (or enum-wrapped primitive) [`ResolvedValue`]s to their JS string form,
/// returning `None` for non-primitive values.
pub(crate) fn js_primitive_to_string(value: &ResolvedValue) -> Option<String> {
    let target = match value {
        ResolvedValue::Enum(ev) => ev.resolved.as_ref(),
        other => other,
    };
    match target {
        ResolvedValue::String(s) => Some(s.clone()),
        ResolvedValue::Number(n) => Some(js_number_to_string(*n)),
        ResolvedValue::Boolean(b) => Some(if *b { "true" } else { "false" }.to_owned()),
        ResolvedValue::Null => Some("null".to_owned()),
        ResolvedValue::Undefined => Some("undefined".to_owned()),
        _ => None,
    }
}

impl From<f64> for ResolvedValue {
    fn from(value: f64) -> Self {
        Self::Number(value)
    }
}

impl From<i32> for ResolvedValue {
    fn from(value: i32) -> Self {
        Self::Number(f64::from(value))
    }
}

impl From<usize> for ResolvedValue {
    fn from(value: usize) -> Self {
        Self::Number(value as f64)
    }
}

impl From<bool> for ResolvedValue {
    fn from(value: bool) -> Self {
        Self::Boolean(value)
    }
}

impl From<String> for ResolvedValue {
    fn from(value: String) -> Self {
        Self::String(value)
    }
}

impl From<&str> for ResolvedValue {
    fn from(value: &str) -> Self {
        Self::String(value.to_owned())
    }
}

impl From<ResolvedValueArray> for ResolvedValue {
    fn from(value: ResolvedValueArray) -> Self {
        Self::Array(value)
    }
}

impl From<ResolvedValueMap> for ResolvedValue {
    fn from(value: ResolvedValueMap) -> Self {
        Self::Map(value)
    }
}

impl From<Reference> for ResolvedValue {
    fn from(value: Reference) -> Self {
        Self::Reference(value)
    }
}

impl From<EnumValue> for ResolvedValue {
    fn from(value: EnumValue) -> Self {
        Self::Enum(value)
    }
}

impl From<ResolvedModule> for ResolvedValue {
    fn from(value: ResolvedModule) -> Self {
        Self::Module(value)
    }
}

impl From<KnownFnKind> for ResolvedValue {
    fn from(value: KnownFnKind) -> Self {
        Self::KnownFn(value)
    }
}

impl From<SyntheticValue> for ResolvedValue {
    fn from(value: SyntheticValue) -> Self {
        Self::Synthetic(value)
    }
}

impl From<DynamicValue> for ResolvedValue {
    fn from(value: DynamicValue) -> Self {
        Self::Dynamic(Box::new(value))
    }
}

impl From<Box<DynamicValue>> for ResolvedValue {
    fn from(value: Box<DynamicValue>) -> Self {
        Self::Dynamic(value)
    }
}
