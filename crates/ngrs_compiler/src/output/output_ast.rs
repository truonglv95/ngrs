//! Port of `@angular/compiler/src/output/output_ast.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/output/output_ast.ts`

use std::any::Any;
use std::borrow::Cow;
use std::fmt;
use std::ops::{BitAnd, BitAndAssign, BitOr, BitOrAssign};
use std::sync::{Arc, RwLock};

use crate::expression_parser::ast::format_js_number;
use crate::i18n::digest::compute_msg_id;
use crate::i18n::i18n_ast::{I18nMeta, Message};
use crate::util::ParseSourceSpan;

// ============================================================================
// Types
// ============================================================================

/// Modifiers applied to an output [`Type`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct TypeModifier(pub u8);

impl TypeModifier {
    #[allow(non_upper_case_globals)]
    pub const None: Self = Self(0);
    #[allow(non_upper_case_globals)]
    pub const Const: Self = Self(1 << 0);

    pub const NONE: Self = Self(0);
    pub const CONST: Self = Self(1 << 0);

    pub const fn bits(self) -> u8 {
        self.0
    }

    pub const fn has_modifier(self, modifier: Self) -> bool {
        (self.0 & modifier.0) != 0
    }
}

impl BitOr for TypeModifier {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }
}

impl BitOrAssign for TypeModifier {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

impl BitAnd for TypeModifier {
    type Output = Self;

    fn bitand(self, rhs: Self) -> Self::Output {
        Self(self.0 & rhs.0)
    }
}

impl BitAndAssign for TypeModifier {
    fn bitand_assign(&mut self, rhs: Self) {
        self.0 &= rhs.0;
    }
}

/// Names of built-in output types.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BuiltinTypeName {
    Dynamic,
    Bool,
    String,
    Int,
    Number,
    Function,
    Inferred,
    None,
}

/// Built-in output type (e.g. `boolean`, `number`, `string`, `any`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BuiltinType {
    pub name: BuiltinTypeName,
    pub modifiers: TypeModifier,
}

impl BuiltinType {
    pub const fn new(name: BuiltinTypeName) -> Self {
        Self {
            name,
            modifiers: TypeModifier::None,
        }
    }

    pub const fn with_modifiers(name: BuiltinTypeName, modifiers: TypeModifier) -> Self {
        Self { name, modifiers }
    }

    pub const fn has_modifier(&self, modifier: TypeModifier) -> bool {
        self.modifiers.has_modifier(modifier)
    }
}

/// Type backed by an [`Expression`] (e.g. an imported class or interface), with optional generic
/// type parameters.
#[derive(Debug, Clone, PartialEq)]
pub struct ExpressionType {
    pub value: Box<Expression>,
    pub modifiers: TypeModifier,
    pub type_params: Option<Vec<Type>>,
}

impl ExpressionType {
    pub fn new(
        value: Expression,
        modifiers: TypeModifier,
        type_params: Option<Vec<Type>>,
    ) -> Self {
        Self {
            value: Box::new(value),
            modifiers,
            type_params,
        }
    }

    pub const fn has_modifier(&self, modifier: TypeModifier) -> bool {
        self.modifiers.has_modifier(modifier)
    }
}

/// Array output type (`T[]`).
#[derive(Debug, Clone, PartialEq)]
pub struct ArrayType {
    pub of: Box<Type>,
    pub modifiers: TypeModifier,
}

impl ArrayType {
    pub fn new(of: Type, modifiers: TypeModifier) -> Self {
        Self {
            of: Box::new(of),
            modifiers,
        }
    }

    pub const fn has_modifier(&self, modifier: TypeModifier) -> bool {
        self.modifiers.has_modifier(modifier)
    }
}

/// Map/dictionary output type (`{ [key: string]: T }`).
#[derive(Debug, Clone, PartialEq)]
pub struct MapType {
    pub value_type: Option<Box<Type>>,
    pub modifiers: TypeModifier,
}

impl MapType {
    pub fn new(value_type: Option<Type>, modifiers: TypeModifier) -> Self {
        Self {
            value_type: value_type.map(Box::new),
            modifiers,
        }
    }

    pub const fn has_modifier(&self, modifier: TypeModifier) -> bool {
        self.modifiers.has_modifier(modifier)
    }
}

trait OpaquePayload: Any + fmt::Debug + Send + Sync {
    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

impl<T: Any + fmt::Debug + Send + Sync> OpaquePayload for T {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

#[derive(Clone)]
enum WrappedInner {
    Ir(Box<crate::template::pipeline::ir::IrExpression>),
    Opaque(Arc<dyn OpaquePayload>),
}

/// Thread-safe, cloneable opaque handle used by [`WrappedNodeExpr`] and [`TransplantedType`].
#[derive(Clone)]
pub struct WrappedNode(WrappedInner);

impl WrappedNode {
    pub fn new<T: Any + fmt::Debug + Send + Sync>(value: T) -> Self {
        Self(WrappedInner::Opaque(Arc::new(value)))
    }

    #[inline]
    pub(crate) fn new_ir(ir: crate::template::pipeline::ir::IrExpression) -> Self {
        Self(WrappedInner::Ir(Box::new(ir)))
    }

    #[inline]
    pub(crate) fn as_ir(&self) -> Option<&crate::template::pipeline::ir::IrExpression> {
        match &self.0 {
            WrappedInner::Ir(ir) => Some(ir),
            WrappedInner::Opaque(_) => None,
        }
    }

    #[inline]
    pub(crate) fn as_ir_mut(&mut self) -> Option<&mut crate::template::pipeline::ir::IrExpression> {
        match &mut self.0 {
            WrappedInner::Ir(ir) => Some(ir),
            WrappedInner::Opaque(_) => None,
        }
    }

    #[inline]
    pub(crate) fn into_ir(
        self,
    ) -> Result<Box<crate::template::pipeline::ir::IrExpression>, Self> {
        match self.0 {
            WrappedInner::Ir(ir) => Ok(ir),
            other @ WrappedInner::Opaque(_) => Err(Self(other)),
        }
    }

    pub fn downcast_ref<T: Any>(&self) -> Option<&T> {
        match &self.0 {
            WrappedInner::Ir(ir) => <dyn Any>::downcast_ref::<T>(ir.as_ref()),
            WrappedInner::Opaque(arc) => OpaquePayload::as_any(&**arc).downcast_ref::<T>(),
        }
    }

    /// Returns a mutable reference to the inner `T` when this `WrappedNode` has exclusive
    /// ownership (`Arc::strong_count == 1`).
    pub fn downcast_mut<T: Any>(&mut self) -> Option<&mut T> {
        match &mut self.0 {
            WrappedInner::Ir(ir) => <dyn Any>::downcast_mut::<T>(ir.as_mut()),
            WrappedInner::Opaque(arc) => {
                OpaquePayload::as_any_mut(Arc::get_mut(arc)?).downcast_mut::<T>()
            }
        }
    }

    pub fn ptr_eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (WrappedInner::Ir(a), WrappedInner::Ir(b)) => std::ptr::eq(a.as_ref(), b.as_ref()),
            (WrappedInner::Opaque(a), WrappedInner::Opaque(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}

impl fmt::Debug for WrappedNode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            WrappedInner::Ir(ir) => fmt::Debug::fmt(ir, f),
            WrappedInner::Opaque(arc) => fmt::Debug::fmt(&**arc, f),
        }
    }
}

impl PartialEq for WrappedNode {
    fn eq(&self, other: &Self) -> bool {
        if self.ptr_eq(other) {
            return true;
        }
        if let (Some(a), Some(b)) = (self.downcast_ref::<String>(), other.downcast_ref::<String>())
        {
            return a == b;
        }
        if let (Some(a), Some(b)) = (
            self.downcast_ref::<&'static str>(),
            other.downcast_ref::<&'static str>(),
        ) {
            return a == b;
        }
        if let (Some(a), Some(b)) = (self.downcast_ref::<i64>(), other.downcast_ref::<i64>()) {
            return a == b;
        }
        if let (Some(a), Some(b)) = (self.downcast_ref::<usize>(), other.downcast_ref::<usize>()) {
            return a == b;
        }
        false
    }
}

impl Eq for WrappedNode {}

/// Wrapper around an external/host AST type node (such as a TypeScript `TypeNode`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransplantedType {
    pub r#type: WrappedNode,
    pub modifiers: TypeModifier,
}

impl TransplantedType {
    pub fn new<T: Any + fmt::Debug + Send + Sync>(r#type: T, modifiers: TypeModifier) -> Self {
        Self {
            r#type: WrappedNode::new(r#type),
            modifiers,
        }
    }

    pub fn from_wrapped(r#type: WrappedNode, modifiers: TypeModifier) -> Self {
        Self { r#type, modifiers }
    }

    pub const fn has_modifier(&self, modifier: TypeModifier) -> bool {
        self.modifiers.has_modifier(modifier)
    }
}

/// Output AST type annotation.
#[derive(Debug, Clone, PartialEq)]
pub enum Type {
    Builtin(BuiltinType),
    Expression(ExpressionType),
    Array(ArrayType),
    Map(MapType),
    Transplanted(TransplantedType),
}

impl Type {
    pub const fn modifiers(&self) -> TypeModifier {
        match self {
            Self::Builtin(t) => t.modifiers,
            Self::Expression(t) => t.modifiers,
            Self::Array(t) => t.modifiers,
            Self::Map(t) => t.modifiers,
            Self::Transplanted(t) => t.modifiers,
        }
    }

    pub const fn has_modifier(&self, modifier: TypeModifier) -> bool {
        self.modifiers().has_modifier(modifier)
    }

    pub fn visit_type<V: TypeVisitor + ?Sized>(
        &self,
        visitor: &mut V,
        context: &mut V::Context,
    ) -> V::Result {
        match self {
            Self::Builtin(t) => visitor.visit_builtin_type(t, context),
            Self::Expression(t) => visitor.visit_expression_type(t, context),
            Self::Array(t) => visitor.visit_array_type(t, context),
            Self::Map(t) => visitor.visit_map_type(t, context),
            Self::Transplanted(t) => visitor.visit_transplanted_type(t, context),
        }
    }
}

pub const DYNAMIC_TYPE: Type = Type::Builtin(BuiltinType::new(BuiltinTypeName::Dynamic));
pub const INFERRED_TYPE: Type = Type::Builtin(BuiltinType::new(BuiltinTypeName::Inferred));
pub const BOOL_TYPE: Type = Type::Builtin(BuiltinType::new(BuiltinTypeName::Bool));
pub const INT_TYPE: Type = Type::Builtin(BuiltinType::new(BuiltinTypeName::Int));
pub const NUMBER_TYPE: Type = Type::Builtin(BuiltinType::new(BuiltinTypeName::Number));
pub const STRING_TYPE: Type = Type::Builtin(BuiltinType::new(BuiltinTypeName::String));
pub const FUNCTION_TYPE: Type = Type::Builtin(BuiltinType::new(BuiltinTypeName::Function));
pub const NONE_TYPE: Type = Type::Builtin(BuiltinType::new(BuiltinTypeName::None));

/// Visitor over [`Type`] nodes.
pub trait TypeVisitor {
    type Context;
    type Result;

    fn visit_builtin_type(
        &mut self,
        r#type: &BuiltinType,
        context: &mut Self::Context,
    ) -> Self::Result;
    fn visit_expression_type(
        &mut self,
        r#type: &ExpressionType,
        context: &mut Self::Context,
    ) -> Self::Result;
    fn visit_array_type(&mut self, r#type: &ArrayType, context: &mut Self::Context)
        -> Self::Result;
    fn visit_map_type(&mut self, r#type: &MapType, context: &mut Self::Context) -> Self::Result;
    fn visit_transplanted_type(
        &mut self,
        r#type: &TransplantedType,
        context: &mut Self::Context,
    ) -> Self::Result;
}

// ============================================================================
// Operators, Modifiers & Comments
// ============================================================================

/// Unary operators in the output AST.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UnaryOperator {
    Minus,
    Plus,
    Increment,
    Decrement,
}

impl UnaryOperator {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Minus => "-",
            Self::Plus => "+",
            Self::Increment => "++",
            Self::Decrement => "--",
        }
    }
}

/// Binary operators in the output AST.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BinaryOperator {
    Equals,
    NotEquals,
    Assign,
    Identical,
    NotIdentical,
    Minus,
    Plus,
    Divide,
    Multiply,
    Modulo,
    And,
    Or,
    BitwiseOr,
    BitwiseAnd,
    Lower,
    LowerEquals,
    Bigger,
    BiggerEquals,
    NullishCoalesce,
    Exponentiation,
    In,
    InstanceOf,
    AdditionAssignment,
    SubtractionAssignment,
    MultiplicationAssignment,
    DivisionAssignment,
    RemainderAssignment,
    ExponentiationAssignment,
    AndAssignment,
    OrAssignment,
    NullishCoalesceAssignment,
}

impl BinaryOperator {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::And => "&&",
            Self::Bigger => ">",
            Self::BiggerEquals => ">=",
            Self::BitwiseOr => "|",
            Self::BitwiseAnd => "&",
            Self::Divide => "/",
            Self::Assign => "=",
            Self::Equals => "==",
            Self::Identical => "===",
            Self::Lower => "<",
            Self::LowerEquals => "<=",
            Self::Minus => "-",
            Self::Modulo => "%",
            Self::Exponentiation => "**",
            Self::Multiply => "*",
            Self::NotEquals => "!=",
            Self::NotIdentical => "!==",
            Self::NullishCoalesce => "??",
            Self::Or => "||",
            Self::Plus => "+",
            Self::In => "in",
            Self::InstanceOf => "instanceof",
            Self::AdditionAssignment => "+=",
            Self::SubtractionAssignment => "-=",
            Self::MultiplicationAssignment => "*=",
            Self::DivisionAssignment => "/=",
            Self::RemainderAssignment => "%=",
            Self::ExponentiationAssignment => "**=",
            Self::AndAssignment => "&&=",
            Self::OrAssignment => "||=",
            Self::NullishCoalesceAssignment => "??=",
        }
    }

    pub const fn is_assignment(self) -> bool {
        matches!(
            self,
            Self::Assign
                | Self::AdditionAssignment
                | Self::SubtractionAssignment
                | Self::MultiplicationAssignment
                | Self::DivisionAssignment
                | Self::RemainderAssignment
                | Self::ExponentiationAssignment
                | Self::AndAssignment
                | Self::OrAssignment
                | Self::NullishCoalesceAssignment
        )
    }
}

/// Modifiers applied to an output [`Statement`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct StmtModifier(pub u8);

impl StmtModifier {
    #[allow(non_upper_case_globals)]
    pub const None: Self = Self(0);
    #[allow(non_upper_case_globals)]
    pub const Final: Self = Self(1 << 0);
    #[allow(non_upper_case_globals)]
    pub const Private: Self = Self(1 << 1);
    #[allow(non_upper_case_globals)]
    pub const Exported: Self = Self(1 << 2);
    #[allow(non_upper_case_globals)]
    pub const Static: Self = Self(1 << 3);

    pub const NONE: Self = Self(0);
    pub const FINAL: Self = Self(1 << 0);
    pub const PRIVATE: Self = Self(1 << 1);
    pub const EXPORTED: Self = Self(1 << 2);
    pub const STATIC: Self = Self(1 << 3);

    pub const fn bits(self) -> u8 {
        self.0
    }

    pub const fn has_modifier(self, modifier: Self) -> bool {
        (self.0 & modifier.0) != 0
    }
}

impl BitOr for StmtModifier {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }
}

impl BitOrAssign for StmtModifier {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

impl BitAnd for StmtModifier {
    type Output = Self;

    fn bitand(self, rhs: Self) -> Self::Output {
        Self(self.0 & rhs.0)
    }
}

impl BitAndAssign for StmtModifier {
    fn bitand_assign(&mut self, rhs: Self) {
        self.0 &= rhs.0;
    }
}

/// Supported `JSDoc` tag names.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum JSDocTagName {
    Desc,
    Id,
    Meaning,
    Suppress,
    Custom(String),
}

impl JSDocTagName {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Desc => "desc",
            Self::Id => "id",
            Self::Meaning => "meaning",
            Self::Suppress => "suppress",
            Self::Custom(s) => s,
        }
    }
}

impl fmt::Display for JSDocTagName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl From<&str> for JSDocTagName {
    fn from(s: &str) -> Self {
        match s {
            "desc" => Self::Desc,
            "id" => Self::Id,
            "meaning" => Self::Meaning,
            "suppress" => Self::Suppress,
            other => Self::Custom(other.to_string()),
        }
    }
}

/// Single tag or plain-text entry inside a [`JSDocComment`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct JSDocTag {
    pub tag_name: Option<JSDocTagName>,
    pub text: Option<String>,
}

impl JSDocTag {
    pub fn new(tag_name: Option<JSDocTagName>, text: Option<String>) -> Self {
        Self { tag_name, text }
    }

    pub fn with_tag(tag_name: JSDocTagName, text: Option<impl Into<String>>) -> Self {
        Self {
            tag_name: Some(tag_name),
            text: text.map(Into::into),
        }
    }

    pub fn plain_text(text: impl Into<String>) -> Self {
        Self {
            tag_name: None,
            text: Some(text.into()),
        }
    }
}

fn tag_to_string(tag: &JSDocTag) -> String {
    let mut out = String::new();
    if let Some(tag_name) = &tag.tag_name
        && !tag_name.as_str().is_empty()
    {
        out.push_str(" @");
        out.push_str(tag_name.as_str());
    }
    if let Some(text) = &tag.text
        && !text.is_empty()
    {
        assert!(
            !text.contains("/*") && !text.contains("*/"),
            "JSDoc text cannot contain \"/*\" and \"*/\""
        );
        out.push(' ');
        out.push_str(&text.replace('@', "\\@"));
    }
    out
}

fn serialize_tags(tags: &[JSDocTag]) -> String {
    if tags.is_empty() {
        return String::new();
    }

    if tags.len() == 1
        && tags[0]
            .tag_name
            .as_ref()
            .is_some_and(|n| !n.as_str().is_empty())
        && tags[0].text.as_deref().unwrap_or("").is_empty()
    {
        return format!("*{} ", tag_to_string(&tags[0]));
    }

    let mut out = String::from("*\n");
    for tag in tags {
        out.push_str(" *");
        out.push_str(&tag_to_string(tag).replace('\n', "\n * "));
        out.push('\n');
    }
    out.push(' ');
    out
}

/// Structured `JSDoc` comment (`/** ... */`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct JSDocComment {
    pub tags: Vec<JSDocTag>,
}

impl JSDocComment {
    pub fn new(tags: Vec<JSDocTag>) -> Self {
        Self { tags }
    }
}

impl fmt::Display for JSDocComment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&serialize_tags(&self.tags))
    }
}

/// Leading comment attached to an [`Expression`], [`Statement`], or map property assignment.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LeadingComment {
    pub text: String,
    pub multiline: bool,
    pub trailing_newline: bool,
    pub jsdoc: Option<JSDocComment>,
}

impl LeadingComment {
    pub fn new(text: impl Into<String>, multiline: bool, trailing_newline: bool) -> Self {
        Self {
            text: text.into(),
            multiline,
            trailing_newline,
            jsdoc: None,
        }
    }

    pub fn from_jsdoc(jsdoc: JSDocComment) -> Self {
        Self {
            text: String::new(),
            multiline: true,
            trailing_newline: true,
            jsdoc: Some(jsdoc),
        }
    }

    pub fn is_jsdoc(&self) -> bool {
        self.jsdoc.is_some()
    }
}

impl From<JSDocComment> for LeadingComment {
    fn from(jsdoc: JSDocComment) -> Self {
        Self::from_jsdoc(jsdoc)
    }
}

impl fmt::Display for LeadingComment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(jsdoc) = &self.jsdoc {
            fmt::Display::fmt(jsdoc, f)
        } else if self.multiline {
            write!(f, " {} ", self.text)
        } else {
            f.write_str(&self.text)
        }
    }
}

// ============================================================================
// Equivalence Helpers
// ============================================================================

/// Trait for AST items that support structural value equivalence checks.
pub trait Equivalent {
    fn is_equivalent(&self, other: &Self) -> bool;
}

/// Null-safe equivalence comparison matching TypeScript's `nullSafeIsEquivalent`.
pub fn null_safe_is_equivalent<T: Equivalent>(base: Option<&T>, other: Option<&T>) -> bool {
    match (base, other) {
        (Some(a), Some(b)) => a.is_equivalent(b),
        (None, None) => true,
        _ => false,
    }
}

/// Element-wise equivalence comparison using a custom predicate.
pub fn are_all_equivalent_predicate<T>(
    base: &[T],
    other: &[T],
    predicate: impl Fn(&T, &T) -> bool,
) -> bool {
    base.len() == other.len() && base.iter().zip(other.iter()).all(|(a, b)| predicate(a, b))
}

/// Element-wise equivalence comparison matching TypeScript's `areAllEquivalent`.
pub fn are_all_equivalent<T: Equivalent>(base: &[T], other: &[T]) -> bool {
    are_all_equivalent_predicate(base, other, Equivalent::is_equivalent)
}

// ============================================================================
// Expressions
// ============================================================================

/// Primitive value stored inside a [`LiteralExpr`].
#[derive(Debug, Clone)]
pub enum LiteralValue {
    Null,
    Undefined,
    Bool(bool),
    Int(i64),
    Number(f64),
    String(String),
}

impl PartialEq for LiteralValue {
    #[allow(clippy::float_cmp)]
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Null, Self::Null) | (Self::Undefined, Self::Undefined) => true,
            (Self::Bool(a), Self::Bool(b)) => a == b,
            (Self::Int(a), Self::Int(b)) => a == b,
            (Self::Number(a), Self::Number(b)) => a == b,
            (Self::Int(a), Self::Number(b)) | (Self::Number(b), Self::Int(a)) => {
                (*a as f64) == *b && ((*b as i64 as f64) != *b || *a == (*b as i64))
            }
            (Self::String(a), Self::String(b)) => a == b,
            _ => false,
        }
    }
}

impl fmt::Display for LiteralValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Null => f.write_str("null"),
            Self::Undefined => f.write_str("undefined"),
            Self::Bool(b) => write!(f, "{b}"),
            Self::Int(i) => write!(f, "{i}"),
            Self::Number(n) => f.write_str(&format_js_number(*n)),
            Self::String(s) => f.write_str(s),
        }
    }
}

impl From<bool> for LiteralValue {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

impl From<i32> for LiteralValue {
    fn from(value: i32) -> Self {
        Self::Int(i64::from(value))
    }
}

impl From<i64> for LiteralValue {
    fn from(value: i64) -> Self {
        Self::Int(value)
    }
}

impl From<usize> for LiteralValue {
    fn from(value: usize) -> Self {
        Self::Int(value as i64)
    }
}

impl From<f64> for LiteralValue {
    fn from(value: f64) -> Self {
        Self::Number(value)
    }
}

impl From<&str> for LiteralValue {
    fn from(value: &str) -> Self {
        Self::String(value.to_string())
    }
}

impl From<String> for LiteralValue {
    fn from(value: String) -> Self {
        Self::String(value)
    }
}

/// Variable read expression (`foo`).
#[derive(Debug, Clone, PartialEq)]
pub struct ReadVarExpr {
    pub name: String,
    pub r#type: Option<Type>,
    pub source_span: Option<ParseSourceSpan>,
    pub leading_comments: Vec<LeadingComment>,
}

impl ReadVarExpr {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            r#type: None,
            source_span: None,
            leading_comments: Vec::new(),
        }
    }

    pub fn with_details(
        name: impl Into<String>,
        r#type: Option<Type>,
        source_span: Option<ParseSourceSpan>,
        leading_comments: Vec<LeadingComment>,
    ) -> Self {
        Self {
            name: name.into(),
            r#type,
            source_span,
            leading_comments,
        }
    }

    /// Assigns `value` to this variable using a `BinaryOperator::Assign` expression (`name = value`).
    pub fn set(&self, value: Expression) -> BinaryOperatorExpr {
        BinaryOperatorExpr::new(
            BinaryOperator::Assign,
            Expression::ReadVar(self.clone()),
            value,
            None,
            self.source_span.clone(),
            Vec::new(),
        )
    }

    /// Creates a [`WriteVarExpr`] assigning `value` to this variable.
    pub fn write(&self, value: Expression) -> WriteVarExpr {
        WriteVarExpr::new(
            self.name.clone(),
            value,
            self.r#type.clone(),
            self.source_span.clone(),
        )
    }
}

/// Variable write expression (`name = value`).
#[derive(Debug, Clone, PartialEq)]
pub struct WriteVarExpr {
    pub name: String,
    pub value: Box<Expression>,
    pub r#type: Option<Type>,
    pub source_span: Option<ParseSourceSpan>,
    pub leading_comments: Vec<LeadingComment>,
}

impl WriteVarExpr {
    pub fn new(
        name: impl Into<String>,
        value: Expression,
        r#type: Option<Type>,
        source_span: Option<ParseSourceSpan>,
    ) -> Self {
        let resolved_type = r#type.or_else(|| value.get_type().cloned());
        Self {
            name: name.into(),
            value: Box::new(value),
            r#type: resolved_type,
            source_span,
            leading_comments: Vec::new(),
        }
    }

    pub fn to_decl_stmt(&self, r#type: Option<Type>, modifiers: StmtModifier) -> DeclareVarStmt {
        DeclareVarStmt::new(
            self.name.clone(),
            Some((*self.value).clone()),
            r#type.or_else(|| self.r#type.clone()),
            modifiers,
            self.source_span.clone(),
            Vec::new(),
        )
    }

    pub fn to_const_decl(&self) -> DeclareVarStmt {
        self.to_decl_stmt(Some(INFERRED_TYPE), StmtModifier::Final)
    }
}

/// Keyed element write expression (`receiver[index] = value`).
#[derive(Debug, Clone, PartialEq)]
pub struct WriteKeyExpr {
    pub receiver: Box<Expression>,
    pub index: Box<Expression>,
    pub value: Box<Expression>,
    pub r#type: Option<Type>,
    pub source_span: Option<ParseSourceSpan>,
    pub leading_comments: Vec<LeadingComment>,
}

impl WriteKeyExpr {
    pub fn new(
        receiver: Expression,
        index: Expression,
        value: Expression,
        r#type: Option<Type>,
        source_span: Option<ParseSourceSpan>,
    ) -> Self {
        let resolved_type = r#type.or_else(|| value.get_type().cloned());
        Self {
            receiver: Box::new(receiver),
            index: Box::new(index),
            value: Box::new(value),
            r#type: resolved_type,
            source_span,
            leading_comments: Vec::new(),
        }
    }
}

/// Property write expression (`receiver.name = value`).
#[derive(Debug, Clone, PartialEq)]
pub struct WritePropExpr {
    pub receiver: Box<Expression>,
    pub name: String,
    pub value: Box<Expression>,
    pub r#type: Option<Type>,
    pub source_span: Option<ParseSourceSpan>,
    pub leading_comments: Vec<LeadingComment>,
}

impl WritePropExpr {
    pub fn new(
        receiver: Expression,
        name: impl Into<String>,
        value: Expression,
        r#type: Option<Type>,
        source_span: Option<ParseSourceSpan>,
    ) -> Self {
        let resolved_type = r#type.or_else(|| value.get_type().cloned());
        Self {
            receiver: Box::new(receiver),
            name: name.into(),
            value: Box::new(value),
            r#type: resolved_type,
            source_span,
            leading_comments: Vec::new(),
        }
    }
}

/// `typeof expr` expression.
#[derive(Debug, Clone, PartialEq)]
pub struct TypeofExpr {
    pub expr: Box<Expression>,
    pub r#type: Option<Type>,
    pub source_span: Option<ParseSourceSpan>,
    pub leading_comments: Vec<LeadingComment>,
}

impl TypeofExpr {
    pub fn new(expr: Expression) -> Self {
        Self {
            expr: Box::new(expr),
            r#type: None,
            source_span: None,
            leading_comments: Vec::new(),
        }
    }
}

/// `void expr` expression.
#[derive(Debug, Clone, PartialEq)]
pub struct VoidExpr {
    pub expr: Box<Expression>,
    pub r#type: Option<Type>,
    pub source_span: Option<ParseSourceSpan>,
    pub leading_comments: Vec<LeadingComment>,
}

impl VoidExpr {
    pub fn new(expr: Expression) -> Self {
        Self {
            expr: Box::new(expr),
            r#type: None,
            source_span: None,
            leading_comments: Vec::new(),
        }
    }
}

/// Opaque host AST node wrapped as an output [`Expression`].
#[derive(Debug, Clone, PartialEq)]
pub struct WrappedNodeExpr {
    pub node: WrappedNode,
    pub r#type: Option<Type>,
    pub source_span: Option<ParseSourceSpan>,
    pub leading_comments: Vec<LeadingComment>,
}

impl WrappedNodeExpr {
    pub fn new<T: Any + fmt::Debug + Send + Sync>(node: T) -> Self {
        Self {
            node: WrappedNode::new(node),
            r#type: None,
            source_span: None,
            leading_comments: Vec::new(),
        }
    }

    pub fn from_wrapped(
        node: WrappedNode,
        r#type: Option<Type>,
        source_span: Option<ParseSourceSpan>,
        leading_comments: Vec<LeadingComment>,
    ) -> Self {
        Self {
            node,
            r#type,
            source_span,
            leading_comments,
        }
    }
}

/// Function or method invocation expression (`fn(arg1, arg2)` or `fn?.(arg1)`).
#[derive(Debug, Clone, PartialEq)]
pub struct InvokeFunctionExpr {
    pub fn_expr: Box<Expression>,
    pub args: Vec<Expression>,
    pub r#type: Option<Type>,
    pub source_span: Option<ParseSourceSpan>,
    pub pure: bool,
    pub leading_comments: Vec<LeadingComment>,
    pub is_optional: bool,
}

impl InvokeFunctionExpr {
    pub fn new(
        fn_expr: Expression,
        args: Vec<Expression>,
        r#type: Option<Type>,
        source_span: Option<ParseSourceSpan>,
        pure: bool,
    ) -> Self {
        Self {
            fn_expr: Box::new(fn_expr),
            args,
            r#type,
            source_span,
            pure,
            leading_comments: Vec::new(),
            is_optional: false,
        }
    }

    /// Alias for `fn_expr`, matching TypeScript's `get receiver()`.
    pub fn receiver(&self) -> &Expression {
        &self.fn_expr
    }
}

/// Tagged template literal expression (`` tag`...` ``).
#[derive(Debug, Clone, PartialEq)]
pub struct TaggedTemplateLiteralExpr {
    pub tag: Box<Expression>,
    pub template: TemplateLiteralExpr,
    pub r#type: Option<Type>,
    pub source_span: Option<ParseSourceSpan>,
    pub leading_comments: Vec<LeadingComment>,
}

impl TaggedTemplateLiteralExpr {
    pub fn new(
        tag: Expression,
        template: TemplateLiteralExpr,
        r#type: Option<Type>,
        source_span: Option<ParseSourceSpan>,
    ) -> Self {
        Self {
            tag: Box::new(tag),
            template,
            r#type,
            source_span,
            leading_comments: Vec::new(),
        }
    }
}

/// `new ClassExpr(args...)` instantiation expression.
#[derive(Debug, Clone, PartialEq)]
pub struct InstantiateExpr {
    pub class_expr: Box<Expression>,
    pub args: Vec<Expression>,
    pub r#type: Option<Type>,
    pub source_span: Option<ParseSourceSpan>,
    pub leading_comments: Vec<LeadingComment>,
}

impl InstantiateExpr {
    pub fn new(
        class_expr: Expression,
        args: Vec<Expression>,
        r#type: Option<Type>,
        source_span: Option<ParseSourceSpan>,
    ) -> Self {
        Self {
            class_expr: Box::new(class_expr),
            args,
            r#type,
            source_span,
            leading_comments: Vec::new(),
        }
    }
}

/// Regular expression literal (`/body/flags`).
#[derive(Debug, Clone, PartialEq)]
pub struct RegularExpressionLiteralExpr {
    pub body: String,
    pub flags: Option<String>,
    pub r#type: Option<Type>,
    pub source_span: Option<ParseSourceSpan>,
    pub leading_comments: Vec<LeadingComment>,
}

impl RegularExpressionLiteralExpr {
    pub fn new(
        body: impl Into<String>,
        flags: Option<String>,
        source_span: Option<ParseSourceSpan>,
    ) -> Self {
        Self {
            body: body.into(),
            flags,
            r#type: None,
            source_span,
            leading_comments: Vec::new(),
        }
    }
}

/// Primitive literal expression.
#[derive(Debug, Clone, PartialEq)]
pub struct LiteralExpr {
    pub value: LiteralValue,
    pub r#type: Option<Type>,
    pub source_span: Option<ParseSourceSpan>,
    pub leading_comments: Vec<LeadingComment>,
}

impl LiteralExpr {
    pub fn new(
        value: impl Into<LiteralValue>,
        r#type: Option<Type>,
        source_span: Option<ParseSourceSpan>,
    ) -> Self {
        Self {
            value: value.into(),
            r#type,
            source_span,
            leading_comments: Vec::new(),
        }
    }
}

/// Untagged template literal expression (`` `head${expr}tail` ``).
#[derive(Debug, Clone, PartialEq)]
pub struct TemplateLiteralExpr {
    pub elements: Vec<TemplateLiteralElementExpr>,
    pub expressions: Vec<Expression>,
    pub r#type: Option<Type>,
    pub source_span: Option<ParseSourceSpan>,
    pub leading_comments: Vec<LeadingComment>,
}

impl TemplateLiteralExpr {
    pub fn new(elements: Vec<TemplateLiteralElementExpr>, expressions: Vec<Expression>) -> Self {
        Self {
            elements,
            expressions,
            r#type: None,
            source_span: None,
            leading_comments: Vec::new(),
        }
    }
}

/// Static text chunk inside a [`TemplateLiteralExpr`].
#[derive(Debug, Clone, PartialEq)]
pub struct TemplateLiteralElementExpr {
    pub text: String,
    pub raw_text: String,
    pub r#type: Option<Type>,
    pub source_span: Option<ParseSourceSpan>,
    pub leading_comments: Vec<LeadingComment>,
}

impl TemplateLiteralElementExpr {
    pub fn new(
        text: impl Into<String>,
        source_span: Option<ParseSourceSpan>,
        raw_text: Option<String>,
    ) -> Self {
        let text = text.into();
        let raw_text =
            raw_text.unwrap_or_else(|| escape_for_template_literal(&escape_slashes(&text)));
        Self {
            text,
            raw_text,
            r#type: Some(STRING_TYPE),
            source_span,
            leading_comments: Vec::new(),
        }
    }
}

impl Equivalent for TemplateLiteralElementExpr {
    fn is_equivalent(&self, other: &Self) -> bool {
        self.text == other.text && self.raw_text == other.raw_text
    }
}

// ============================================================================
// LocalizedString (`$localize`)
// ============================================================================

const MEANING_SEPARATOR: char = '|';
const ID_SEPARATOR: &str = "@@";
const LEGACY_ID_INDICATOR: char = '\u{241F}'; // '␟'

/// Metadata block attached to a [`LocalizedString`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct I18nMetaBlock {
    pub id: Option<String>,
    pub custom_id: Option<String>,
    pub legacy_ids: Vec<String>,
    pub description: Option<String>,
    pub meaning: Option<String>,
}

impl I18nMetaBlock {
    pub fn new() -> Self {
        Self::default()
    }
}

impl From<&Message> for I18nMetaBlock {
    fn from(msg: &Message) -> Self {
        Self {
            id: (!msg.id.is_empty()).then(|| msg.id.clone()),
            custom_id: (!msg.custom_id.is_empty()).then(|| msg.custom_id.clone()),
            legacy_ids: msg.legacy_ids.clone(),
            description: (!msg.description.is_empty()).then(|| msg.description.clone()),
            meaning: (!msg.meaning.is_empty()).then(|| msg.meaning.clone()),
        }
    }
}

impl From<I18nMeta> for I18nMetaBlock {
    fn from(meta: I18nMeta) -> Self {
        match meta {
            I18nMeta::Message(msg) => Self::from(&*msg),
            I18nMeta::Node(_) => Self::default(),
        }
    }
}

/// Static message fragment in a [`LocalizedString`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiteralPiece {
    pub text: String,
    pub source_span: Option<ParseSourceSpan>,
}

impl LiteralPiece {
    pub fn new(text: impl Into<String>, source_span: impl Into<Option<ParseSourceSpan>>) -> Self {
        Self {
            text: text.into(),
            source_span: source_span.into(),
        }
    }
}

/// Placeholder metadata piece in a [`LocalizedString`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceholderPiece {
    pub text: String,
    pub source_span: Option<ParseSourceSpan>,
    pub associated_message: Option<Box<Message>>,
}

impl PlaceholderPiece {
    pub fn new(
        text: impl Into<String>,
        source_span: impl Into<Option<ParseSourceSpan>>,
        associated_message: Option<Message>,
    ) -> Self {
        Self {
            text: text.into(),
            source_span: source_span.into(),
            associated_message: associated_message.map(Box::new),
        }
    }
}

/// Union of [`LiteralPiece`] and [`PlaceholderPiece`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessagePiece {
    Literal(LiteralPiece),
    Placeholder(PlaceholderPiece),
}

/// Cooked and raw strings of a `$localize` template literal element, along with its source span.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CookedRawString {
    pub cooked: String,
    pub raw: String,
    pub range: Option<ParseSourceSpan>,
}

fn escape_slashes(s: &str) -> String {
    s.replace('\\', "\\\\")
}

fn escape_starting_colon(s: &str) -> String {
    if let Some(rest) = s.strip_prefix(':') {
        format!("\\:{rest}")
    } else {
        s.to_string()
    }
}

fn escape_colons(s: &str) -> String {
    s.replace(':', "\\:")
}

fn escape_for_template_literal(s: &str) -> String {
    s.replace('`', "\\`").replace("${", "$\\{")
}

fn create_cooked_raw_string(
    meta_block: &str,
    message_part: &str,
    range: Option<ParseSourceSpan>,
) -> CookedRawString {
    if meta_block.is_empty() {
        CookedRawString {
            cooked: message_part.to_string(),
            raw: escape_for_template_literal(&escape_starting_colon(&escape_slashes(message_part))),
            range,
        }
    } else {
        CookedRawString {
            cooked: format!(":{meta_block}:{message_part}"),
            raw: escape_for_template_literal(&format!(
                ":{}:{}",
                escape_colons(&escape_slashes(meta_block)),
                escape_slashes(message_part)
            )),
            range,
        }
    }
}

/// `$localize` tagged template expression for Angular runtime i18n.
#[derive(Debug, Clone, PartialEq)]
pub struct LocalizedString {
    pub meta_block: Box<I18nMetaBlock>,
    pub message_parts: Vec<LiteralPiece>,
    pub place_holder_names: Vec<PlaceholderPiece>,
    pub expressions: Vec<Expression>,
    pub r#type: Option<Type>,
    pub source_span: Option<ParseSourceSpan>,
    pub leading_comments: Vec<LeadingComment>,
}

impl LocalizedString {
    pub fn new(
        meta_block: I18nMetaBlock,
        message_parts: Vec<LiteralPiece>,
        place_holder_names: Vec<PlaceholderPiece>,
        expressions: Vec<Expression>,
        source_span: Option<ParseSourceSpan>,
    ) -> Self {
        Self {
            meta_block: Box::new(meta_block),
            message_parts,
            place_holder_names,
            expressions,
            r#type: Some(STRING_TYPE),
            source_span,
            leading_comments: Vec::new(),
        }
    }

    /// Serializes the metadata block and initial message part into cooked/raw `$localize` head
    /// strings.
    pub fn serialize_i18n_head(&self) -> CookedRawString {
        let mut meta_block = self
            .meta_block
            .description
            .as_deref()
            .unwrap_or("")
            .to_string();
        if let Some(meaning) = self.meta_block.meaning.as_deref()
            && !meaning.is_empty()
        {
            meta_block = format!("{meaning}{MEANING_SEPARATOR}{meta_block}");
        }
        if let Some(custom_id) = self.meta_block.custom_id.as_deref()
            && !custom_id.is_empty()
        {
            meta_block = format!("{meta_block}{ID_SEPARATOR}{custom_id}");
        }
        for legacy_id in &self.meta_block.legacy_ids {
            meta_block.push(LEGACY_ID_INDICATOR);
            meta_block.push_str(legacy_id);
        }
        let head_text = self
            .message_parts
            .first()
            .map_or("", |part| part.text.as_str());
        create_cooked_raw_string(&meta_block, head_text, self.get_message_part_source_span(0))
    }

    pub fn get_message_part_source_span(&self, i: usize) -> Option<ParseSourceSpan> {
        self.message_parts
            .get(i)
            .and_then(|p| p.source_span.clone())
            .or_else(|| self.source_span.clone())
    }

    pub fn get_placeholder_source_span(&self, i: usize) -> Option<ParseSourceSpan> {
        self.place_holder_names
            .get(i)
            .and_then(|p| p.source_span.clone())
            .or_else(|| {
                self.expressions
                    .get(i)
                    .and_then(|e| e.source_span().cloned())
            })
            .or_else(|| self.source_span.clone())
    }

    /// Serializes placeholder `part_index - 1` and message part `part_index` into cooked/raw
    /// `$localize` template tail strings.
    pub fn serialize_i18n_template_part(&self, part_index: usize) -> CookedRawString {
        let placeholder = &self.place_holder_names[part_index - 1];
        let message_part = &self.message_parts[part_index];
        let mut meta_block = placeholder.text.clone();
        if let Some(assoc) = &placeholder.associated_message
            && assoc.legacy_ids.is_empty()
        {
            let msg_id = compute_msg_id(&assoc.message_string, &assoc.meaning);
            meta_block = format!("{meta_block}{ID_SEPARATOR}{msg_id}");
        }
        create_cooked_raw_string(
            &meta_block,
            &message_part.text,
            self.get_message_part_source_span(part_index),
        )
    }
}

// ============================================================================
// Remaining Expression Nodes
// ============================================================================

/// Reference to a symbol imported from an external module (e.g. `@angular/core`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ExternalReference {
    pub module_name: Option<Cow<'static, str>>,
    pub name: Option<Cow<'static, str>>,
}

impl ExternalReference {
    pub fn new(module_name: Option<impl Into<String>>, name: Option<impl Into<String>>) -> Self {
        Self {
            module_name: module_name.map(|m| Cow::Owned(m.into())),
            name: name.map(|n| Cow::Owned(n.into())),
        }
    }

    #[inline]
    pub const fn new_static(
        module_name: Option<&'static str>,
        name: Option<&'static str>,
    ) -> Self {
        Self {
            module_name: match module_name {
                Some(m) => Some(Cow::Borrowed(m)),
                None => None,
            },
            name: match name {
                Some(n) => Some(Cow::Borrowed(n)),
                None => None,
            },
        }
    }
}

/// External symbol reference expression.
#[derive(Debug, Clone, PartialEq)]
pub struct ExternalExpr {
    pub value: ExternalReference,
    pub r#type: Option<Type>,
    pub type_params: Option<Vec<Type>>,
    pub source_span: Option<ParseSourceSpan>,
    pub leading_comments: Vec<LeadingComment>,
}

impl ExternalExpr {
    pub fn new(
        value: ExternalReference,
        r#type: Option<Type>,
        type_params: Option<Vec<Type>>,
        source_span: Option<ParseSourceSpan>,
    ) -> Self {
        Self {
            value,
            r#type,
            type_params,
            source_span,
            leading_comments: Vec::new(),
        }
    }
}

/// Ternary conditional expression (`condition ? true_case : false_case`).
#[derive(Debug, Clone, PartialEq)]
pub struct ConditionalExpr {
    pub condition: Box<Expression>,
    pub true_case: Box<Expression>,
    pub false_case: Option<Box<Expression>>,
    pub r#type: Option<Type>,
    pub source_span: Option<ParseSourceSpan>,
    pub leading_comments: Vec<LeadingComment>,
}

impl ConditionalExpr {
    pub fn new(
        condition: Expression,
        true_case: Expression,
        false_case: Option<Expression>,
        r#type: Option<Type>,
        source_span: Option<ParseSourceSpan>,
    ) -> Self {
        let resolved_type = r#type.or_else(|| true_case.get_type().cloned());
        Self {
            condition: Box::new(condition),
            true_case: Box::new(true_case),
            false_case: false_case.map(Box::new),
            r#type: resolved_type,
            source_span,
            leading_comments: Vec::new(),
        }
    }
}

/// Target of a [`DynamicImportExpr`] (`import('...')` or `import(expr)`).
#[derive(Debug, Clone, PartialEq)]
pub enum DynamicImportUrl {
    String(String),
    Expr(Box<Expression>),
}

impl From<&str> for DynamicImportUrl {
    fn from(s: &str) -> Self {
        Self::String(s.to_string())
    }
}

impl From<String> for DynamicImportUrl {
    fn from(s: String) -> Self {
        Self::String(s)
    }
}

impl From<Expression> for DynamicImportUrl {
    fn from(e: Expression) -> Self {
        Self::Expr(Box::new(e))
    }
}

/// Dynamic `import(...)` expression.
#[derive(Debug, Clone, PartialEq)]
pub struct DynamicImportExpr {
    pub url: DynamicImportUrl,
    pub source_span: Option<ParseSourceSpan>,
    pub url_comment: Option<String>,
    pub r#type: Option<Type>,
    pub leading_comments: Vec<LeadingComment>,
}

impl DynamicImportExpr {
    pub fn new(
        url: impl Into<DynamicImportUrl>,
        source_span: Option<ParseSourceSpan>,
        url_comment: Option<String>,
    ) -> Self {
        Self {
            url: url.into(),
            source_span,
            url_comment,
            r#type: None,
            leading_comments: Vec::new(),
        }
    }
}

/// Logical negation expression (`!condition`).
#[derive(Debug, Clone, PartialEq)]
pub struct NotExpr {
    pub condition: Box<Expression>,
    pub r#type: Option<Type>,
    pub source_span: Option<ParseSourceSpan>,
    pub leading_comments: Vec<LeadingComment>,
}

impl NotExpr {
    pub fn new(condition: Expression, source_span: Option<ParseSourceSpan>) -> Self {
        Self {
            condition: Box::new(condition),
            r#type: Some(BOOL_TYPE),
            source_span,
            leading_comments: Vec::new(),
        }
    }
}

/// Formal parameter of a [`FunctionExpr`], [`ArrowFunctionExpr`], or [`DeclareFunctionStmt`].
#[derive(Debug, Clone, PartialEq)]
pub struct FnParam {
    pub name: String,
    pub r#type: Option<Type>,
}

impl FnParam {
    pub fn new(name: impl Into<String>, r#type: Option<Type>) -> Self {
        Self {
            name: name.into(),
            r#type,
        }
    }
}

impl Equivalent for FnParam {
    fn is_equivalent(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

/// Function expression (`function name(params) { statements }`).
#[derive(Debug, Clone, PartialEq)]
pub struct FunctionExpr {
    pub params: Vec<FnParam>,
    pub statements: Vec<Statement>,
    pub r#type: Option<Type>,
    pub source_span: Option<ParseSourceSpan>,
    pub name: Option<String>,
    pub leading_comments: Vec<LeadingComment>,
}

impl FunctionExpr {
    pub fn new(
        params: Vec<FnParam>,
        statements: Vec<Statement>,
        r#type: Option<Type>,
        source_span: Option<ParseSourceSpan>,
        name: Option<String>,
        leading_comments: Vec<LeadingComment>,
    ) -> Self {
        Self {
            params,
            statements,
            r#type,
            source_span,
            name,
            leading_comments,
        }
    }

    pub fn to_decl_stmt(
        &self,
        name: impl Into<String>,
        modifiers: StmtModifier,
    ) -> DeclareFunctionStmt {
        DeclareFunctionStmt::new(
            name,
            self.params.clone(),
            self.statements.clone(),
            self.r#type.clone(),
            modifiers,
            self.source_span.clone(),
            Vec::new(),
        )
    }

    pub fn into_decl_stmt(
        self,
        name: impl Into<String>,
        modifiers: StmtModifier,
    ) -> DeclareFunctionStmt {
        DeclareFunctionStmt::new(
            name,
            self.params,
            self.statements,
            self.r#type,
            modifiers,
            self.source_span,
            Vec::new(),
        )
    }

    pub fn is_equivalent_to_stmt(&self, stmt: &DeclareFunctionStmt) -> bool {
        are_all_equivalent(&self.params, &stmt.params)
            && are_all_equivalent(&self.statements, &stmt.statements)
    }
}

/// Body of an [`ArrowFunctionExpr`]: either a concise [`Expression`] (`() => expr`) or a block of
/// [`Statement`]s (`() => { ... }`).
#[derive(Debug, Clone, PartialEq)]
pub enum ArrowFunctionBody {
    Expr(Box<Expression>),
    Statements(Vec<Statement>),
}

impl From<Expression> for ArrowFunctionBody {
    fn from(expr: Expression) -> Self {
        Self::Expr(Box::new(expr))
    }
}

impl From<Vec<Statement>> for ArrowFunctionBody {
    fn from(stmts: Vec<Statement>) -> Self {
        Self::Statements(stmts)
    }
}

/// Arrow function expression (`(params) => body`).
#[derive(Debug, Clone, PartialEq)]
pub struct ArrowFunctionExpr {
    pub params: Vec<FnParam>,
    pub body: ArrowFunctionBody,
    pub r#type: Option<Type>,
    pub source_span: Option<ParseSourceSpan>,
    pub leading_comments: Vec<LeadingComment>,
}

impl ArrowFunctionExpr {
    pub fn new(
        params: Vec<FnParam>,
        body: impl Into<ArrowFunctionBody>,
        r#type: Option<Type>,
        source_span: Option<ParseSourceSpan>,
    ) -> Self {
        Self {
            params,
            body: body.into(),
            r#type,
            source_span,
            leading_comments: Vec::new(),
        }
    }

    pub fn to_decl_stmt(&self, name: impl Into<String>, modifiers: StmtModifier) -> DeclareVarStmt {
        DeclareVarStmt::new(
            name,
            Some(Expression::ArrowFunction(self.clone())),
            Some(INFERRED_TYPE),
            modifiers,
            self.source_span.clone(),
            Vec::new(),
        )
    }
}

/// Unary operator expression (`-x`, `+x`, `++x`, `x--`).
#[derive(Debug, Clone, PartialEq)]
pub struct UnaryOperatorExpr {
    pub operator: UnaryOperator,
    pub expr: Box<Expression>,
    pub r#type: Option<Type>,
    pub source_span: Option<ParseSourceSpan>,
    pub parens: bool,
    pub leading_comments: Vec<LeadingComment>,
    pub is_prefix: bool,
}

impl UnaryOperatorExpr {
    pub fn new(
        operator: UnaryOperator,
        expr: Expression,
        r#type: Option<Type>,
        source_span: Option<ParseSourceSpan>,
        parens: bool,
        leading_comments: Vec<LeadingComment>,
        is_prefix: bool,
    ) -> Self {
        Self {
            operator,
            expr: Box::new(expr),
            r#type: Some(r#type.unwrap_or(NUMBER_TYPE)),
            source_span,
            parens,
            leading_comments,
            is_prefix,
        }
    }
}

/// Explicitly parenthesized expression (`(expr)`).
#[derive(Debug, Clone, PartialEq)]
pub struct ParenthesizedExpr {
    pub expr: Box<Expression>,
    pub r#type: Option<Type>,
    pub source_span: Option<ParseSourceSpan>,
    pub leading_comments: Vec<LeadingComment>,
}

impl ParenthesizedExpr {
    pub fn new(expr: Expression) -> Self {
        Self {
            expr: Box::new(expr),
            r#type: None,
            source_span: None,
            leading_comments: Vec::new(),
        }
    }
}

/// Binary operator expression (`lhs + rhs`, `lhs && rhs`, `lhs = rhs`, etc.).
#[derive(Debug, Clone, PartialEq)]
pub struct BinaryOperatorExpr {
    pub operator: BinaryOperator,
    pub lhs: Box<Expression>,
    pub rhs: Box<Expression>,
    pub r#type: Option<Type>,
    pub source_span: Option<ParseSourceSpan>,
    pub leading_comments: Vec<LeadingComment>,
}

impl BinaryOperatorExpr {
    pub fn new(
        operator: BinaryOperator,
        lhs: Expression,
        rhs: Expression,
        r#type: Option<Type>,
        source_span: Option<ParseSourceSpan>,
        leading_comments: Vec<LeadingComment>,
    ) -> Self {
        let resolved_type = r#type.or_else(|| lhs.get_type().cloned());
        Self {
            operator,
            lhs: Box::new(lhs),
            rhs: Box::new(rhs),
            r#type: resolved_type,
            source_span,
            leading_comments,
        }
    }

    pub const fn is_assignment(&self) -> bool {
        self.operator.is_assignment()
    }
}

/// Property read expression (`receiver.name` or `receiver?.name`).
#[derive(Debug, Clone, PartialEq)]
pub struct ReadPropExpr {
    pub receiver: Box<Expression>,
    pub name: String,
    pub r#type: Option<Type>,
    pub source_span: Option<ParseSourceSpan>,
    pub leading_comments: Vec<LeadingComment>,
    pub is_optional: bool,
}

impl ReadPropExpr {
    pub fn new(
        receiver: Expression,
        name: impl Into<String>,
        r#type: Option<Type>,
        source_span: Option<ParseSourceSpan>,
    ) -> Self {
        Self {
            receiver: Box::new(receiver),
            name: name.into(),
            r#type,
            source_span,
            leading_comments: Vec::new(),
            is_optional: false,
        }
    }

    /// Alias for `name`, matching TypeScript's `get index()`.
    pub fn index(&self) -> &str {
        &self.name
    }

    pub fn set(&self, value: Expression) -> BinaryOperatorExpr {
        BinaryOperatorExpr::new(
            BinaryOperator::Assign,
            (*self.receiver).clone().prop(&self.name),
            value,
            None,
            self.source_span.clone(),
            Vec::new(),
        )
    }
}

/// Keyed element read expression (`receiver[index]` or `receiver?.[index]`).
#[derive(Debug, Clone, PartialEq)]
pub struct ReadKeyExpr {
    pub receiver: Box<Expression>,
    pub index: Box<Expression>,
    pub r#type: Option<Type>,
    pub source_span: Option<ParseSourceSpan>,
    pub leading_comments: Vec<LeadingComment>,
    pub is_optional: bool,
}

impl ReadKeyExpr {
    pub fn new(
        receiver: Expression,
        index: Expression,
        r#type: Option<Type>,
        source_span: Option<ParseSourceSpan>,
    ) -> Self {
        Self {
            receiver: Box::new(receiver),
            index: Box::new(index),
            r#type,
            source_span,
            leading_comments: Vec::new(),
            is_optional: false,
        }
    }

    pub fn set(&self, value: Expression) -> BinaryOperatorExpr {
        BinaryOperatorExpr::new(
            BinaryOperator::Assign,
            (*self.receiver).clone().key((*self.index).clone()),
            value,
            None,
            self.source_span.clone(),
            Vec::new(),
        )
    }
}

/// Array literal expression (`[e1, e2, ...]`).
#[derive(Debug, Clone, PartialEq)]
pub struct LiteralArrayExpr {
    pub entries: Vec<Expression>,
    pub r#type: Option<Type>,
    pub source_span: Option<ParseSourceSpan>,
    pub leading_comments: Vec<LeadingComment>,
}

impl LiteralArrayExpr {
    pub fn new(
        entries: Vec<Expression>,
        r#type: Option<Type>,
        source_span: Option<ParseSourceSpan>,
    ) -> Self {
        Self {
            entries,
            r#type,
            source_span,
            leading_comments: Vec::new(),
        }
    }
}

/// Key-value property assignment in a [`LiteralMapExpr`].
#[derive(Debug, Clone, PartialEq)]
pub struct LiteralMapPropertyAssignment {
    pub key: String,
    pub value: Expression,
    pub quoted: bool,
    pub leading_comments: Vec<LeadingComment>,
}

impl LiteralMapPropertyAssignment {
    pub fn new(key: impl Into<String>, value: Expression, quoted: bool) -> Self {
        Self {
            key: key.into(),
            value,
            quoted,
            leading_comments: Vec::new(),
        }
    }

    pub fn with_comments(
        key: impl Into<String>,
        value: Expression,
        quoted: bool,
        leading_comments: Vec<LeadingComment>,
    ) -> Self {
        Self {
            key: key.into(),
            value,
            quoted,
            leading_comments,
        }
    }

    pub fn is_constant(&self) -> bool {
        self.value.is_constant()
    }
}

impl Equivalent for LiteralMapPropertyAssignment {
    fn is_equivalent(&self, other: &Self) -> bool {
        self.key == other.key && self.value.is_equivalent(&other.value)
    }
}

/// Spread assignment (`...expr`) in a [`LiteralMapExpr`].
#[derive(Debug, Clone, PartialEq)]
pub struct LiteralMapSpreadAssignment {
    pub expression: Expression,
}

impl LiteralMapSpreadAssignment {
    pub fn new(expression: Expression) -> Self {
        Self { expression }
    }

    pub fn is_constant(&self) -> bool {
        self.expression.is_constant()
    }
}

impl Equivalent for LiteralMapSpreadAssignment {
    fn is_equivalent(&self, other: &Self) -> bool {
        self.expression.is_equivalent(&other.expression)
    }
}

/// Entry inside a [`LiteralMapExpr`].
#[derive(Debug, Clone, PartialEq)]
pub enum LiteralMapEntry {
    Property(LiteralMapPropertyAssignment),
    Spread(LiteralMapSpreadAssignment),
}

impl LiteralMapEntry {
    pub fn property(key: impl Into<String>, value: Expression, quoted: bool) -> Self {
        Self::Property(LiteralMapPropertyAssignment::new(key, value, quoted))
    }

    pub fn spread(expression: Expression) -> Self {
        Self::Spread(LiteralMapSpreadAssignment::new(expression))
    }

    pub fn is_constant(&self) -> bool {
        match self {
            Self::Property(p) => p.is_constant(),
            Self::Spread(s) => s.is_constant(),
        }
    }
}

impl Equivalent for LiteralMapEntry {
    fn is_equivalent(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Property(a), Self::Property(b)) => a.is_equivalent(b),
            (Self::Spread(a), Self::Spread(b)) => a.is_equivalent(b),
            _ => false,
        }
    }
}

/// Object literal expression (`{ a: 1, 'b': 2, ...rest }`).
#[derive(Debug, Clone, PartialEq)]
pub struct LiteralMapExpr {
    pub entries: Vec<LiteralMapEntry>,
    pub value_type: Option<Type>,
    pub r#type: Option<Type>,
    pub source_span: Option<ParseSourceSpan>,
    pub leading_comments: Vec<LeadingComment>,
}

impl LiteralMapExpr {
    pub fn new(
        entries: Vec<LiteralMapEntry>,
        map_type: Option<MapType>,
        source_span: Option<ParseSourceSpan>,
    ) -> Self {
        let value_type = map_type
            .as_ref()
            .and_then(|t| t.value_type.as_deref().cloned());
        let r#type = map_type.map(Type::Map);
        Self {
            entries,
            value_type,
            r#type,
            source_span,
            leading_comments: Vec::new(),
        }
    }
}

/// Comma sequence expression (`(e1, e2, ...)`).
#[derive(Debug, Clone, PartialEq)]
pub struct CommaExpr {
    pub parts: Vec<Expression>,
    pub r#type: Option<Type>,
    pub source_span: Option<ParseSourceSpan>,
    pub leading_comments: Vec<LeadingComment>,
}

impl CommaExpr {
    pub fn new(parts: Vec<Expression>, source_span: Option<ParseSourceSpan>) -> Self {
        let r#type = parts.last().and_then(|p| p.get_type().cloned());
        Self {
            parts,
            r#type,
            source_span,
            leading_comments: Vec::new(),
        }
    }
}

/// Spread element expression (`...expr`) in arrays or argument lists.
#[derive(Debug, Clone, PartialEq)]
pub struct SpreadElementExpr {
    pub expression: Box<Expression>,
    pub r#type: Option<Type>,
    pub source_span: Option<ParseSourceSpan>,
    pub leading_comments: Vec<LeadingComment>,
}

impl SpreadElementExpr {
    pub fn new(expression: Expression, source_span: Option<ParseSourceSpan>) -> Self {
        Self {
            expression: Box::new(expression),
            r#type: None,
            source_span,
            leading_comments: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct FixupState {
    original: Expression,
    resolved: Expression,
    shared: bool,
    r#type: Option<Type>,
}

/// Deferred constant-pool placeholder expression that resolves inline when referenced once and
/// promotes to a shared constant (`_c0`) when referenced multiple times.
#[derive(Debug, Clone)]
pub struct FixupExpr(Arc<RwLock<FixupState>>);

impl FixupExpr {
    pub fn new(resolved: Expression) -> Self {
        let r#type = resolved.get_type().cloned();
        Self(Arc::new(RwLock::new(FixupState {
            original: resolved.clone(),
            resolved,
            shared: false,
            r#type,
        })))
    }

    pub fn original(&self) -> Expression {
        self.0
            .read()
            .expect("FixupExpr lock should not be poisoned")
            .original
            .clone()
    }

    pub fn resolved(&self) -> Expression {
        self.0
            .read()
            .expect("FixupExpr lock should not be poisoned")
            .resolved
            .clone()
    }

    pub fn is_shared(&self) -> bool {
        self.0
            .read()
            .expect("FixupExpr lock should not be poisoned")
            .shared
    }

    pub fn get_type(&self) -> Option<Type> {
        self.0
            .read()
            .expect("FixupExpr lock should not be poisoned")
            .r#type
            .clone()
    }

    pub fn fixup(&self, expression: Expression) {
        let mut guard = self
            .0
            .write()
            .expect("FixupExpr lock should not be poisoned");
        guard.resolved = expression;
        guard.shared = true;
    }

    pub fn with_resolved<R>(&self, f: impl FnOnce(&Expression) -> R) -> R {
        let guard = self
            .0
            .read()
            .expect("FixupExpr lock should not be poisoned");
        f(&guard.resolved)
    }
}

impl PartialEq for FixupExpr {
    fn eq(&self, other: &Self) -> bool {
        if Arc::ptr_eq(&self.0, &other.0) {
            return true;
        }
        let a = self
            .0
            .read()
            .expect("FixupExpr lock should not be poisoned");
        let b = other
            .0
            .read()
            .expect("FixupExpr lock should not be poisoned");
        a.resolved == b.resolved && a.shared == b.shared
    }
}

/// Output AST expression enum.
#[derive(Debug, Clone, PartialEq)]
pub enum Expression {
    ReadVar(ReadVarExpr),
    WriteVar(WriteVarExpr),
    WriteKey(WriteKeyExpr),
    WriteProp(WritePropExpr),
    InvokeFunction(InvokeFunctionExpr),
    TaggedTemplateLiteral(TaggedTemplateLiteralExpr),
    TemplateLiteral(TemplateLiteralExpr),
    TemplateLiteralElement(TemplateLiteralElementExpr),
    Instantiate(InstantiateExpr),
    Literal(LiteralExpr),
    Localized(LocalizedString),
    External(ExternalExpr),
    Conditional(ConditionalExpr),
    DynamicImport(DynamicImportExpr),
    Not(NotExpr),
    Function(FunctionExpr),
    ArrowFunction(ArrowFunctionExpr),
    UnaryOperator(UnaryOperatorExpr),
    Parenthesized(ParenthesizedExpr),
    BinaryOperator(BinaryOperatorExpr),
    ReadProp(ReadPropExpr),
    ReadKey(ReadKeyExpr),
    LiteralArray(LiteralArrayExpr),
    LiteralMap(LiteralMapExpr),
    Comma(CommaExpr),
    Typeof(TypeofExpr),
    Void(VoidExpr),
    WrappedNode(WrappedNodeExpr),
    RegularExpressionLiteral(RegularExpressionLiteralExpr),
    SpreadElement(SpreadElementExpr),
    Fixup(FixupExpr),
}

impl Expression {
    /// Pointer identity helper used by emitters to elide outer parens on `if` conditions.
    pub(crate) fn inner_ptr(&self) -> usize {
        match self {
            Self::UnaryOperator(e) => std::ptr::from_ref(e) as usize,
            Self::BinaryOperator(e) => std::ptr::from_ref(e) as usize,
            Self::Parenthesized(e) => std::ptr::from_ref(e) as usize,
            _ => std::ptr::from_ref(self) as usize,
        }
    }

    pub fn get_type(&self) -> Option<&Type> {
        match self {
            Self::ReadVar(e) => e.r#type.as_ref(),
            Self::WriteVar(e) => e.r#type.as_ref(),
            Self::WriteKey(e) => e.r#type.as_ref(),
            Self::WriteProp(e) => e.r#type.as_ref(),
            Self::InvokeFunction(e) => e.r#type.as_ref(),
            Self::TaggedTemplateLiteral(e) => e.r#type.as_ref(),
            Self::TemplateLiteral(e) => e.r#type.as_ref(),
            Self::TemplateLiteralElement(e) => e.r#type.as_ref(),
            Self::Instantiate(e) => e.r#type.as_ref(),
            Self::Literal(e) => e.r#type.as_ref(),
            Self::Localized(e) => e.r#type.as_ref(),
            Self::External(e) => e.r#type.as_ref(),
            Self::Conditional(e) => e.r#type.as_ref(),
            Self::DynamicImport(e) => e.r#type.as_ref(),
            Self::Not(e) => e.r#type.as_ref(),
            Self::Function(e) => e.r#type.as_ref(),
            Self::ArrowFunction(e) => e.r#type.as_ref(),
            Self::UnaryOperator(e) => e.r#type.as_ref(),
            Self::Parenthesized(e) => e.r#type.as_ref(),
            Self::BinaryOperator(e) => e.r#type.as_ref(),
            Self::ReadProp(e) => e.r#type.as_ref(),
            Self::ReadKey(e) => e.r#type.as_ref(),
            Self::LiteralArray(e) => e.r#type.as_ref(),
            Self::LiteralMap(e) => e.r#type.as_ref(),
            Self::Comma(e) => e.r#type.as_ref(),
            Self::Typeof(e) => e.r#type.as_ref(),
            Self::Void(e) => e.r#type.as_ref(),
            Self::WrappedNode(e) => e.r#type.as_ref(),
            Self::RegularExpressionLiteral(e) => e.r#type.as_ref(),
            Self::SpreadElement(e) => e.r#type.as_ref(),
            Self::Fixup(_) => None,
        }
    }

    pub fn source_span(&self) -> Option<&ParseSourceSpan> {
        match self {
            Self::ReadVar(e) => e.source_span.as_ref(),
            Self::WriteVar(e) => e.source_span.as_ref(),
            Self::WriteKey(e) => e.source_span.as_ref(),
            Self::WriteProp(e) => e.source_span.as_ref(),
            Self::InvokeFunction(e) => e.source_span.as_ref(),
            Self::TaggedTemplateLiteral(e) => e.source_span.as_ref(),
            Self::TemplateLiteral(e) => e.source_span.as_ref(),
            Self::TemplateLiteralElement(e) => e.source_span.as_ref(),
            Self::Instantiate(e) => e.source_span.as_ref(),
            Self::Literal(e) => e.source_span.as_ref(),
            Self::Localized(e) => e.source_span.as_ref(),
            Self::External(e) => e.source_span.as_ref(),
            Self::Conditional(e) => e.source_span.as_ref(),
            Self::DynamicImport(e) => e.source_span.as_ref(),
            Self::Not(e) => e.source_span.as_ref(),
            Self::Function(e) => e.source_span.as_ref(),
            Self::ArrowFunction(e) => e.source_span.as_ref(),
            Self::UnaryOperator(e) => e.source_span.as_ref(),
            Self::Parenthesized(e) => e.source_span.as_ref(),
            Self::BinaryOperator(e) => e.source_span.as_ref(),
            Self::ReadProp(e) => e.source_span.as_ref(),
            Self::ReadKey(e) => e.source_span.as_ref(),
            Self::LiteralArray(e) => e.source_span.as_ref(),
            Self::LiteralMap(e) => e.source_span.as_ref(),
            Self::Comma(e) => e.source_span.as_ref(),
            Self::Typeof(e) => e.source_span.as_ref(),
            Self::Void(e) => e.source_span.as_ref(),
            Self::WrappedNode(e) => e.source_span.as_ref(),
            Self::RegularExpressionLiteral(e) => e.source_span.as_ref(),
            Self::SpreadElement(e) => e.source_span.as_ref(),
            Self::Fixup(_) => None,
        }
    }

    pub fn leading_comments(&self) -> &[LeadingComment] {
        match self {
            Self::ReadVar(e) => &e.leading_comments,
            Self::WriteVar(e) => &e.leading_comments,
            Self::WriteKey(e) => &e.leading_comments,
            Self::WriteProp(e) => &e.leading_comments,
            Self::InvokeFunction(e) => &e.leading_comments,
            Self::TaggedTemplateLiteral(e) => &e.leading_comments,
            Self::TemplateLiteral(e) => &e.leading_comments,
            Self::TemplateLiteralElement(e) => &e.leading_comments,
            Self::Instantiate(e) => &e.leading_comments,
            Self::Literal(e) => &e.leading_comments,
            Self::Localized(e) => &e.leading_comments,
            Self::External(e) => &e.leading_comments,
            Self::Conditional(e) => &e.leading_comments,
            Self::DynamicImport(e) => &e.leading_comments,
            Self::Not(e) => &e.leading_comments,
            Self::Function(e) => &e.leading_comments,
            Self::ArrowFunction(e) => &e.leading_comments,
            Self::UnaryOperator(e) => &e.leading_comments,
            Self::Parenthesized(e) => &e.leading_comments,
            Self::BinaryOperator(e) => &e.leading_comments,
            Self::ReadProp(e) => &e.leading_comments,
            Self::ReadKey(e) => &e.leading_comments,
            Self::LiteralArray(e) => &e.leading_comments,
            Self::LiteralMap(e) => &e.leading_comments,
            Self::Comma(e) => &e.leading_comments,
            Self::Typeof(e) => &e.leading_comments,
            Self::Void(e) => &e.leading_comments,
            Self::WrappedNode(e) => &e.leading_comments,
            Self::RegularExpressionLiteral(e) => &e.leading_comments,
            Self::SpreadElement(e) => &e.leading_comments,
            Self::Fixup(_) => &[],
        }
    }

    #[must_use]
    pub fn with_leading_comments(mut self, comments: Vec<LeadingComment>) -> Self {
        match &mut self {
            Self::ReadVar(e) => e.leading_comments = comments,
            Self::WriteVar(e) => e.leading_comments = comments,
            Self::WriteKey(e) => e.leading_comments = comments,
            Self::WriteProp(e) => e.leading_comments = comments,
            Self::InvokeFunction(e) => e.leading_comments = comments,
            Self::TaggedTemplateLiteral(e) => e.leading_comments = comments,
            Self::TemplateLiteral(e) => e.leading_comments = comments,
            Self::TemplateLiteralElement(e) => e.leading_comments = comments,
            Self::Instantiate(e) => e.leading_comments = comments,
            Self::Literal(e) => e.leading_comments = comments,
            Self::Localized(e) => e.leading_comments = comments,
            Self::External(e) => e.leading_comments = comments,
            Self::Conditional(e) => e.leading_comments = comments,
            Self::DynamicImport(e) => e.leading_comments = comments,
            Self::Not(e) => e.leading_comments = comments,
            Self::Function(e) => e.leading_comments = comments,
            Self::ArrowFunction(e) => e.leading_comments = comments,
            Self::UnaryOperator(e) => e.leading_comments = comments,
            Self::Parenthesized(e) => e.leading_comments = comments,
            Self::BinaryOperator(e) => e.leading_comments = comments,
            Self::ReadProp(e) => e.leading_comments = comments,
            Self::ReadKey(e) => e.leading_comments = comments,
            Self::LiteralArray(e) => e.leading_comments = comments,
            Self::LiteralMap(e) => e.leading_comments = comments,
            Self::Comma(e) => e.leading_comments = comments,
            Self::Typeof(e) => e.leading_comments = comments,
            Self::Void(e) => e.leading_comments = comments,
            Self::WrappedNode(e) => e.leading_comments = comments,
            Self::RegularExpressionLiteral(e) => e.leading_comments = comments,
            Self::SpreadElement(e) => e.leading_comments = comments,
            Self::Fixup(_) => {}
        }
        self
    }

    #[must_use]
    pub fn with_source_span(mut self, span: Option<ParseSourceSpan>) -> Self {
        match &mut self {
            Self::ReadVar(e) => e.source_span = span,
            Self::WriteVar(e) => e.source_span = span,
            Self::WriteKey(e) => e.source_span = span,
            Self::WriteProp(e) => e.source_span = span,
            Self::InvokeFunction(e) => e.source_span = span,
            Self::TaggedTemplateLiteral(e) => e.source_span = span,
            Self::TemplateLiteral(e) => e.source_span = span,
            Self::TemplateLiteralElement(e) => e.source_span = span,
            Self::Instantiate(e) => e.source_span = span,
            Self::Literal(e) => e.source_span = span,
            Self::Localized(e) => e.source_span = span,
            Self::External(e) => e.source_span = span,
            Self::Conditional(e) => e.source_span = span,
            Self::DynamicImport(e) => e.source_span = span,
            Self::Not(e) => e.source_span = span,
            Self::Function(e) => e.source_span = span,
            Self::ArrowFunction(e) => e.source_span = span,
            Self::UnaryOperator(e) => e.source_span = span,
            Self::Parenthesized(e) => e.source_span = span,
            Self::BinaryOperator(e) => e.source_span = span,
            Self::ReadProp(e) => e.source_span = span,
            Self::ReadKey(e) => e.source_span = span,
            Self::LiteralArray(e) => e.source_span = span,
            Self::LiteralMap(e) => e.source_span = span,
            Self::Comma(e) => e.source_span = span,
            Self::Typeof(e) => e.source_span = span,
            Self::Void(e) => e.source_span = span,
            Self::WrappedNode(e) => e.source_span = span,
            Self::RegularExpressionLiteral(e) => e.source_span = span,
            Self::SpreadElement(e) => e.source_span = span,
            Self::Fixup(_) => {}
        }
        self
    }

    pub fn visit_expression<V: ExpressionVisitor + ?Sized>(
        &self,
        visitor: &mut V,
        context: &mut V::Context,
    ) -> V::Result {
        match self {
            Self::ReadVar(e) => visitor.visit_read_var_expr(e, context),
            Self::WriteVar(e) => visitor.visit_write_var_expr(e, context),
            Self::WriteKey(e) => visitor.visit_write_key_expr(e, context),
            Self::WriteProp(e) => visitor.visit_write_prop_expr(e, context),
            Self::InvokeFunction(e) => visitor.visit_invoke_function_expr(e, context),
            Self::TaggedTemplateLiteral(e) => visitor.visit_tagged_template_literal_expr(e, context),
            Self::TemplateLiteral(e) => visitor.visit_template_literal_expr(e, context),
            Self::TemplateLiteralElement(e) => {
                visitor.visit_template_literal_element_expr(e, context)
            }
            Self::Instantiate(e) => visitor.visit_instantiate_expr(e, context),
            Self::Literal(e) => visitor.visit_literal_expr(e, context),
            Self::Localized(e) => visitor.visit_localized_string(e, context),
            Self::External(e) => visitor.visit_external_expr(e, context),
            Self::Conditional(e) => visitor.visit_conditional_expr(e, context),
            Self::DynamicImport(e) => visitor.visit_dynamic_import_expr(e, context),
            Self::Not(e) => visitor.visit_not_expr(e, context),
            Self::Function(e) => visitor.visit_function_expr(e, context),
            Self::ArrowFunction(e) => visitor.visit_arrow_function_expr(e, context),
            Self::UnaryOperator(e) => visitor.visit_unary_operator_expr(e, context),
            Self::Parenthesized(e) => visitor.visit_parenthesized_expr(e, context),
            Self::BinaryOperator(e) => visitor.visit_binary_operator_expr(e, context),
            Self::ReadProp(e) => visitor.visit_read_prop_expr(e, context),
            Self::ReadKey(e) => visitor.visit_read_key_expr(e, context),
            Self::LiteralArray(e) => visitor.visit_literal_array_expr(e, context),
            Self::LiteralMap(e) => visitor.visit_literal_map_expr(e, context),
            Self::Comma(e) => visitor.visit_comma_expr(e, context),
            Self::Typeof(e) => visitor.visit_typeof_expr(e, context),
            Self::Void(e) => visitor.visit_void_expr(e, context),
            Self::WrappedNode(e) => visitor.visit_wrapped_node_expr(e, context),
            Self::RegularExpressionLiteral(e) => {
                visitor.visit_regular_expression_literal(e, context)
            }
            Self::SpreadElement(e) => visitor.visit_spread_element_expr(e, context),
            Self::Fixup(e) => visitor.visit_fixup_expr(e, context),
        }
    }

    /// Calculates whether this expression produces the same value as `other`.
    /// Note: Types, `ParseSourceSpan`s, and leading comments are ignored.
    pub fn is_equivalent(&self, other: &Self) -> bool {
        if let Self::Fixup(f) = self {
            return f.with_resolved(|res| res.is_equivalent(other));
        }
        if let Self::Fixup(f) = other {
            return f.with_resolved(|res| self.is_equivalent(res));
        }
        match (self, other) {
            (Self::ReadVar(a), Self::ReadVar(b)) => a.name == b.name,
            (Self::WriteVar(a), Self::WriteVar(b)) => {
                a.name == b.name && a.value.is_equivalent(&b.value)
            }
            (Self::WriteKey(a), Self::WriteKey(b)) => {
                a.receiver.is_equivalent(&b.receiver)
                    && a.index.is_equivalent(&b.index)
                    && a.value.is_equivalent(&b.value)
            }
            (Self::WriteProp(a), Self::WriteProp(b)) => {
                a.receiver.is_equivalent(&b.receiver)
                    && a.name == b.name
                    && a.value.is_equivalent(&b.value)
            }
            (Self::Typeof(a), Self::Typeof(b)) => a.expr.is_equivalent(&b.expr),
            (Self::Void(a), Self::Void(b)) => a.expr.is_equivalent(&b.expr),
            (Self::WrappedNode(a), Self::WrappedNode(b)) => a.node == b.node,
            (Self::InvokeFunction(a), Self::InvokeFunction(b)) => {
                a.fn_expr.is_equivalent(&b.fn_expr)
                    && are_all_equivalent(&a.args, &b.args)
                    && a.pure == b.pure
            }
            (Self::TaggedTemplateLiteral(a), Self::TaggedTemplateLiteral(b)) => {
                a.tag.is_equivalent(&b.tag)
                    && are_all_equivalent_predicate(
                        &a.template.elements,
                        &b.template.elements,
                        |x, y| x.text == y.text,
                    )
                    && are_all_equivalent(&a.template.expressions, &b.template.expressions)
            }
            (Self::TemplateLiteral(a), Self::TemplateLiteral(b)) => {
                are_all_equivalent_predicate(&a.elements, &b.elements, |x, y| x.text == y.text)
                    && are_all_equivalent(&a.expressions, &b.expressions)
            }
            (Self::TemplateLiteralElement(a), Self::TemplateLiteralElement(b)) => {
                a.text == b.text && a.raw_text == b.raw_text
            }
            (Self::Instantiate(a), Self::Instantiate(b)) => {
                a.class_expr.is_equivalent(&b.class_expr) && are_all_equivalent(&a.args, &b.args)
            }
            (Self::RegularExpressionLiteral(a), Self::RegularExpressionLiteral(b)) => {
                a.body == b.body && a.flags == b.flags
            }
            (Self::Literal(a), Self::Literal(b)) => a.value == b.value,
            (Self::External(a), Self::External(b)) => {
                a.value.name == b.value.name && a.value.module_name == b.value.module_name
            }
            (Self::Conditional(a), Self::Conditional(b)) => {
                a.condition.is_equivalent(&b.condition)
                    && a.true_case.is_equivalent(&b.true_case)
                    && null_safe_is_equivalent(a.false_case.as_deref(), b.false_case.as_deref())
            }
            (Self::DynamicImport(a), Self::DynamicImport(b)) => {
                let urls_eq = match (&a.url, &b.url) {
                    (DynamicImportUrl::String(x), DynamicImportUrl::String(y)) => x == y,
                    (DynamicImportUrl::Expr(x), DynamicImportUrl::Expr(y)) => x.is_equivalent(y),
                    _ => false,
                };
                urls_eq && a.url_comment == b.url_comment
            }
            (Self::Not(a), Self::Not(b)) => a.condition.is_equivalent(&b.condition),
            (Self::Function(a), Self::Function(b)) => {
                are_all_equivalent(&a.params, &b.params)
                    && are_all_equivalent(&a.statements, &b.statements)
            }
            (Self::ArrowFunction(a), Self::ArrowFunction(b)) => {
                if !are_all_equivalent(&a.params, &b.params) {
                    return false;
                }
                match (&a.body, &b.body) {
                    (ArrowFunctionBody::Expr(x), ArrowFunctionBody::Expr(y)) => x.is_equivalent(y),
                    (ArrowFunctionBody::Statements(x), ArrowFunctionBody::Statements(y)) => {
                        are_all_equivalent(x, y)
                    }
                    _ => false,
                }
            }
            (Self::UnaryOperator(a), Self::UnaryOperator(b)) => {
                a.operator == b.operator
                    && a.expr.is_equivalent(&b.expr)
                    && a.is_prefix == b.is_prefix
            }
            (Self::Parenthesized(a), Self::Parenthesized(b)) => a.expr.is_equivalent(&b.expr),
            (Self::BinaryOperator(a), Self::BinaryOperator(b)) => {
                a.operator == b.operator && a.lhs.is_equivalent(&b.lhs) && a.rhs.is_equivalent(&b.rhs)
            }
            (Self::ReadProp(a), Self::ReadProp(b)) => {
                a.receiver.is_equivalent(&b.receiver)
                    && a.name == b.name
                    && a.is_optional == b.is_optional
            }
            (Self::ReadKey(a), Self::ReadKey(b)) => {
                a.receiver.is_equivalent(&b.receiver)
                    && a.index.is_equivalent(&b.index)
                    && a.is_optional == b.is_optional
            }
            (Self::LiteralArray(a), Self::LiteralArray(b)) => {
                are_all_equivalent(&a.entries, &b.entries)
            }
            (Self::LiteralMap(a), Self::LiteralMap(b)) => {
                are_all_equivalent(&a.entries, &b.entries)
            }
            (Self::Comma(a), Self::Comma(b)) => are_all_equivalent(&a.parts, &b.parts),
            (Self::SpreadElement(a), Self::SpreadElement(b)) => {
                a.expression.is_equivalent(&b.expression)
            }
            _ => false,
        }
    }

    /// Returns `true` if the expression is constant.
    pub fn is_constant(&self) -> bool {
        match self {
            Self::Literal(_)
            | Self::RegularExpressionLiteral(_)
            | Self::TemplateLiteralElement(_)
            | Self::Fixup(_) => true,
            Self::Typeof(e) => e.expr.is_constant(),
            Self::Void(e) => e.expr.is_constant(),
            Self::Parenthesized(e) => e.expr.is_constant(),
            Self::SpreadElement(e) => e.expression.is_constant(),
            Self::LiteralArray(e) => e.entries.iter().all(Self::is_constant),
            Self::LiteralMap(e) => e.entries.iter().all(LiteralMapEntry::is_constant),
            Self::ReadVar(_)
            | Self::WriteVar(_)
            | Self::WriteKey(_)
            | Self::WriteProp(_)
            | Self::WrappedNode(_)
            | Self::InvokeFunction(_)
            | Self::TaggedTemplateLiteral(_)
            | Self::TemplateLiteral(_)
            | Self::Instantiate(_)
            | Self::Localized(_)
            | Self::External(_)
            | Self::Conditional(_)
            | Self::DynamicImport(_)
            | Self::Not(_)
            | Self::Function(_)
            | Self::ArrowFunction(_)
            | Self::UnaryOperator(_)
            | Self::BinaryOperator(_)
            | Self::ReadProp(_)
            | Self::ReadKey(_)
            | Self::Comma(_) => false,
        }
    }

    // ========================================================================
    // Chaining Helpers
    // ========================================================================

    #[must_use]
    pub fn prop(self, name: impl Into<String>) -> Self {
        Self::ReadProp(ReadPropExpr::new(self, name, None, None))
    }

    #[must_use]
    pub fn prop_with_span(
        self,
        name: impl Into<String>,
        source_span: Option<ParseSourceSpan>,
    ) -> Self {
        Self::ReadProp(ReadPropExpr::new(self, name, None, source_span))
    }

    #[must_use]
    pub fn key(self, index: Self) -> Self {
        Self::ReadKey(ReadKeyExpr::new(self, index, None, None))
    }

    #[must_use]
    pub fn key_with_type(
        self,
        index: Self,
        r#type: Option<Type>,
        source_span: Option<ParseSourceSpan>,
    ) -> Self {
        Self::ReadKey(ReadKeyExpr::new(self, index, r#type, source_span))
    }

    #[must_use]
    pub fn call_fn(self, params: Vec<Self>) -> Self {
        Self::InvokeFunction(InvokeFunctionExpr::new(self, params, None, None, false))
    }

    #[must_use]
    pub fn call_fn_with_options(
        self,
        params: Vec<Self>,
        source_span: Option<ParseSourceSpan>,
        pure: bool,
        leading_comments: Vec<LeadingComment>,
    ) -> Self {
        Self::InvokeFunction(InvokeFunctionExpr {
            fn_expr: Box::new(self),
            args: params,
            r#type: None,
            source_span,
            pure,
            leading_comments,
            is_optional: false,
        })
    }

    #[must_use]
    pub fn instantiate(self, params: Vec<Self>) -> Self {
        Self::Instantiate(InstantiateExpr::new(self, params, None, None))
    }

    #[must_use]
    pub fn instantiate_with_type(
        self,
        params: Vec<Self>,
        r#type: Option<Type>,
        source_span: Option<ParseSourceSpan>,
    ) -> Self {
        Self::Instantiate(InstantiateExpr::new(self, params, r#type, source_span))
    }

    #[must_use]
    pub fn conditional(self, true_case: Self, false_case: Option<Self>) -> Self {
        Self::Conditional(ConditionalExpr::new(self, true_case, false_case, None, None))
    }

    fn bin_op(self, op: BinaryOperator, rhs: Self) -> Self {
        Self::BinaryOperator(BinaryOperatorExpr::new(op, self, rhs, None, None, Vec::new()))
    }

    #[must_use]
    pub fn set(self, rhs: Self) -> Self {
        let span = self.source_span().cloned();
        Self::BinaryOperator(BinaryOperatorExpr::new(
            BinaryOperator::Assign,
            self,
            rhs,
            None,
            span,
            Vec::new(),
        ))
    }

    #[must_use]
    pub fn equals(self, rhs: Self) -> Self {
        self.bin_op(BinaryOperator::Equals, rhs)
    }

    #[must_use]
    pub fn not_equals(self, rhs: Self) -> Self {
        self.bin_op(BinaryOperator::NotEquals, rhs)
    }

    #[must_use]
    pub fn identical(self, rhs: Self) -> Self {
        self.bin_op(BinaryOperator::Identical, rhs)
    }

    #[must_use]
    pub fn not_identical(self, rhs: Self) -> Self {
        self.bin_op(BinaryOperator::NotIdentical, rhs)
    }

    #[must_use]
    pub fn minus(self, rhs: Self) -> Self {
        self.bin_op(BinaryOperator::Minus, rhs)
    }

    #[must_use]
    pub fn plus(self, rhs: Self) -> Self {
        self.bin_op(BinaryOperator::Plus, rhs)
    }

    #[must_use]
    pub fn divide(self, rhs: Self) -> Self {
        self.bin_op(BinaryOperator::Divide, rhs)
    }

    #[must_use]
    pub fn multiply(self, rhs: Self) -> Self {
        self.bin_op(BinaryOperator::Multiply, rhs)
    }

    #[must_use]
    pub fn modulo(self, rhs: Self) -> Self {
        self.bin_op(BinaryOperator::Modulo, rhs)
    }

    #[must_use]
    pub fn power(self, rhs: Self) -> Self {
        self.bin_op(BinaryOperator::Exponentiation, rhs)
    }

    #[must_use]
    pub fn and(self, rhs: Self) -> Self {
        self.bin_op(BinaryOperator::And, rhs)
    }

    #[must_use]
    pub fn bitwise_or(self, rhs: Self) -> Self {
        self.bin_op(BinaryOperator::BitwiseOr, rhs)
    }

    #[must_use]
    pub fn bitwise_and(self, rhs: Self) -> Self {
        self.bin_op(BinaryOperator::BitwiseAnd, rhs)
    }

    #[must_use]
    pub fn or(self, rhs: Self) -> Self {
        self.bin_op(BinaryOperator::Or, rhs)
    }

    #[must_use]
    pub fn lower(self, rhs: Self) -> Self {
        self.bin_op(BinaryOperator::Lower, rhs)
    }

    #[must_use]
    pub fn lower_equals(self, rhs: Self) -> Self {
        self.bin_op(BinaryOperator::LowerEquals, rhs)
    }

    #[must_use]
    pub fn bigger(self, rhs: Self) -> Self {
        self.bin_op(BinaryOperator::Bigger, rhs)
    }

    #[must_use]
    pub fn bigger_equals(self, rhs: Self) -> Self {
        self.bin_op(BinaryOperator::BiggerEquals, rhs)
    }

    #[must_use]
    pub fn nullish_coalesce(self, rhs: Self) -> Self {
        self.bin_op(BinaryOperator::NullishCoalesce, rhs)
    }

    /// Compares this expression with `null` using loose equality (`== null`) to match both `null`
    /// and `undefined` in JavaScript.
    #[must_use]
    pub fn is_blank(self) -> Self {
        self.equals(TYPED_NULL_EXPR)
    }

    /// Attaches/casts this expression to `ty` (in JS codegen, type casts are erased at runtime).
    #[must_use]
    pub fn cast(mut self, ty: Type) -> Self {
        match &mut self {
            Self::ReadVar(e) => e.r#type = Some(ty),
            Self::WriteVar(e) => e.r#type = Some(ty),
            Self::WriteKey(e) => e.r#type = Some(ty),
            Self::WriteProp(e) => e.r#type = Some(ty),
            Self::InvokeFunction(e) => e.r#type = Some(ty),
            Self::TaggedTemplateLiteral(e) => e.r#type = Some(ty),
            Self::TemplateLiteral(e) => e.r#type = Some(ty),
            Self::TemplateLiteralElement(e) => e.r#type = Some(ty),
            Self::Instantiate(e) => e.r#type = Some(ty),
            Self::Literal(e) => e.r#type = Some(ty),
            Self::Localized(e) => e.r#type = Some(ty),
            Self::External(e) => e.r#type = Some(ty),
            Self::Conditional(e) => e.r#type = Some(ty),
            Self::DynamicImport(e) => e.r#type = Some(ty),
            Self::Not(e) => e.r#type = Some(ty),
            Self::Function(e) => e.r#type = Some(ty),
            Self::ArrowFunction(e) => e.r#type = Some(ty),
            Self::UnaryOperator(e) => e.r#type = Some(ty),
            Self::Parenthesized(e) => e.r#type = Some(ty),
            Self::BinaryOperator(e) => e.r#type = Some(ty),
            Self::ReadProp(e) => e.r#type = Some(ty),
            Self::ReadKey(e) => e.r#type = Some(ty),
            Self::LiteralArray(e) => e.r#type = Some(ty),
            Self::LiteralMap(e) => e.r#type = Some(ty),
            Self::Comma(e) => e.r#type = Some(ty),
            Self::Typeof(e) => e.r#type = Some(ty),
            Self::Void(e) => e.r#type = Some(ty),
            Self::WrappedNode(e) => e.r#type = Some(ty),
            Self::RegularExpressionLiteral(e) => e.r#type = Some(ty),
            Self::SpreadElement(e) => e.r#type = Some(ty),
            Self::Fixup(_) => {}
        }
        self
    }

    #[must_use]
    pub fn to_stmt(self) -> Statement {
        Statement::Expression(ExpressionStmt::new(self, None, Vec::new()))
    }

    #[must_use]
    pub fn to_stmt_with_comments(self, leading_comments: Vec<LeadingComment>) -> Statement {
        Statement::Expression(ExpressionStmt::new(self, None, leading_comments))
    }
}

impl Equivalent for Expression {
    fn is_equivalent(&self, other: &Self) -> bool {
        Self::is_equivalent(self, other)
    }
}

pub const NULL_EXPR: Expression = Expression::Literal(LiteralExpr {
    value: LiteralValue::Null,
    r#type: None,
    source_span: None,
    leading_comments: Vec::new(),
});

pub const TYPED_NULL_EXPR: Expression = Expression::Literal(LiteralExpr {
    value: LiteralValue::Null,
    r#type: Some(INFERRED_TYPE),
    source_span: None,
    leading_comments: Vec::new(),
});

/// Visitor over [`Expression`] nodes.
pub trait ExpressionVisitor {
    type Context;
    type Result;

    fn visit_read_var_expr(
        &mut self,
        ast: &ReadVarExpr,
        context: &mut Self::Context,
    ) -> Self::Result;
    fn visit_write_var_expr(
        &mut self,
        ast: &WriteVarExpr,
        context: &mut Self::Context,
    ) -> Self::Result;
    fn visit_write_key_expr(
        &mut self,
        ast: &WriteKeyExpr,
        context: &mut Self::Context,
    ) -> Self::Result;
    fn visit_write_prop_expr(
        &mut self,
        ast: &WritePropExpr,
        context: &mut Self::Context,
    ) -> Self::Result;
    fn visit_invoke_function_expr(
        &mut self,
        ast: &InvokeFunctionExpr,
        context: &mut Self::Context,
    ) -> Self::Result;
    fn visit_tagged_template_literal_expr(
        &mut self,
        ast: &TaggedTemplateLiteralExpr,
        context: &mut Self::Context,
    ) -> Self::Result;
    fn visit_template_literal_expr(
        &mut self,
        ast: &TemplateLiteralExpr,
        context: &mut Self::Context,
    ) -> Self::Result;
    fn visit_template_literal_element_expr(
        &mut self,
        ast: &TemplateLiteralElementExpr,
        context: &mut Self::Context,
    ) -> Self::Result;
    fn visit_instantiate_expr(
        &mut self,
        ast: &InstantiateExpr,
        context: &mut Self::Context,
    ) -> Self::Result;
    fn visit_literal_expr(
        &mut self,
        ast: &LiteralExpr,
        context: &mut Self::Context,
    ) -> Self::Result;
    fn visit_localized_string(
        &mut self,
        ast: &LocalizedString,
        context: &mut Self::Context,
    ) -> Self::Result;
    fn visit_external_expr(
        &mut self,
        ast: &ExternalExpr,
        context: &mut Self::Context,
    ) -> Self::Result;
    fn visit_conditional_expr(
        &mut self,
        ast: &ConditionalExpr,
        context: &mut Self::Context,
    ) -> Self::Result;
    fn visit_dynamic_import_expr(
        &mut self,
        ast: &DynamicImportExpr,
        context: &mut Self::Context,
    ) -> Self::Result;
    fn visit_not_expr(&mut self, ast: &NotExpr, context: &mut Self::Context) -> Self::Result;
    fn visit_function_expr(
        &mut self,
        ast: &FunctionExpr,
        context: &mut Self::Context,
    ) -> Self::Result;
    fn visit_unary_operator_expr(
        &mut self,
        ast: &UnaryOperatorExpr,
        context: &mut Self::Context,
    ) -> Self::Result;
    fn visit_binary_operator_expr(
        &mut self,
        ast: &BinaryOperatorExpr,
        context: &mut Self::Context,
    ) -> Self::Result;
    fn visit_read_prop_expr(
        &mut self,
        ast: &ReadPropExpr,
        context: &mut Self::Context,
    ) -> Self::Result;
    fn visit_read_key_expr(
        &mut self,
        ast: &ReadKeyExpr,
        context: &mut Self::Context,
    ) -> Self::Result;
    fn visit_literal_array_expr(
        &mut self,
        ast: &LiteralArrayExpr,
        context: &mut Self::Context,
    ) -> Self::Result;
    fn visit_literal_map_expr(
        &mut self,
        ast: &LiteralMapExpr,
        context: &mut Self::Context,
    ) -> Self::Result;
    fn visit_comma_expr(&mut self, ast: &CommaExpr, context: &mut Self::Context) -> Self::Result;
    fn visit_wrapped_node_expr(
        &mut self,
        ast: &WrappedNodeExpr,
        context: &mut Self::Context,
    ) -> Self::Result;
    fn visit_typeof_expr(&mut self, ast: &TypeofExpr, context: &mut Self::Context) -> Self::Result;
    fn visit_void_expr(&mut self, ast: &VoidExpr, context: &mut Self::Context) -> Self::Result;
    fn visit_arrow_function_expr(
        &mut self,
        ast: &ArrowFunctionExpr,
        context: &mut Self::Context,
    ) -> Self::Result;
    fn visit_parenthesized_expr(
        &mut self,
        ast: &ParenthesizedExpr,
        context: &mut Self::Context,
    ) -> Self::Result;
    fn visit_regular_expression_literal(
        &mut self,
        ast: &RegularExpressionLiteralExpr,
        context: &mut Self::Context,
    ) -> Self::Result;
    fn visit_spread_element_expr(
        &mut self,
        ast: &SpreadElementExpr,
        context: &mut Self::Context,
    ) -> Self::Result;
    fn visit_fixup_expr(&mut self, ast: &FixupExpr, context: &mut Self::Context) -> Self::Result {
        ast.with_resolved(|resolved| resolved.visit_expression(self, context))
    }
}

// ============================================================================
// Statements
// ============================================================================

/// Variable declaration statement (`let x = ...;` / `const x = ...;` / `var x = ...;`).
#[derive(Debug, Clone, PartialEq)]
pub struct DeclareVarStmt {
    pub name: String,
    pub value: Option<Expression>,
    pub r#type: Option<Type>,
    pub modifiers: StmtModifier,
    pub source_span: Option<ParseSourceSpan>,
    pub leading_comments: Vec<LeadingComment>,
}

impl DeclareVarStmt {
    pub fn new(
        name: impl Into<String>,
        value: Option<Expression>,
        r#type: Option<Type>,
        modifiers: StmtModifier,
        source_span: Option<ParseSourceSpan>,
        leading_comments: Vec<LeadingComment>,
    ) -> Self {
        Self {
            name: name.into(),
            value,
            r#type,
            modifiers,
            source_span,
            leading_comments,
        }
    }

    pub const fn has_modifier(&self, modifier: StmtModifier) -> bool {
        self.modifiers.has_modifier(modifier)
    }
}

/// Function declaration statement (`function name(params) { statements }`).
#[derive(Debug, Clone, PartialEq)]
pub struct DeclareFunctionStmt {
    pub name: String,
    pub params: Vec<FnParam>,
    pub statements: Vec<Statement>,
    pub r#type: Option<Type>,
    pub modifiers: StmtModifier,
    pub source_span: Option<ParseSourceSpan>,
    pub leading_comments: Vec<LeadingComment>,
}

impl DeclareFunctionStmt {
    pub fn new(
        name: impl Into<String>,
        params: Vec<FnParam>,
        statements: Vec<Statement>,
        r#type: Option<Type>,
        modifiers: StmtModifier,
        source_span: Option<ParseSourceSpan>,
        leading_comments: Vec<LeadingComment>,
    ) -> Self {
        Self {
            name: name.into(),
            params,
            statements,
            r#type,
            modifiers,
            source_span,
            leading_comments,
        }
    }

    pub const fn has_modifier(&self, modifier: StmtModifier) -> bool {
        self.modifiers.has_modifier(modifier)
    }
}

/// Expression statement (`expr;`).
#[derive(Debug, Clone, PartialEq)]
pub struct ExpressionStmt {
    pub expr: Expression,
    pub modifiers: StmtModifier,
    pub source_span: Option<ParseSourceSpan>,
    pub leading_comments: Vec<LeadingComment>,
}

/// Alias matching Angular TypeScript's `ExpressionStatement` class name.
pub type ExpressionStatement = ExpressionStmt;

impl ExpressionStmt {
    pub fn new(
        expr: Expression,
        source_span: Option<ParseSourceSpan>,
        leading_comments: Vec<LeadingComment>,
    ) -> Self {
        Self {
            expr,
            modifiers: StmtModifier::None,
            source_span,
            leading_comments,
        }
    }
}

/// `return value;` statement.
#[derive(Debug, Clone, PartialEq)]
pub struct ReturnStmt {
    pub value: Expression,
    pub modifiers: StmtModifier,
    pub source_span: Option<ParseSourceSpan>,
    pub leading_comments: Vec<LeadingComment>,
}

/// Alias matching Angular TypeScript's `ReturnStatement` class name.
pub type ReturnStatement = ReturnStmt;

impl ReturnStmt {
    pub fn new(
        value: Expression,
        source_span: Option<ParseSourceSpan>,
        leading_comments: Vec<LeadingComment>,
    ) -> Self {
        Self {
            value,
            modifiers: StmtModifier::None,
            source_span,
            leading_comments,
        }
    }
}

/// `if (condition) { true_case } else { false_case }` statement.
#[derive(Debug, Clone, PartialEq)]
pub struct IfStmt {
    pub condition: Expression,
    pub true_case: Vec<Statement>,
    pub false_case: Vec<Statement>,
    pub modifiers: StmtModifier,
    pub source_span: Option<ParseSourceSpan>,
    pub leading_comments: Vec<LeadingComment>,
}

impl IfStmt {
    pub fn new(
        condition: Expression,
        true_case: Vec<Statement>,
        false_case: Vec<Statement>,
        source_span: Option<ParseSourceSpan>,
        leading_comments: Vec<LeadingComment>,
    ) -> Self {
        Self {
            condition,
            true_case,
            false_case,
            modifiers: StmtModifier::None,
            source_span,
            leading_comments,
        }
    }
}

/// Output AST statement enum.
#[derive(Debug, Clone, PartialEq)]
pub enum Statement {
    DeclareVar(DeclareVarStmt),
    DeclareFunction(DeclareFunctionStmt),
    Expression(ExpressionStmt),
    Return(ReturnStmt),
    If(IfStmt),
}

impl Statement {
    pub const fn modifiers(&self) -> StmtModifier {
        match self {
            Self::DeclareVar(s) => s.modifiers,
            Self::DeclareFunction(s) => s.modifiers,
            Self::Expression(s) => s.modifiers,
            Self::Return(s) => s.modifiers,
            Self::If(s) => s.modifiers,
        }
    }

    pub const fn has_modifier(&self, modifier: StmtModifier) -> bool {
        self.modifiers().has_modifier(modifier)
    }

    pub fn source_span(&self) -> Option<&ParseSourceSpan> {
        match self {
            Self::DeclareVar(s) => s.source_span.as_ref(),
            Self::DeclareFunction(s) => s.source_span.as_ref(),
            Self::Expression(s) => s.source_span.as_ref(),
            Self::Return(s) => s.source_span.as_ref(),
            Self::If(s) => s.source_span.as_ref(),
        }
    }

    pub fn leading_comments(&self) -> &[LeadingComment] {
        match self {
            Self::DeclareVar(s) => &s.leading_comments,
            Self::DeclareFunction(s) => &s.leading_comments,
            Self::Expression(s) => &s.leading_comments,
            Self::Return(s) => &s.leading_comments,
            Self::If(s) => &s.leading_comments,
        }
    }

    pub fn add_leading_comment(&mut self, leading_comment: impl Into<LeadingComment>) {
        let comment = leading_comment.into();
        match self {
            Self::DeclareVar(s) => s.leading_comments.push(comment),
            Self::DeclareFunction(s) => s.leading_comments.push(comment),
            Self::Expression(s) => s.leading_comments.push(comment),
            Self::Return(s) => s.leading_comments.push(comment),
            Self::If(s) => s.leading_comments.push(comment),
        }
    }

    pub fn visit_statement<V: StatementVisitor + ?Sized>(
        &self,
        visitor: &mut V,
        context: &mut V::Context,
    ) -> V::Result {
        match self {
            Self::DeclareVar(s) => visitor.visit_declare_var_stmt(s, context),
            Self::DeclareFunction(s) => visitor.visit_declare_function_stmt(s, context),
            Self::Expression(s) => visitor.visit_expression_stmt(s, context),
            Self::Return(s) => visitor.visit_return_stmt(s, context),
            Self::If(s) => visitor.visit_if_stmt(s, context),
        }
    }

    pub fn is_equivalent(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::DeclareVar(a), Self::DeclareVar(b)) => {
                a.name == b.name && null_safe_is_equivalent(a.value.as_ref(), b.value.as_ref())
            }
            (Self::DeclareFunction(a), Self::DeclareFunction(b)) => {
                are_all_equivalent(&a.params, &b.params)
                    && are_all_equivalent(&a.statements, &b.statements)
            }
            (Self::Expression(a), Self::Expression(b)) => a.expr.is_equivalent(&b.expr),
            (Self::Return(a), Self::Return(b)) => a.value.is_equivalent(&b.value),
            (Self::If(a), Self::If(b)) => {
                a.condition.is_equivalent(&b.condition)
                    && are_all_equivalent(&a.true_case, &b.true_case)
                    && are_all_equivalent(&a.false_case, &b.false_case)
            }
            _ => false,
        }
    }
}

impl Equivalent for Statement {
    fn is_equivalent(&self, other: &Self) -> bool {
        Self::is_equivalent(self, other)
    }
}

/// Visitor over [`Statement`] nodes.
pub trait StatementVisitor {
    type Context;
    type Result;

    fn visit_declare_var_stmt(
        &mut self,
        stmt: &DeclareVarStmt,
        context: &mut Self::Context,
    ) -> Self::Result;
    fn visit_declare_function_stmt(
        &mut self,
        stmt: &DeclareFunctionStmt,
        context: &mut Self::Context,
    ) -> Self::Result;
    fn visit_expression_stmt(
        &mut self,
        stmt: &ExpressionStmt,
        context: &mut Self::Context,
    ) -> Self::Result;
    fn visit_return_stmt(&mut self, stmt: &ReturnStmt, context: &mut Self::Context)
        -> Self::Result;
    fn visit_if_stmt(&mut self, stmt: &IfStmt, context: &mut Self::Context) -> Self::Result;
}

// ============================================================================
// RecursiveAstVisitor & AstTransformer
// ============================================================================

/// Read-only recursive traversal visitor over [`Statement`], [`Expression`], and [`Type`] nodes.
pub trait RecursiveAstVisitor {
    type Context;

    fn visit_type(&mut self, ast: &Type, context: &mut Self::Context) {
        match ast {
            Type::Builtin(t) => self.visit_builtin_type(t, context),
            Type::Expression(t) => self.visit_expression_type(t, context),
            Type::Array(t) => self.visit_array_type(t, context),
            Type::Map(t) => self.visit_map_type(t, context),
            Type::Transplanted(t) => self.visit_transplanted_type(t, context),
        }
    }

    fn visit_expression(&mut self, ast: &Expression, context: &mut Self::Context) {
        if let Some(ty) = ast.get_type() {
            self.visit_type(ty, context);
        }
    }

    fn visit_builtin_type(&mut self, _type: &BuiltinType, _context: &mut Self::Context) {}

    fn visit_expression_type(&mut self, r#type: &ExpressionType, context: &mut Self::Context) {
        self.visit_expr(&r#type.value, context);
        if let Some(params) = &r#type.type_params {
            for param in params {
                self.visit_type(param, context);
            }
        }
    }

    fn visit_array_type(&mut self, r#type: &ArrayType, context: &mut Self::Context) {
        self.visit_type(&r#type.of, context);
    }

    fn visit_map_type(&mut self, r#type: &MapType, context: &mut Self::Context) {
        if let Some(vt) = &r#type.value_type {
            self.visit_type(vt, context);
        }
    }

    fn visit_transplanted_type(&mut self, _type: &TransplantedType, _context: &mut Self::Context) {}

    fn visit_expr(&mut self, ast: &Expression, context: &mut Self::Context) {
        match ast {
            Expression::ReadVar(e) => self.visit_read_var_expr(e, context),
            Expression::WriteVar(e) => self.visit_write_var_expr(e, context),
            Expression::WriteKey(e) => self.visit_write_key_expr(e, context),
            Expression::WriteProp(e) => self.visit_write_prop_expr(e, context),
            Expression::InvokeFunction(e) => self.visit_invoke_function_expr(e, context),
            Expression::TaggedTemplateLiteral(e) => {
                self.visit_tagged_template_literal_expr(e, context);
            }
            Expression::TemplateLiteral(e) => self.visit_template_literal_expr(e, context),
            Expression::TemplateLiteralElement(e) => {
                self.visit_template_literal_element_expr(e, context);
            }
            Expression::Instantiate(e) => self.visit_instantiate_expr(e, context),
            Expression::Literal(e) => self.visit_literal_expr(e, context),
            Expression::Localized(e) => self.visit_localized_string(e, context),
            Expression::External(e) => self.visit_external_expr(e, context),
            Expression::Conditional(e) => self.visit_conditional_expr(e, context),
            Expression::DynamicImport(e) => self.visit_dynamic_import_expr(e, context),
            Expression::Not(e) => self.visit_not_expr(e, context),
            Expression::Function(e) => self.visit_function_expr(e, context),
            Expression::ArrowFunction(e) => self.visit_arrow_function_expr(e, context),
            Expression::UnaryOperator(e) => self.visit_unary_operator_expr(e, context),
            Expression::Parenthesized(e) => self.visit_parenthesized_expr(e, context),
            Expression::BinaryOperator(e) => self.visit_binary_operator_expr(e, context),
            Expression::ReadProp(e) => self.visit_read_prop_expr(e, context),
            Expression::ReadKey(e) => self.visit_read_key_expr(e, context),
            Expression::LiteralArray(e) => self.visit_literal_array_expr(e, context),
            Expression::LiteralMap(e) => self.visit_literal_map_expr(e, context),
            Expression::Comma(e) => self.visit_comma_expr(e, context),
            Expression::Typeof(e) => self.visit_typeof_expr(e, context),
            Expression::Void(e) => self.visit_void_expr(e, context),
            Expression::WrappedNode(e) => self.visit_wrapped_node_expr(e, context),
            Expression::RegularExpressionLiteral(e) => {
                self.visit_regular_expression_literal(e, context);
            }
            Expression::SpreadElement(e) => self.visit_spread_element_expr(e, context),
            Expression::Fixup(e) => self.visit_fixup_expr(e, context),
        }
    }

    fn visit_wrapped_node_expr(&mut self, _ast: &WrappedNodeExpr, _context: &mut Self::Context) {}

    fn visit_read_var_expr(&mut self, ast: &ReadVarExpr, context: &mut Self::Context) {
        if let Some(ty) = &ast.r#type {
            self.visit_type(ty, context);
        }
    }

    fn visit_write_var_expr(&mut self, ast: &WriteVarExpr, context: &mut Self::Context) {
        self.visit_expr(&ast.value, context);
        if let Some(ty) = &ast.r#type {
            self.visit_type(ty, context);
        }
    }

    fn visit_write_key_expr(&mut self, ast: &WriteKeyExpr, context: &mut Self::Context) {
        self.visit_expr(&ast.receiver, context);
        self.visit_expr(&ast.index, context);
        self.visit_expr(&ast.value, context);
        if let Some(ty) = &ast.r#type {
            self.visit_type(ty, context);
        }
    }

    fn visit_write_prop_expr(&mut self, ast: &WritePropExpr, context: &mut Self::Context) {
        self.visit_expr(&ast.receiver, context);
        self.visit_expr(&ast.value, context);
        if let Some(ty) = &ast.r#type {
            self.visit_type(ty, context);
        }
    }

    fn visit_dynamic_import_expr(&mut self, ast: &DynamicImportExpr, context: &mut Self::Context) {
        if let DynamicImportUrl::Expr(url_expr) = &ast.url {
            self.visit_expr(url_expr, context);
        }
        if let Some(ty) = &ast.r#type {
            self.visit_type(ty, context);
        }
    }

    fn visit_invoke_function_expr(
        &mut self,
        ast: &InvokeFunctionExpr,
        context: &mut Self::Context,
    ) {
        self.visit_expr(&ast.fn_expr, context);
        self.visit_all_expressions(&ast.args, context);
        if let Some(ty) = &ast.r#type {
            self.visit_type(ty, context);
        }
    }

    fn visit_tagged_template_literal_expr(
        &mut self,
        ast: &TaggedTemplateLiteralExpr,
        context: &mut Self::Context,
    ) {
        self.visit_expr(&ast.tag, context);
        self.visit_template_literal_expr(&ast.template, context);
        if let Some(ty) = &ast.r#type {
            self.visit_type(ty, context);
        }
    }

    fn visit_instantiate_expr(&mut self, ast: &InstantiateExpr, context: &mut Self::Context) {
        self.visit_expr(&ast.class_expr, context);
        self.visit_all_expressions(&ast.args, context);
        if let Some(ty) = &ast.r#type {
            self.visit_type(ty, context);
        }
    }

    fn visit_literal_expr(&mut self, ast: &LiteralExpr, context: &mut Self::Context) {
        if let Some(ty) = &ast.r#type {
            self.visit_type(ty, context);
        }
    }

    fn visit_regular_expression_literal(
        &mut self,
        ast: &RegularExpressionLiteralExpr,
        context: &mut Self::Context,
    ) {
        if let Some(ty) = &ast.r#type {
            self.visit_type(ty, context);
        }
    }

    fn visit_localized_string(&mut self, ast: &LocalizedString, context: &mut Self::Context) {
        self.visit_all_expressions(&ast.expressions, context);
        if let Some(ty) = &ast.r#type {
            self.visit_type(ty, context);
        }
    }

    fn visit_external_expr(&mut self, ast: &ExternalExpr, context: &mut Self::Context) {
        if let Some(params) = &ast.type_params {
            for param in params {
                self.visit_type(param, context);
            }
        }
        if let Some(ty) = &ast.r#type {
            self.visit_type(ty, context);
        }
    }

    fn visit_conditional_expr(&mut self, ast: &ConditionalExpr, context: &mut Self::Context) {
        self.visit_expr(&ast.condition, context);
        self.visit_expr(&ast.true_case, context);
        if let Some(fc) = &ast.false_case {
            self.visit_expr(fc, context);
        }
        if let Some(ty) = &ast.r#type {
            self.visit_type(ty, context);
        }
    }

    fn visit_not_expr(&mut self, ast: &NotExpr, context: &mut Self::Context) {
        self.visit_expr(&ast.condition, context);
        if let Some(ty) = &ast.r#type {
            self.visit_type(ty, context);
        }
    }

    fn visit_function_expr(&mut self, ast: &FunctionExpr, context: &mut Self::Context) {
        self.visit_all_statements(&ast.statements, context);
        if let Some(ty) = &ast.r#type {
            self.visit_type(ty, context);
        }
    }

    fn visit_arrow_function_expr(&mut self, ast: &ArrowFunctionExpr, context: &mut Self::Context) {
        match &ast.body {
            ArrowFunctionBody::Statements(stmts) => self.visit_all_statements(stmts, context),
            ArrowFunctionBody::Expr(expr) => self.visit_expr(expr, context),
        }
        if let Some(ty) = &ast.r#type {
            self.visit_type(ty, context);
        }
    }

    fn visit_unary_operator_expr(&mut self, ast: &UnaryOperatorExpr, context: &mut Self::Context) {
        self.visit_expr(&ast.expr, context);
        if let Some(ty) = &ast.r#type {
            self.visit_type(ty, context);
        }
    }

    fn visit_typeof_expr(&mut self, ast: &TypeofExpr, context: &mut Self::Context) {
        self.visit_expr(&ast.expr, context);
        if let Some(ty) = &ast.r#type {
            self.visit_type(ty, context);
        }
    }

    fn visit_void_expr(&mut self, ast: &VoidExpr, context: &mut Self::Context) {
        self.visit_expr(&ast.expr, context);
        if let Some(ty) = &ast.r#type {
            self.visit_type(ty, context);
        }
    }

    fn visit_binary_operator_expr(
        &mut self,
        ast: &BinaryOperatorExpr,
        context: &mut Self::Context,
    ) {
        self.visit_expr(&ast.lhs, context);
        self.visit_expr(&ast.rhs, context);
        if let Some(ty) = &ast.r#type {
            self.visit_type(ty, context);
        }
    }

    fn visit_read_prop_expr(&mut self, ast: &ReadPropExpr, context: &mut Self::Context) {
        self.visit_expr(&ast.receiver, context);
        if let Some(ty) = &ast.r#type {
            self.visit_type(ty, context);
        }
    }

    fn visit_read_key_expr(&mut self, ast: &ReadKeyExpr, context: &mut Self::Context) {
        self.visit_expr(&ast.receiver, context);
        self.visit_expr(&ast.index, context);
        if let Some(ty) = &ast.r#type {
            self.visit_type(ty, context);
        }
    }

    fn visit_literal_array_expr(&mut self, ast: &LiteralArrayExpr, context: &mut Self::Context) {
        self.visit_all_expressions(&ast.entries, context);
        if let Some(ty) = &ast.r#type {
            self.visit_type(ty, context);
        }
    }

    fn visit_literal_map_expr(&mut self, ast: &LiteralMapExpr, context: &mut Self::Context) {
        for entry in &ast.entries {
            match entry {
                LiteralMapEntry::Property(p) => self.visit_expr(&p.value, context),
                LiteralMapEntry::Spread(s) => self.visit_expr(&s.expression, context),
            }
        }
        if let Some(ty) = &ast.r#type {
            self.visit_type(ty, context);
        }
    }

    fn visit_comma_expr(&mut self, ast: &CommaExpr, context: &mut Self::Context) {
        self.visit_all_expressions(&ast.parts, context);
        if let Some(ty) = &ast.r#type {
            self.visit_type(ty, context);
        }
    }

    fn visit_template_literal_expr(
        &mut self,
        ast: &TemplateLiteralExpr,
        context: &mut Self::Context,
    ) {
        for el in &ast.elements {
            self.visit_template_literal_element_expr(el, context);
        }
        self.visit_all_expressions(&ast.expressions, context);
        if let Some(ty) = &ast.r#type {
            self.visit_type(ty, context);
        }
    }

    fn visit_template_literal_element_expr(
        &mut self,
        ast: &TemplateLiteralElementExpr,
        context: &mut Self::Context,
    ) {
        if let Some(ty) = &ast.r#type {
            self.visit_type(ty, context);
        }
    }

    fn visit_parenthesized_expr(&mut self, ast: &ParenthesizedExpr, context: &mut Self::Context) {
        self.visit_expr(&ast.expr, context);
        if let Some(ty) = &ast.r#type {
            self.visit_type(ty, context);
        }
    }

    fn visit_spread_element_expr(&mut self, ast: &SpreadElementExpr, context: &mut Self::Context) {
        self.visit_expr(&ast.expression, context);
        if let Some(ty) = &ast.r#type {
            self.visit_type(ty, context);
        }
    }

    fn visit_fixup_expr(&mut self, ast: &FixupExpr, context: &mut Self::Context) {
        ast.with_resolved(|resolved| self.visit_expr(resolved, context));
    }

    fn visit_all_expressions(&mut self, exprs: &[Expression], context: &mut Self::Context) {
        for expr in exprs {
            self.visit_expr(expr, context);
        }
    }

    fn visit_stmt(&mut self, stmt: &Statement, context: &mut Self::Context) {
        match stmt {
            Statement::DeclareVar(s) => self.visit_declare_var_stmt(s, context),
            Statement::DeclareFunction(s) => self.visit_declare_function_stmt(s, context),
            Statement::Expression(s) => self.visit_expression_stmt(s, context),
            Statement::Return(s) => self.visit_return_stmt(s, context),
            Statement::If(s) => self.visit_if_stmt(s, context),
        }
    }

    fn visit_declare_var_stmt(&mut self, stmt: &DeclareVarStmt, context: &mut Self::Context) {
        if let Some(val) = &stmt.value {
            self.visit_expr(val, context);
        }
        if let Some(ty) = &stmt.r#type {
            self.visit_type(ty, context);
        }
    }

    fn visit_declare_function_stmt(
        &mut self,
        stmt: &DeclareFunctionStmt,
        context: &mut Self::Context,
    ) {
        self.visit_all_statements(&stmt.statements, context);
        if let Some(ty) = &stmt.r#type {
            self.visit_type(ty, context);
        }
    }

    fn visit_expression_stmt(&mut self, stmt: &ExpressionStmt, context: &mut Self::Context) {
        self.visit_expr(&stmt.expr, context);
    }

    fn visit_return_stmt(&mut self, stmt: &ReturnStmt, context: &mut Self::Context) {
        self.visit_expr(&stmt.value, context);
    }

    fn visit_if_stmt(&mut self, stmt: &IfStmt, context: &mut Self::Context) {
        self.visit_expr(&stmt.condition, context);
        self.visit_all_statements(&stmt.true_case, context);
        self.visit_all_statements(&stmt.false_case, context);
    }

    fn visit_all_statements(&mut self, stmts: &[Statement], context: &mut Self::Context) {
        for stmt in stmts {
            self.visit_stmt(stmt, context);
        }
    }
}

/// AST rewriter trait that recursively transforms [`Expression`] and [`Statement`] trees.
pub trait AstTransformer {
    fn transform_expr(&mut self, expr: Expression) -> Expression {
        match expr {
            Expression::ReadVar(e) => self.transform_read_var_expr(e),
            Expression::WriteVar(e) => self.transform_write_var_expr(e),
            Expression::WriteKey(e) => self.transform_write_key_expr(e),
            Expression::WriteProp(e) => self.transform_write_prop_expr(e),
            Expression::InvokeFunction(e) => self.transform_invoke_function_expr(e),
            Expression::TaggedTemplateLiteral(e) => self.transform_tagged_template_literal_expr(e),
            Expression::TemplateLiteral(e) => self.transform_template_literal_expr(e),
            Expression::TemplateLiteralElement(e) => {
                self.transform_template_literal_element_expr(e)
            }
            Expression::Instantiate(e) => self.transform_instantiate_expr(e),
            Expression::Literal(e) => self.transform_literal_expr(e),
            Expression::Localized(e) => self.transform_localized_string(e),
            Expression::External(e) => self.transform_external_expr(e),
            Expression::Conditional(e) => self.transform_conditional_expr(e),
            Expression::DynamicImport(e) => self.transform_dynamic_import_expr(e),
            Expression::Not(e) => self.transform_not_expr(e),
            Expression::Function(e) => self.transform_function_expr(e),
            Expression::ArrowFunction(e) => self.transform_arrow_function_expr(e),
            Expression::UnaryOperator(e) => self.transform_unary_operator_expr(e),
            Expression::Parenthesized(e) => self.transform_parenthesized_expr(e),
            Expression::BinaryOperator(e) => self.transform_binary_operator_expr(e),
            Expression::ReadProp(e) => self.transform_read_prop_expr(e),
            Expression::ReadKey(e) => self.transform_read_key_expr(e),
            Expression::LiteralArray(e) => self.transform_literal_array_expr(e),
            Expression::LiteralMap(e) => self.transform_literal_map_expr(e),
            Expression::Comma(e) => self.transform_comma_expr(e),
            Expression::Typeof(e) => self.transform_typeof_expr(e),
            Expression::Void(e) => self.transform_void_expr(e),
            Expression::WrappedNode(e) => self.transform_wrapped_node_expr(e),
            Expression::RegularExpressionLiteral(e) => {
                self.transform_regular_expression_literal(e)
            }
            Expression::SpreadElement(e) => self.transform_spread_element_expr(e),
            Expression::Fixup(e) => self.transform_fixup_expr(e),
        }
    }

    fn transform_read_var_expr(&mut self, expr: ReadVarExpr) -> Expression {
        Expression::ReadVar(expr)
    }

    fn transform_write_var_expr(&mut self, mut expr: WriteVarExpr) -> Expression {
        *expr.value = self.transform_expr(*expr.value);
        Expression::WriteVar(expr)
    }

    fn transform_write_key_expr(&mut self, mut expr: WriteKeyExpr) -> Expression {
        *expr.receiver = self.transform_expr(*expr.receiver);
        *expr.index = self.transform_expr(*expr.index);
        *expr.value = self.transform_expr(*expr.value);
        Expression::WriteKey(expr)
    }

    fn transform_write_prop_expr(&mut self, mut expr: WritePropExpr) -> Expression {
        *expr.receiver = self.transform_expr(*expr.receiver);
        *expr.value = self.transform_expr(*expr.value);
        Expression::WriteProp(expr)
    }

    fn transform_invoke_function_expr(&mut self, mut expr: InvokeFunctionExpr) -> Expression {
        *expr.fn_expr = self.transform_expr(*expr.fn_expr);
        expr.args = self.transform_all_expressions(expr.args);
        Expression::InvokeFunction(expr)
    }

    fn transform_tagged_template_literal_expr(
        &mut self,
        mut expr: TaggedTemplateLiteralExpr,
    ) -> Expression {
        *expr.tag = self.transform_expr(*expr.tag);
        expr.template.expressions = self.transform_all_expressions(expr.template.expressions);
        Expression::TaggedTemplateLiteral(expr)
    }

    fn transform_template_literal_expr(&mut self, mut expr: TemplateLiteralExpr) -> Expression {
        expr.expressions = self.transform_all_expressions(expr.expressions);
        Expression::TemplateLiteral(expr)
    }

    fn transform_template_literal_element_expr(
        &mut self,
        expr: TemplateLiteralElementExpr,
    ) -> Expression {
        Expression::TemplateLiteralElement(expr)
    }

    fn transform_instantiate_expr(&mut self, mut expr: InstantiateExpr) -> Expression {
        *expr.class_expr = self.transform_expr(*expr.class_expr);
        expr.args = self.transform_all_expressions(expr.args);
        Expression::Instantiate(expr)
    }

    fn transform_literal_expr(&mut self, expr: LiteralExpr) -> Expression {
        Expression::Literal(expr)
    }

    fn transform_localized_string(&mut self, mut expr: LocalizedString) -> Expression {
        expr.expressions = self.transform_all_expressions(expr.expressions);
        Expression::Localized(expr)
    }

    fn transform_external_expr(&mut self, expr: ExternalExpr) -> Expression {
        Expression::External(expr)
    }

    fn transform_conditional_expr(&mut self, mut expr: ConditionalExpr) -> Expression {
        *expr.condition = self.transform_expr(*expr.condition);
        *expr.true_case = self.transform_expr(*expr.true_case);
        expr.false_case = expr.false_case.map(|fc| Box::new(self.transform_expr(*fc)));
        Expression::Conditional(expr)
    }

    fn transform_dynamic_import_expr(&mut self, mut expr: DynamicImportExpr) -> Expression {
        if let DynamicImportUrl::Expr(url_expr) = expr.url {
            expr.url = DynamicImportUrl::Expr(Box::new(self.transform_expr(*url_expr)));
        }
        Expression::DynamicImport(expr)
    }

    fn transform_not_expr(&mut self, mut expr: NotExpr) -> Expression {
        *expr.condition = self.transform_expr(*expr.condition);
        Expression::Not(expr)
    }

    fn transform_function_expr(&mut self, mut expr: FunctionExpr) -> Expression {
        expr.statements = self.transform_all_statements(expr.statements);
        Expression::Function(expr)
    }

    fn transform_arrow_function_expr(&mut self, mut expr: ArrowFunctionExpr) -> Expression {
        expr.body = match expr.body {
            ArrowFunctionBody::Expr(b) => ArrowFunctionBody::Expr(Box::new(self.transform_expr(*b))),
            ArrowFunctionBody::Statements(stmts) => {
                ArrowFunctionBody::Statements(self.transform_all_statements(stmts))
            }
        };
        Expression::ArrowFunction(expr)
    }

    fn transform_unary_operator_expr(&mut self, mut expr: UnaryOperatorExpr) -> Expression {
        *expr.expr = self.transform_expr(*expr.expr);
        Expression::UnaryOperator(expr)
    }

    fn transform_parenthesized_expr(&mut self, mut expr: ParenthesizedExpr) -> Expression {
        *expr.expr = self.transform_expr(*expr.expr);
        Expression::Parenthesized(expr)
    }

    fn transform_binary_operator_expr(&mut self, mut expr: BinaryOperatorExpr) -> Expression {
        *expr.lhs = self.transform_expr(*expr.lhs);
        *expr.rhs = self.transform_expr(*expr.rhs);
        Expression::BinaryOperator(expr)
    }

    fn transform_read_prop_expr(&mut self, mut expr: ReadPropExpr) -> Expression {
        *expr.receiver = self.transform_expr(*expr.receiver);
        Expression::ReadProp(expr)
    }

    fn transform_read_key_expr(&mut self, mut expr: ReadKeyExpr) -> Expression {
        *expr.receiver = self.transform_expr(*expr.receiver);
        *expr.index = self.transform_expr(*expr.index);
        Expression::ReadKey(expr)
    }

    fn transform_literal_array_expr(&mut self, mut expr: LiteralArrayExpr) -> Expression {
        expr.entries = self.transform_all_expressions(expr.entries);
        Expression::LiteralArray(expr)
    }

    fn transform_literal_map_expr(&mut self, mut expr: LiteralMapExpr) -> Expression {
        expr.entries = expr
            .entries
            .into_iter()
            .map(|entry| match entry {
                LiteralMapEntry::Property(mut p) => {
                    p.value = self.transform_expr(p.value);
                    LiteralMapEntry::Property(p)
                }
                LiteralMapEntry::Spread(mut s) => {
                    s.expression = self.transform_expr(s.expression);
                    LiteralMapEntry::Spread(s)
                }
            })
            .collect();
        Expression::LiteralMap(expr)
    }

    fn transform_comma_expr(&mut self, mut expr: CommaExpr) -> Expression {
        expr.parts = self.transform_all_expressions(expr.parts);
        Expression::Comma(expr)
    }

    fn transform_typeof_expr(&mut self, mut expr: TypeofExpr) -> Expression {
        *expr.expr = self.transform_expr(*expr.expr);
        Expression::Typeof(expr)
    }

    fn transform_void_expr(&mut self, mut expr: VoidExpr) -> Expression {
        *expr.expr = self.transform_expr(*expr.expr);
        Expression::Void(expr)
    }

    fn transform_wrapped_node_expr(&mut self, expr: WrappedNodeExpr) -> Expression {
        Expression::WrappedNode(expr)
    }

    fn transform_regular_expression_literal(
        &mut self,
        expr: RegularExpressionLiteralExpr,
    ) -> Expression {
        Expression::RegularExpressionLiteral(expr)
    }

    fn transform_spread_element_expr(&mut self, mut expr: SpreadElementExpr) -> Expression {
        *expr.expression = self.transform_expr(*expr.expression);
        Expression::SpreadElement(expr)
    }

    fn transform_fixup_expr(&mut self, expr: FixupExpr) -> Expression {
        let resolved = expr.resolved();
        self.transform_expr(resolved)
    }

    fn transform_all_expressions(&mut self, exprs: Vec<Expression>) -> Vec<Expression> {
        exprs
            .into_iter()
            .map(|e| self.transform_expr(e))
            .collect()
    }

    fn transform_stmt(&mut self, stmt: Statement) -> Statement {
        match stmt {
            Statement::DeclareVar(s) => self.transform_declare_var_stmt(s),
            Statement::DeclareFunction(s) => self.transform_declare_function_stmt(s),
            Statement::Expression(s) => self.transform_expression_stmt(s),
            Statement::Return(s) => self.transform_return_stmt(s),
            Statement::If(s) => self.transform_if_stmt(s),
        }
    }

    fn transform_declare_var_stmt(&mut self, mut stmt: DeclareVarStmt) -> Statement {
        stmt.value = stmt.value.map(|v| self.transform_expr(v));
        Statement::DeclareVar(stmt)
    }

    fn transform_declare_function_stmt(&mut self, mut stmt: DeclareFunctionStmt) -> Statement {
        stmt.statements = self.transform_all_statements(stmt.statements);
        Statement::DeclareFunction(stmt)
    }

    fn transform_expression_stmt(&mut self, mut stmt: ExpressionStmt) -> Statement {
        stmt.expr = self.transform_expr(stmt.expr);
        Statement::Expression(stmt)
    }

    fn transform_return_stmt(&mut self, mut stmt: ReturnStmt) -> Statement {
        stmt.value = self.transform_expr(stmt.value);
        Statement::Return(stmt)
    }

    fn transform_if_stmt(&mut self, mut stmt: IfStmt) -> Statement {
        stmt.condition = self.transform_expr(stmt.condition);
        stmt.true_case = self.transform_all_statements(stmt.true_case);
        stmt.false_case = self.transform_all_statements(stmt.false_case);
        Statement::If(stmt)
    }

    fn transform_all_statements(&mut self, stmts: Vec<Statement>) -> Vec<Statement> {
        stmts
            .into_iter()
            .map(|s| self.transform_stmt(s))
            .collect()
    }
}

// ============================================================================
// Convenience Constructors
// ============================================================================

pub fn leading_comment(
    text: impl Into<String>,
    multiline: bool,
    trailing_newline: bool,
) -> LeadingComment {
    LeadingComment::new(text, multiline, trailing_newline)
}

pub fn js_doc_comment(tags: Vec<JSDocTag>) -> JSDocComment {
    JSDocComment::new(tags)
}

pub fn variable(name: impl Into<String>) -> Expression {
    Expression::ReadVar(ReadVarExpr::new(name))
}

pub fn variable_with_type(
    name: impl Into<String>,
    r#type: Option<Type>,
    source_span: Option<ParseSourceSpan>,
) -> Expression {
    Expression::ReadVar(ReadVarExpr::with_details(
        name,
        r#type,
        source_span,
        Vec::new(),
    ))
}

pub fn import_expr(id: ExternalReference) -> Expression {
    Expression::External(ExternalExpr::new(id, None, None, None))
}

pub fn import_expr_with_params(
    id: ExternalReference,
    type_params: Option<Vec<Type>>,
    source_span: Option<ParseSourceSpan>,
) -> Expression {
    Expression::External(ExternalExpr::new(id, None, type_params, source_span))
}

pub fn import_type(
    id: ExternalReference,
    type_params: Option<Vec<Type>>,
    type_modifiers: TypeModifier,
) -> Type {
    expression_type(
        import_expr_with_params(id, type_params, None),
        type_modifiers,
        None,
    )
}

pub fn expression_type(
    expr: Expression,
    type_modifiers: TypeModifier,
    type_params: Option<Vec<Type>>,
) -> Type {
    Type::Expression(ExpressionType::new(expr, type_modifiers, type_params))
}

pub fn transplanted_type<T: Any + fmt::Debug + Send + Sync>(
    r#type: T,
    type_modifiers: TypeModifier,
) -> Type {
    Type::Transplanted(TransplantedType::new(r#type, type_modifiers))
}

pub fn typeof_expr(expr: Expression) -> Expression {
    Expression::Typeof(TypeofExpr::new(expr))
}

pub fn void_expr(expr: Expression) -> Expression {
    Expression::Void(VoidExpr::new(expr))
}

pub fn literal(value: impl Into<LiteralValue>) -> Expression {
    Expression::Literal(LiteralExpr::new(value, None, None))
}

pub fn literal_with_type(
    value: impl Into<LiteralValue>,
    r#type: Option<Type>,
    source_span: Option<ParseSourceSpan>,
) -> Expression {
    Expression::Literal(LiteralExpr::new(value, r#type, source_span))
}

pub fn literal_arr(values: Vec<Expression>) -> Expression {
    Expression::LiteralArray(LiteralArrayExpr::new(values, None, None))
}

pub fn literal_arr_with_type(
    values: Vec<Expression>,
    r#type: Option<Type>,
    source_span: Option<ParseSourceSpan>,
) -> Expression {
    Expression::LiteralArray(LiteralArrayExpr::new(values, r#type, source_span))
}

pub fn literal_map(values: Vec<(String, Expression, bool)>) -> Expression {
    let entries = values
        .into_iter()
        .map(|(key, value, quoted)| LiteralMapEntry::property(key, value, quoted))
        .collect();
    Expression::LiteralMap(LiteralMapExpr::new(entries, None, None))
}

pub fn literal_map_with_type(
    values: Vec<(String, Expression, bool)>,
    map_type: Option<MapType>,
) -> Expression {
    let entries = values
        .into_iter()
        .map(|(key, value, quoted)| LiteralMapEntry::property(key, value, quoted))
        .collect();
    Expression::LiteralMap(LiteralMapExpr::new(entries, map_type, None))
}

pub fn unary(operator: UnaryOperator, expr: Expression) -> Expression {
    Expression::UnaryOperator(UnaryOperatorExpr::new(
        operator,
        expr,
        None,
        None,
        true,
        Vec::new(),
        true,
    ))
}

pub fn not(expr: Expression) -> Expression {
    Expression::Not(NotExpr::new(expr, None))
}

pub fn fn_expr(params: Vec<FnParam>, body: Vec<Statement>) -> Expression {
    Expression::Function(FunctionExpr::new(
        params,
        body,
        None,
        None,
        None,
        Vec::new(),
    ))
}

pub fn fn_expr_full(
    params: Vec<FnParam>,
    body: Vec<Statement>,
    r#type: Option<Type>,
    source_span: Option<ParseSourceSpan>,
    name: Option<String>,
) -> Expression {
    Expression::Function(FunctionExpr::new(
        params,
        body,
        r#type,
        source_span,
        name,
        Vec::new(),
    ))
}

pub fn arrow_fn(params: Vec<FnParam>, body: impl Into<ArrowFunctionBody>) -> Expression {
    Expression::ArrowFunction(ArrowFunctionExpr::new(params, body, None, None))
}

pub fn if_stmt(
    condition: Expression,
    then_clause: Vec<Statement>,
    else_clause: Vec<Statement>,
) -> Statement {
    Statement::If(IfStmt::new(
        condition,
        then_clause,
        else_clause,
        None,
        Vec::new(),
    ))
}

pub fn tagged_template(tag: Expression, template: TemplateLiteralExpr) -> Expression {
    Expression::TaggedTemplateLiteral(TaggedTemplateLiteralExpr::new(tag, template, None, None))
}

pub fn localized_string(
    meta_block: I18nMetaBlock,
    message_parts: Vec<LiteralPiece>,
    placeholder_names: Vec<PlaceholderPiece>,
    expressions: Vec<Expression>,
    source_span: Option<ParseSourceSpan>,
) -> Expression {
    Expression::Localized(LocalizedString::new(
        meta_block,
        message_parts,
        placeholder_names,
        expressions,
        source_span,
    ))
}

pub fn is_null(exp: &Expression) -> bool {
    matches!(exp, Expression::Literal(lit) if lit.value == LiteralValue::Null)
}

#[cfg(test)]
mod tests {
    use indexmap::IndexMap;

    use super::*;

    #[test]
    fn type_and_stmt_modifiers_work() {
        let m = StmtModifier::Final | StmtModifier::Exported;
        assert!(m.has_modifier(StmtModifier::Final));
        assert!(m.has_modifier(StmtModifier::Exported));
        assert!(!m.has_modifier(StmtModifier::Private));

        let tm = TypeModifier::Const;
        assert!(tm.has_modifier(TypeModifier::Const));
        assert!(!BOOL_TYPE.has_modifier(TypeModifier::Const));
    }

    #[test]
    fn is_constant_checks() {
        assert!(literal(42).is_constant());
        assert!(literal("hello").is_constant());
        assert!(literal(true).is_constant());
        assert!(NULL_EXPR.is_constant());
        assert!(
            Expression::RegularExpressionLiteral(RegularExpressionLiteralExpr::new(
                "abc",
                Some("gi".to_string()),
                None
            ))
            .is_constant()
        );
        assert!(literal_arr(vec![literal(1), literal("two")]).is_constant());
        assert!(!literal_arr(vec![literal(1), variable("x")]).is_constant());

        let const_map = literal_map(vec![("a".to_string(), literal(1), false)]);
        assert!(const_map.is_constant());

        let non_const_map = literal_map(vec![("a".to_string(), variable("x"), false)]);
        assert!(!non_const_map.is_constant());

        assert!(typeof_expr(literal("x")).is_constant());
        assert!(!typeof_expr(variable("x")).is_constant());
        assert!(void_expr(literal(0)).is_constant());
        assert!(Expression::Parenthesized(ParenthesizedExpr::new(literal(1))).is_constant());
        assert!(!variable("a").is_constant());
        assert!(!variable("a").plus(literal(1)).is_constant());
    }

    #[test]
    fn is_equivalent_checks() {
        assert!(literal(1).is_equivalent(&literal(1.0)));
        assert!(!literal(1).is_equivalent(&literal(2)));
        assert!(variable("foo").is_equivalent(&variable_with_type(
            "foo",
            Some(STRING_TYPE),
            None
        )));
        assert!(!variable("foo").is_equivalent(&variable("bar")));

        let expr1 = variable("a").prop("b").call_fn(vec![literal(1), literal("x")]);
        let expr2 = variable("a").prop("b").call_fn(vec![literal(1), literal("x")]);
        let expr3 = variable("a").prop("b").call_fn(vec![literal(2), literal("x")]);
        assert!(expr1.is_equivalent(&expr2));
        assert!(!expr1.is_equivalent(&expr3));

        let arr1 = literal_arr(vec![literal(1), literal(2)]);
        let arr2 = literal_arr(vec![literal(1), literal(2)]);
        assert!(arr1.is_equivalent(&arr2));

        let map1 = literal_map(vec![("k".to_string(), literal(true), false)]);
        let map2 = literal_map(vec![("k".to_string(), literal(true), true)]);
        assert!(map1.is_equivalent(&map2));

        let fn1 = arrow_fn(
            vec![FnParam::new("x", None)],
            variable("x").plus(literal(1)),
        );
        let fn2 = arrow_fn(
            vec![FnParam::new("x", Some(NUMBER_TYPE))],
            variable("x").plus(literal(1)),
        );
        assert!(fn1.is_equivalent(&fn2));
    }

    #[test]
    fn expression_chaining_and_statement_helpers() {
        let chained = variable("ctx")
            .prop("items")
            .key(literal(0))
            .nullish_coalesce(literal("fallback"))
            .cast(STRING_TYPE);
        assert_eq!(chained.get_type(), Some(&STRING_TYPE));

        let blank_check = variable("val").is_blank();
        assert!(blank_check.is_equivalent(&variable("val").equals(NULL_EXPR)));
        assert!(is_null(&NULL_EXPR));
        assert!(is_null(&TYPED_NULL_EXPR));
        assert!(!is_null(&literal(0)));

        let stmt1 = variable("x").plus(literal(1)).to_stmt();
        let stmt2 = variable("x").plus(literal(1)).to_stmt();
        assert!(stmt1.is_equivalent(&stmt2));
    }

    #[test]
    fn localized_string_head_and_template_part_serialization() {
        let meta = I18nMetaBlock {
            id: None,
            custom_id: Some("myId".to_string()),
            legacy_ids: vec!["legacy1".to_string(), "legacy2".to_string()],
            description: Some("desc:with:colons".to_string()),
            meaning: Some("meaning".to_string()),
        };
        let icu_msg = Message::new(
            Vec::new(),
            IndexMap::new(),
            IndexMap::new(),
            "icuMeaning",
            "icuDesc",
            "",
        );
        let mut icu_msg = icu_msg;
        icu_msg.message_string = "{VAR_PLURAL, plural, =1 {one} other {many}}".to_string();

        let loc = LocalizedString::new(
            meta,
            vec![
                LiteralPiece::new("Hello `world` ${x}: ", None),
                LiteralPiece::new("!", None),
            ],
            vec![PlaceholderPiece::new("PH_1", None, Some(icu_msg.clone()))],
            vec![variable("name")],
            None,
        );

        let head = loc.serialize_i18n_head();
        assert_eq!(
            head.cooked,
            ":meaning|desc:with:colons@@myId\u{241F}legacy1\u{241F}legacy2:Hello `world` ${x}: "
        );
        assert_eq!(
            head.raw,
            ":meaning|desc\\:with\\:colons@@myId\u{241F}legacy1\u{241F}legacy2:Hello \\`world\\` $\\{x}: "
        );

        let tail = loc.serialize_i18n_template_part(1);
        let expected_icu_id = compute_msg_id(&icu_msg.message_string, &icu_msg.meaning);
        assert_eq!(tail.cooked, format!(":PH_1@@{expected_icu_id}:!"));
        assert_eq!(tail.raw, format!(":PH_1@@{expected_icu_id}:!"));

        // Empty metadata with leading colon in message part escapes starting colon in `raw`.
        let empty_meta_loc = LocalizedString::new(
            I18nMetaBlock::default(),
            vec![LiteralPiece::new(":leading colon", None)],
            Vec::new(),
            Vec::new(),
            None,
        );
        let empty_head = empty_meta_loc.serialize_i18n_head();
        assert_eq!(empty_head.cooked, ":leading colon");
        assert_eq!(empty_head.raw, "\\:leading colon");
    }

    #[test]
    fn jsdoc_comment_serialization() {
        let single = js_doc_comment(vec![JSDocTag::with_tag(JSDocTagName::Desc, None::<String>)]);
        assert_eq!(single.to_string(), "* @desc ");

        let multi = js_doc_comment(vec![
            JSDocTag::with_tag(JSDocTagName::Desc, Some("Hello @user")),
            JSDocTag::with_tag(JSDocTagName::Meaning, Some("greeting")),
        ]);
        assert_eq!(multi.to_string(), "*\n * @desc Hello \\@user\n * @meaning greeting\n ");
    }

    #[test]
    fn ast_transformer_rewrites_expressions_in_statements() {
        struct RenameVar;
        impl AstTransformer for RenameVar {
            fn transform_read_var_expr(&mut self, mut expr: ReadVarExpr) -> Expression {
                if expr.name == "oldName" {
                    expr.name = "newName".to_string();
                }
                Expression::ReadVar(expr)
            }
        }

        let stmt = if_stmt(
            variable("oldName"),
            vec![Statement::Return(ReturnStmt::new(
                variable("oldName").plus(literal(1)),
                None,
                Vec::new(),
            ))],
            Vec::new(),
        );
        let transformed = RenameVar.transform_stmt(stmt);
        let expected = if_stmt(
            variable("newName"),
            vec![Statement::Return(ReturnStmt::new(
                variable("newName").plus(literal(1)),
                None,
                Vec::new(),
            ))],
            Vec::new(),
        );
        assert!(transformed.is_equivalent(&expected));
    }
}
