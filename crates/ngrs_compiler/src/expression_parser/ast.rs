//! Port of `@angular/compiler/src/expression_parser/ast.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/expression_parser/ast.ts`

use std::fmt;

use crate::core::SecurityContext;
use crate::util::{ParseError, ParseSourceSpan};

/// Alias for [`ParseError`] used by expression parser consumers.
pub type ParserError = ParseError;

/// Relative byte span within an expression string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ParseSpan {
    pub start: usize,
    pub end: usize,
}

impl ParseSpan {
    pub const fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }

    pub const fn to_absolute(self, absolute_offset: usize) -> AbsoluteSourceSpan {
        AbsoluteSourceSpan::new(absolute_offset + self.start, absolute_offset + self.end)
    }
}

/// Records the absolute byte offsets of a text span in a source file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct AbsoluteSourceSpan {
    pub start: usize,
    pub end: usize,
}

impl AbsoluteSourceSpan {
    pub const fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }
}

/// Formats an `f64` matching JavaScript's `Number.prototype.toString()` semantics.
pub fn format_js_number(n: f64) -> String {
    if n.is_nan() {
        return "NaN".to_string();
    }
    if n.is_infinite() {
        return if n.is_sign_negative() {
            "-Infinity".to_string()
        } else {
            "Infinity".to_string()
        };
    }
    if n == 0.0 {
        return "0".to_string();
    }
    let abs = n.abs();
    if !(1e-6..1e21).contains(&abs) {
        let exp_str = format!("{n:e}");
        if let Some((mantissa, exp)) = exp_str.split_once('e')
            && let Ok(exp_num) = exp.parse::<i32>() {
                if exp_num >= 0 {
                    return format!("{mantissa}e+{exp_num}");
                }
                return format!("{mantissa}e{exp_num}");
            }
        return exp_str;
    }
    n.to_string()
}

/// Primitive value stored inside a [`LiteralPrimitive`] AST node.
#[derive(Debug, Clone, PartialEq)]
pub enum LiteralPrimitiveValue {
    String(String),
    Number(f64),
    Boolean(bool),
    Null,
    Undefined,
}

impl fmt::Display for LiteralPrimitiveValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::String(s) => f.write_str(s),
            Self::Number(n) => f.write_str(&format_js_number(*n)),
            Self::Boolean(b) => write!(f, "{b}"),
            Self::Null => f.write_str("null"),
            Self::Undefined => f.write_str("undefined"),
        }
    }
}

impl From<&str> for LiteralPrimitiveValue {
    fn from(value: &str) -> Self {
        Self::String(value.to_string())
    }
}

impl From<String> for LiteralPrimitiveValue {
    fn from(value: String) -> Self {
        Self::String(value)
    }
}

impl From<f64> for LiteralPrimitiveValue {
    fn from(value: f64) -> Self {
        Self::Number(value)
    }
}

impl From<bool> for LiteralPrimitiveValue {
    fn from(value: bool) -> Self {
        Self::Boolean(value)
    }
}

/// Angular expression AST node.
#[derive(Debug, Clone, PartialEq)]
pub enum AST {
    EmptyExpr(EmptyExpr),
    ImplicitReceiver(ImplicitReceiver),
    ThisReceiver(ThisReceiver),
    Chain(Chain),
    Conditional(Conditional),
    PropertyRead(PropertyRead),
    SafePropertyRead(SafePropertyRead),
    KeyedRead(KeyedRead),
    SafeKeyedRead(SafeKeyedRead),
    BindingPipe(BindingPipe),
    LiteralPrimitive(LiteralPrimitive),
    LiteralArray(LiteralArray),
    SpreadElement(SpreadElement),
    LiteralMap(LiteralMap),
    Interpolation(Interpolation),
    Binary(Binary),
    Unary(Unary),
    PrefixNot(PrefixNot),
    TypeofExpression(TypeofExpression),
    VoidExpression(VoidExpression),
    NonNullAssert(NonNullAssert),
    Call(Call),
    SafeCall(SafeCall),
    TaggedTemplateLiteral(TaggedTemplateLiteral),
    TemplateLiteral(TemplateLiteral),
    TemplateLiteralElement(TemplateLiteralElement),
    ParenthesizedExpression(ParenthesizedExpression),
    ArrowFunction(ArrowFunction),
    RegularExpressionLiteral(RegularExpressionLiteral),
}

impl AST {
    /// Relative [`ParseSpan`] of this AST node within the parsed expression.
    pub const fn span(&self) -> ParseSpan {
        match self {
            Self::EmptyExpr(n) => n.span,
            Self::ImplicitReceiver(n) => n.span,
            Self::ThisReceiver(n) => n.span,
            Self::Chain(n) => n.span,
            Self::Conditional(n) => n.span,
            Self::PropertyRead(n) => n.span,
            Self::SafePropertyRead(n) => n.span,
            Self::KeyedRead(n) => n.span,
            Self::SafeKeyedRead(n) => n.span,
            Self::BindingPipe(n) => n.span,
            Self::LiteralPrimitive(n) => n.span,
            Self::LiteralArray(n) => n.span,
            Self::SpreadElement(n) => n.span,
            Self::LiteralMap(n) => n.span,
            Self::Interpolation(n) => n.span,
            Self::Binary(n) => n.span,
            Self::Unary(n) => n.span,
            Self::PrefixNot(n) => n.span,
            Self::TypeofExpression(n) => n.span,
            Self::VoidExpression(n) => n.span,
            Self::NonNullAssert(n) => n.span,
            Self::Call(n) => n.span,
            Self::SafeCall(n) => n.span,
            Self::TaggedTemplateLiteral(n) => n.span,
            Self::TemplateLiteral(n) => n.span,
            Self::TemplateLiteralElement(n) => n.span,
            Self::ParenthesizedExpression(n) => n.span,
            Self::ArrowFunction(n) => n.span,
            Self::RegularExpressionLiteral(n) => n.span,
        }
    }

    /// Absolute [`AbsoluteSourceSpan`] of this AST node in the source file.
    pub const fn source_span(&self) -> AbsoluteSourceSpan {
        match self {
            Self::EmptyExpr(n) => n.source_span,
            Self::ImplicitReceiver(n) => n.source_span,
            Self::ThisReceiver(n) => n.source_span,
            Self::Chain(n) => n.source_span,
            Self::Conditional(n) => n.source_span,
            Self::PropertyRead(n) => n.source_span,
            Self::SafePropertyRead(n) => n.source_span,
            Self::KeyedRead(n) => n.source_span,
            Self::SafeKeyedRead(n) => n.source_span,
            Self::BindingPipe(n) => n.source_span,
            Self::LiteralPrimitive(n) => n.source_span,
            Self::LiteralArray(n) => n.source_span,
            Self::SpreadElement(n) => n.source_span,
            Self::LiteralMap(n) => n.source_span,
            Self::Interpolation(n) => n.source_span,
            Self::Binary(n) => n.source_span,
            Self::Unary(n) => n.source_span,
            Self::PrefixNot(n) => n.source_span,
            Self::TypeofExpression(n) => n.source_span,
            Self::VoidExpression(n) => n.source_span,
            Self::NonNullAssert(n) => n.source_span,
            Self::Call(n) => n.source_span,
            Self::SafeCall(n) => n.source_span,
            Self::TaggedTemplateLiteral(n) => n.source_span,
            Self::TemplateLiteral(n) => n.source_span,
            Self::TemplateLiteralElement(n) => n.source_span,
            Self::ParenthesizedExpression(n) => n.source_span,
            Self::ArrowFunction(n) => n.source_span,
            Self::RegularExpressionLiteral(n) => n.source_span,
        }
    }

    /// Dispatches this AST node to the corresponding method on `visitor`.
    pub fn visit<V: AstVisitor + ?Sized>(&self, visitor: &mut V) -> V::Result {
        match self {
            Self::EmptyExpr(n) => visitor.visit_empty_expr(n),
            Self::ImplicitReceiver(n) => visitor.visit_implicit_receiver(n),
            Self::ThisReceiver(n) => visitor.visit_this_receiver(n),
            Self::Chain(n) => visitor.visit_chain(n),
            Self::Conditional(n) => visitor.visit_conditional(n),
            Self::PropertyRead(n) => visitor.visit_property_read(n),
            Self::SafePropertyRead(n) => visitor.visit_safe_property_read(n),
            Self::KeyedRead(n) => visitor.visit_keyed_read(n),
            Self::SafeKeyedRead(n) => visitor.visit_safe_keyed_read(n),
            Self::BindingPipe(n) => visitor.visit_pipe(n),
            Self::LiteralPrimitive(n) => visitor.visit_literal_primitive(n),
            Self::LiteralArray(n) => visitor.visit_literal_array(n),
            Self::SpreadElement(n) => visitor.visit_spread_element(n),
            Self::LiteralMap(n) => visitor.visit_literal_map(n),
            Self::Interpolation(n) => visitor.visit_interpolation(n),
            Self::Binary(n) => visitor.visit_binary(n),
            Self::Unary(n) => visitor.visit_unary(n),
            Self::PrefixNot(n) => visitor.visit_prefix_not(n),
            Self::TypeofExpression(n) => visitor.visit_typeof_expression(n),
            Self::VoidExpression(n) => visitor.visit_void_expression(n),
            Self::NonNullAssert(n) => visitor.visit_non_null_assert(n),
            Self::Call(n) => visitor.visit_call(n),
            Self::SafeCall(n) => visitor.visit_safe_call(n),
            Self::TaggedTemplateLiteral(n) => visitor.visit_tagged_template_literal(n),
            Self::TemplateLiteral(n) => visitor.visit_template_literal(n),
            Self::TemplateLiteralElement(n) => visitor.visit_template_literal_element(n),
            Self::ParenthesizedExpression(n) => visitor.visit_parenthesized_expression(n),
            Self::ArrowFunction(n) => visitor.visit_arrow_function(n),
            Self::RegularExpressionLiteral(n) => visitor.visit_regular_expression_literal(n),
        }
    }
}

impl AsRef<AST> for AST {
    fn as_ref(&self) -> &AST {
        self
    }
}

impl fmt::Display for AST {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AST")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmptyExpr {
    pub span: ParseSpan,
    pub source_span: AbsoluteSourceSpan,
}

impl EmptyExpr {
    pub const fn new(span: ParseSpan, source_span: AbsoluteSourceSpan) -> Self {
        Self { span, source_span }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImplicitReceiver {
    pub span: ParseSpan,
    pub source_span: AbsoluteSourceSpan,
}

impl ImplicitReceiver {
    pub const fn new(span: ParseSpan, source_span: AbsoluteSourceSpan) -> Self {
        Self { span, source_span }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThisReceiver {
    pub span: ParseSpan,
    pub source_span: AbsoluteSourceSpan,
}

impl ThisReceiver {
    pub const fn new(span: ParseSpan, source_span: AbsoluteSourceSpan) -> Self {
        Self { span, source_span }
    }
}

/// Multiple expressions separated by a semicolon.
#[derive(Debug, Clone, PartialEq)]
pub struct Chain {
    pub span: ParseSpan,
    pub source_span: AbsoluteSourceSpan,
    pub expressions: Vec<AST>,
}

impl Chain {
    pub fn new(span: ParseSpan, source_span: AbsoluteSourceSpan, expressions: Vec<AST>) -> Self {
        Self {
            span,
            source_span,
            expressions,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Conditional {
    pub span: ParseSpan,
    pub source_span: AbsoluteSourceSpan,
    pub condition: Box<AST>,
    pub true_exp: Box<AST>,
    pub false_exp: Box<AST>,
}

impl Conditional {
    pub fn new(
        span: ParseSpan,
        source_span: AbsoluteSourceSpan,
        condition: AST,
        true_exp: AST,
        false_exp: AST,
    ) -> Self {
        Self {
            span,
            source_span,
            condition: Box::new(condition),
            true_exp: Box::new(true_exp),
            false_exp: Box::new(false_exp),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PropertyRead {
    pub span: ParseSpan,
    pub source_span: AbsoluteSourceSpan,
    pub name_span: AbsoluteSourceSpan,
    pub receiver: Box<AST>,
    pub name: String,
}

impl PropertyRead {
    pub fn new(
        span: ParseSpan,
        source_span: AbsoluteSourceSpan,
        name_span: AbsoluteSourceSpan,
        receiver: AST,
        name: impl Into<String>,
    ) -> Self {
        Self {
            span,
            source_span,
            name_span,
            receiver: Box::new(receiver),
            name: name.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SafePropertyRead {
    pub span: ParseSpan,
    pub source_span: AbsoluteSourceSpan,
    pub name_span: AbsoluteSourceSpan,
    pub receiver: Box<AST>,
    pub name: String,
}

impl SafePropertyRead {
    pub fn new(
        span: ParseSpan,
        source_span: AbsoluteSourceSpan,
        name_span: AbsoluteSourceSpan,
        receiver: AST,
        name: impl Into<String>,
    ) -> Self {
        Self {
            span,
            source_span,
            name_span,
            receiver: Box::new(receiver),
            name: name.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct KeyedRead {
    pub span: ParseSpan,
    pub source_span: AbsoluteSourceSpan,
    pub receiver: Box<AST>,
    pub key: Box<AST>,
}

impl KeyedRead {
    pub fn new(span: ParseSpan, source_span: AbsoluteSourceSpan, receiver: AST, key: AST) -> Self {
        Self {
            span,
            source_span,
            receiver: Box::new(receiver),
            key: Box::new(key),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SafeKeyedRead {
    pub span: ParseSpan,
    pub source_span: AbsoluteSourceSpan,
    pub receiver: Box<AST>,
    pub key: Box<AST>,
}

impl SafeKeyedRead {
    pub fn new(span: ParseSpan, source_span: AbsoluteSourceSpan, receiver: AST, key: AST) -> Self {
        Self {
            span,
            source_span,
            receiver: Box::new(receiver),
            key: Box::new(key),
        }
    }
}

/// How a pipe is referenced in a [`BindingPipe`] expression.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum BindingPipeType {
    #[default]
    ReferencedByName,
    ReferencedDirectly,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BindingPipe {
    pub span: ParseSpan,
    pub source_span: AbsoluteSourceSpan,
    pub exp: Box<AST>,
    pub name: String,
    pub args: Vec<AST>,
    pub name_span: AbsoluteSourceSpan,
    pub pipe_type: BindingPipeType,
}

impl BindingPipe {
    pub fn new(
        span: ParseSpan,
        source_span: AbsoluteSourceSpan,
        exp: AST,
        name: impl Into<String>,
        args: Vec<AST>,
        name_span: AbsoluteSourceSpan,
    ) -> Self {
        Self {
            span,
            source_span,
            exp: Box::new(exp),
            name: name.into(),
            args,
            name_span,
            pipe_type: BindingPipeType::ReferencedByName,
        }
    }

    pub fn with_type(
        span: ParseSpan,
        source_span: AbsoluteSourceSpan,
        exp: AST,
        name: impl Into<String>,
        args: Vec<AST>,
        name_span: AbsoluteSourceSpan,
        pipe_type: BindingPipeType,
    ) -> Self {
        Self {
            span,
            source_span,
            exp: Box::new(exp),
            name: name.into(),
            args,
            name_span,
            pipe_type,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LiteralPrimitive {
    pub span: ParseSpan,
    pub source_span: AbsoluteSourceSpan,
    pub value: LiteralPrimitiveValue,
}

impl LiteralPrimitive {
    pub fn new(
        span: ParseSpan,
        source_span: AbsoluteSourceSpan,
        value: LiteralPrimitiveValue,
    ) -> Self {
        Self {
            span,
            source_span,
            value,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LiteralArray {
    pub span: ParseSpan,
    pub source_span: AbsoluteSourceSpan,
    pub expressions: Vec<AST>,
}

impl LiteralArray {
    pub fn new(span: ParseSpan, source_span: AbsoluteSourceSpan, expressions: Vec<AST>) -> Self {
        Self {
            span,
            source_span,
            expressions,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpreadElement {
    pub span: ParseSpan,
    pub source_span: AbsoluteSourceSpan,
    pub expression: Box<AST>,
}

impl SpreadElement {
    pub fn new(span: ParseSpan, source_span: AbsoluteSourceSpan, expression: AST) -> Self {
        Self {
            span,
            source_span,
            expression: Box::new(expression),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiteralMapPropertyKey {
    pub key: String,
    pub quoted: bool,
    pub span: ParseSpan,
    pub source_span: AbsoluteSourceSpan,
    pub is_shorthand_initialized: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiteralMapSpreadKey {
    pub span: ParseSpan,
    pub source_span: AbsoluteSourceSpan,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LiteralMapKey {
    Property(LiteralMapPropertyKey),
    Spread(LiteralMapSpreadKey),
}

impl LiteralMapKey {
    pub const fn span(&self) -> ParseSpan {
        match self {
            Self::Property(k) => k.span,
            Self::Spread(k) => k.span,
        }
    }

    pub const fn source_span(&self) -> AbsoluteSourceSpan {
        match self {
            Self::Property(k) => k.source_span,
            Self::Spread(k) => k.source_span,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LiteralMap {
    pub span: ParseSpan,
    pub source_span: AbsoluteSourceSpan,
    pub keys: Vec<LiteralMapKey>,
    pub values: Vec<AST>,
}

impl LiteralMap {
    pub fn new(
        span: ParseSpan,
        source_span: AbsoluteSourceSpan,
        keys: Vec<LiteralMapKey>,
        values: Vec<AST>,
    ) -> Self {
        Self {
            span,
            source_span,
            keys,
            values,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Interpolation {
    pub span: ParseSpan,
    pub source_span: AbsoluteSourceSpan,
    pub strings: Vec<String>,
    pub expressions: Vec<AST>,
}

impl Interpolation {
    pub fn new(
        span: ParseSpan,
        source_span: AbsoluteSourceSpan,
        strings: Vec<String>,
        expressions: Vec<AST>,
    ) -> Self {
        Self {
            span,
            source_span,
            strings,
            expressions,
        }
    }
}

pub type AssignmentOperation = String;
pub type BinaryOperation = String;

#[derive(Debug, Clone, PartialEq)]
pub struct Binary {
    pub span: ParseSpan,
    pub source_span: AbsoluteSourceSpan,
    pub operation: BinaryOperation,
    pub left: Box<AST>,
    pub right: Box<AST>,
}

impl Binary {
    pub fn new(
        span: ParseSpan,
        source_span: AbsoluteSourceSpan,
        operation: impl Into<String>,
        left: AST,
        right: AST,
    ) -> Self {
        Self {
            span,
            source_span,
            operation: operation.into(),
            left: Box::new(left),
            right: Box::new(right),
        }
    }

    pub fn is_assignment_operation(op: &str) -> bool {
        matches!(
            op,
            "=" | "+=" | "-=" | "*=" | "/=" | "%=" | "**=" | "&&=" | "||=" | "??="
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Unary {
    pub span: ParseSpan,
    pub source_span: AbsoluteSourceSpan,
    pub operator: String,
    pub expr: Box<AST>,
    pub is_prefix: bool,
}

impl Unary {
    pub fn is_update_operation(op: &str) -> bool {
        op == "++" || op == "--"
    }

    /// Creates a unary minus expression (e.g. `-x`).
    pub fn create_minus(span: ParseSpan, source_span: AbsoluteSourceSpan, expr: AST) -> Self {
        Self {
            span,
            source_span,
            operator: "-".to_string(),
            expr: Box::new(expr),
            is_prefix: true,
        }
    }

    /// Creates a unary plus expression (e.g. `+x`).
    pub fn create_plus(span: ParseSpan, source_span: AbsoluteSourceSpan, expr: AST) -> Self {
        Self {
            span,
            source_span,
            operator: "+".to_string(),
            expr: Box::new(expr),
            is_prefix: true,
        }
    }

    /// Creates a prefix update expression (e.g. `++x` or `--y`).
    pub fn create_prefix_update(
        span: ParseSpan,
        source_span: AbsoluteSourceSpan,
        operator: impl Into<String>,
        expr: AST,
    ) -> Self {
        Self {
            span,
            source_span,
            operator: operator.into(),
            expr: Box::new(expr),
            is_prefix: true,
        }
    }

    /// Creates a postfix update expression (e.g. `x++` or `y--`).
    pub fn create_postfix_update(
        span: ParseSpan,
        source_span: AbsoluteSourceSpan,
        operator: impl Into<String>,
        expr: AST,
    ) -> Self {
        Self {
            span,
            source_span,
            operator: operator.into(),
            expr: Box::new(expr),
            is_prefix: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PrefixNot {
    pub span: ParseSpan,
    pub source_span: AbsoluteSourceSpan,
    pub expression: Box<AST>,
}

impl PrefixNot {
    pub fn new(span: ParseSpan, source_span: AbsoluteSourceSpan, expression: AST) -> Self {
        Self {
            span,
            source_span,
            expression: Box::new(expression),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypeofExpression {
    pub span: ParseSpan,
    pub source_span: AbsoluteSourceSpan,
    pub expression: Box<AST>,
}

impl TypeofExpression {
    pub fn new(span: ParseSpan, source_span: AbsoluteSourceSpan, expression: AST) -> Self {
        Self {
            span,
            source_span,
            expression: Box::new(expression),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct VoidExpression {
    pub span: ParseSpan,
    pub source_span: AbsoluteSourceSpan,
    pub expression: Box<AST>,
}

impl VoidExpression {
    pub fn new(span: ParseSpan, source_span: AbsoluteSourceSpan, expression: AST) -> Self {
        Self {
            span,
            source_span,
            expression: Box::new(expression),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct NonNullAssert {
    pub span: ParseSpan,
    pub source_span: AbsoluteSourceSpan,
    pub expression: Box<AST>,
}

impl NonNullAssert {
    pub fn new(span: ParseSpan, source_span: AbsoluteSourceSpan, expression: AST) -> Self {
        Self {
            span,
            source_span,
            expression: Box::new(expression),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    pub span: ParseSpan,
    pub source_span: AbsoluteSourceSpan,
    pub receiver: Box<AST>,
    pub args: Vec<AST>,
    pub argument_span: AbsoluteSourceSpan,
}

impl Call {
    pub fn new(
        span: ParseSpan,
        source_span: AbsoluteSourceSpan,
        receiver: AST,
        args: Vec<AST>,
        argument_span: AbsoluteSourceSpan,
    ) -> Self {
        Self {
            span,
            source_span,
            receiver: Box::new(receiver),
            args,
            argument_span,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SafeCall {
    pub span: ParseSpan,
    pub source_span: AbsoluteSourceSpan,
    pub receiver: Box<AST>,
    pub args: Vec<AST>,
    pub argument_span: AbsoluteSourceSpan,
}

impl SafeCall {
    pub fn new(
        span: ParseSpan,
        source_span: AbsoluteSourceSpan,
        receiver: AST,
        args: Vec<AST>,
        argument_span: AbsoluteSourceSpan,
    ) -> Self {
        Self {
            span,
            source_span,
            receiver: Box::new(receiver),
            args,
            argument_span,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TaggedTemplateLiteral {
    pub span: ParseSpan,
    pub source_span: AbsoluteSourceSpan,
    pub tag: Box<AST>,
    pub template: Box<TemplateLiteral>,
}

impl TaggedTemplateLiteral {
    pub fn new(
        span: ParseSpan,
        source_span: AbsoluteSourceSpan,
        tag: AST,
        template: TemplateLiteral,
    ) -> Self {
        Self {
            span,
            source_span,
            tag: Box::new(tag),
            template: Box::new(template),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TemplateLiteral {
    pub span: ParseSpan,
    pub source_span: AbsoluteSourceSpan,
    pub elements: Vec<TemplateLiteralElement>,
    pub expressions: Vec<AST>,
}

impl TemplateLiteral {
    pub fn new(
        span: ParseSpan,
        source_span: AbsoluteSourceSpan,
        elements: Vec<TemplateLiteralElement>,
        expressions: Vec<AST>,
    ) -> Self {
        Self {
            span,
            source_span,
            elements,
            expressions,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateLiteralElement {
    pub span: ParseSpan,
    pub source_span: AbsoluteSourceSpan,
    pub text: String,
}

impl TemplateLiteralElement {
    pub fn new(span: ParseSpan, source_span: AbsoluteSourceSpan, text: impl Into<String>) -> Self {
        Self {
            span,
            source_span,
            text: text.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParenthesizedExpression {
    pub span: ParseSpan,
    pub source_span: AbsoluteSourceSpan,
    pub expression: Box<AST>,
}

impl ParenthesizedExpression {
    pub fn new(span: ParseSpan, source_span: AbsoluteSourceSpan, expression: AST) -> Self {
        Self {
            span,
            source_span,
            expression: Box::new(expression),
        }
    }
}

/// Unwraps any parentheses and non-null assertions around the target of a write operation.
pub fn unwrap_write_target(ast: &AST) -> &AST {
    let mut current = ast;
    loop {
        match current {
            AST::ParenthesizedExpression(p) => current = &p.expression,
            AST::NonNullAssert(n) => current = &n.expression,
            _ => return current,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArrowFunctionIdentifierParameter {
    pub name: String,
    pub span: ParseSpan,
    pub source_span: AbsoluteSourceSpan,
}

impl ArrowFunctionIdentifierParameter {
    pub fn new(name: impl Into<String>, span: ParseSpan, source_span: AbsoluteSourceSpan) -> Self {
        Self {
            name: name.into(),
            span,
            source_span,
        }
    }
}

pub type ArrowFunctionParameter = ArrowFunctionIdentifierParameter;

#[derive(Debug, Clone, PartialEq)]
pub struct ArrowFunction {
    pub span: ParseSpan,
    pub source_span: AbsoluteSourceSpan,
    pub parameters: Vec<ArrowFunctionParameter>,
    pub body: Box<AST>,
}

impl ArrowFunction {
    pub fn new(
        span: ParseSpan,
        source_span: AbsoluteSourceSpan,
        parameters: Vec<ArrowFunctionParameter>,
        body: AST,
    ) -> Self {
        Self {
            span,
            source_span,
            parameters,
            body: Box::new(body),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegularExpressionLiteral {
    pub span: ParseSpan,
    pub source_span: AbsoluteSourceSpan,
    pub body: String,
    pub flags: Option<String>,
}

impl RegularExpressionLiteral {
    pub fn new(
        span: ParseSpan,
        source_span: AbsoluteSourceSpan,
        body: impl Into<String>,
        flags: Option<String>,
    ) -> Self {
        Self {
            span,
            source_span,
            body: body.into(),
            flags,
        }
    }
}

/// Root wrapper associating a parsed [`AST`] with its original source string, location, and errors.
/// Compact lazy source location for [`ASTWithSource`], avoiding eager `"{url}@{line}:{col}"`
/// string formatting and heap allocation on every parsed template expression.
#[derive(Debug, Clone)]
pub enum AstLocation {
    Empty,
    Span {
        file: std::sync::Arc<crate::util::ParseSourceFile>,
        line: u32,
        col: u32,
    },
    Custom(Box<str>),
}

impl AstLocation {
    #[inline]
    pub fn from_span(span: &crate::util::ParseSourceSpan) -> Self {
        Self::Span {
            file: std::sync::Arc::clone(&span.start.file),
            line: span.start.line as u32,
            col: span.start.col as u32,
        }
    }

    pub fn to_location_string(&self) -> String {
        match self {
            Self::Empty => String::new(),
            Self::Custom(s) => s.to_string(),
            Self::Span { file, line, col } => format!("{}@{line}:{col}", file.url),
        }
    }
}

impl fmt::Display for AstLocation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => Ok(()),
            Self::Custom(s) => f.write_str(s),
            Self::Span { file, line, col } => write!(f, "{}@{line}:{col}", file.url),
        }
    }
}

impl PartialEq for AstLocation {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Empty, Self::Empty) => true,
            (Self::Custom(a), Self::Custom(b)) => a == b,
            (
                Self::Span {
                    file: fa,
                    line: la,
                    col: ca,
                },
                Self::Span {
                    file: fb,
                    line: lb,
                    col: cb,
                },
            ) => la == lb && ca == cb && (std::sync::Arc::ptr_eq(fa, fb) || fa.url == fb.url),
            _ => self.to_location_string() == other.to_location_string(),
        }
    }
}

impl Eq for AstLocation {}

impl PartialEq<&str> for AstLocation {
    fn eq(&self, other: &&str) -> bool {
        match self {
            Self::Empty => other.is_empty(),
            Self::Custom(s) => &**s == *other,
            Self::Span { .. } => self.to_location_string() == *other,
        }
    }
}

impl PartialEq<str> for AstLocation {
    fn eq(&self, other: &str) -> bool {
        self == &other
    }
}

impl PartialEq<String> for AstLocation {
    fn eq(&self, other: &String) -> bool {
        self == &other.as_str()
    }
}

impl From<&str> for AstLocation {
    #[inline]
    fn from(s: &str) -> Self {
        if s.is_empty() {
            Self::Empty
        } else {
            Self::Custom(s.into())
        }
    }
}

impl From<String> for AstLocation {
    #[inline]
    fn from(s: String) -> Self {
        if s.is_empty() {
            Self::Empty
        } else {
            Self::Custom(s.into_boxed_str())
        }
    }
}

impl<'a> From<&'a crate::util::ParseSourceSpan> for AstLocation {
    #[inline]
    fn from(span: &'a crate::util::ParseSourceSpan) -> Self {
        Self::from_span(span)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ASTWithSource {
    pub span: ParseSpan,
    pub source_span: AbsoluteSourceSpan,
    pub ast: AST,
    pub source: Option<String>,
    pub location: AstLocation,
    pub errors: Vec<ParseError>,
}

impl ASTWithSource {
    pub fn new(
        ast: AST,
        source: Option<String>,
        location: impl Into<AstLocation>,
        absolute_offset: usize,
        errors: Vec<ParseError>,
    ) -> Self {
        let len = source.as_deref().map_or(0, str::len);
        Self {
            span: ParseSpan::new(0, len),
            source_span: AbsoluteSourceSpan::new(absolute_offset, absolute_offset + len),
            ast,
            source,
            location: location.into(),
            errors,
        }
    }

    #[inline]
    pub fn from_span(
        ast: AST,
        source: Option<String>,
        parse_source_span: &crate::util::ParseSourceSpan,
        absolute_offset: usize,
        errors: Vec<ParseError>,
    ) -> Self {
        let len = source.as_deref().map_or(0, str::len);
        Self {
            span: ParseSpan::new(0, len),
            source_span: AbsoluteSourceSpan::new(absolute_offset, absolute_offset + len),
            ast,
            source,
            location: AstLocation::from_span(parse_source_span),
            errors,
        }
    }

    pub fn visit<V: AstVisitor + ?Sized>(&self, visitor: &mut V) -> V::Result {
        visitor.visit_ast_with_source(self)
    }
}

impl AsRef<AST> for ASTWithSource {
    fn as_ref(&self) -> &AST {
        &self.ast
    }
}

impl fmt::Display for ASTWithSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let src = self.source.as_deref().unwrap_or("null");
        write!(f, "{src} in {}", self.location)
    }
}

// ============================================================================
// Template Microsyntax Bindings
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateBindingIdentifier {
    pub source: String,
    pub span: AbsoluteSourceSpan,
}

impl TemplateBindingIdentifier {
    pub fn new(source: impl Into<String>, span: AbsoluteSourceSpan) -> Self {
        Self {
            source: source.into(),
            span,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariableBinding {
    pub source_span: AbsoluteSourceSpan,
    pub key: TemplateBindingIdentifier,
    pub value: Option<TemplateBindingIdentifier>,
}

impl VariableBinding {
    pub fn new(
        source_span: AbsoluteSourceSpan,
        key: TemplateBindingIdentifier,
        value: Option<TemplateBindingIdentifier>,
    ) -> Self {
        Self {
            source_span,
            key,
            value,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExpressionBinding {
    pub source_span: AbsoluteSourceSpan,
    pub key: TemplateBindingIdentifier,
    pub value: Option<ASTWithSource>,
}

impl ExpressionBinding {
    pub fn new(
        source_span: AbsoluteSourceSpan,
        key: TemplateBindingIdentifier,
        value: Option<ASTWithSource>,
    ) -> Self {
        Self {
            source_span,
            key,
            value,
        }
    }
}

/// Key-value pair in an Angular structural directive microsyntax expression (e.g. `*ngFor`).
#[derive(Debug, Clone, PartialEq)]
pub enum TemplateBinding {
    Variable(VariableBinding),
    Expression(ExpressionBinding),
}

impl TemplateBinding {
    pub const fn source_span(&self) -> AbsoluteSourceSpan {
        match self {
            Self::Variable(b) => b.source_span,
            Self::Expression(b) => b.source_span,
        }
    }

    pub const fn key(&self) -> &TemplateBindingIdentifier {
        match self {
            Self::Variable(b) => &b.key,
            Self::Expression(b) => &b.key,
        }
    }

    pub const fn as_variable(&self) -> Option<&VariableBinding> {
        match self {
            Self::Variable(b) => Some(b),
            Self::Expression(_) => None,
        }
    }

    pub const fn as_expression(&self) -> Option<&ExpressionBinding> {
        match self {
            Self::Variable(_) => None,
            Self::Expression(b) => Some(b),
        }
    }
}

// ============================================================================
// Visitors & Transformers
// ============================================================================

/// Visitor trait over [`AST`] nodes.
pub trait AstVisitor {
    type Result;

    fn visit(&mut self, ast: &AST) -> Self::Result {
        ast.visit(self)
    }

    fn visit_empty_expr(&mut self, ast: &EmptyExpr) -> Self::Result;
    fn visit_implicit_receiver(&mut self, ast: &ImplicitReceiver) -> Self::Result;
    fn visit_this_receiver(&mut self, ast: &ThisReceiver) -> Self::Result;
    fn visit_chain(&mut self, ast: &Chain) -> Self::Result;
    fn visit_conditional(&mut self, ast: &Conditional) -> Self::Result;
    fn visit_property_read(&mut self, ast: &PropertyRead) -> Self::Result;
    fn visit_safe_property_read(&mut self, ast: &SafePropertyRead) -> Self::Result;
    fn visit_keyed_read(&mut self, ast: &KeyedRead) -> Self::Result;
    fn visit_safe_keyed_read(&mut self, ast: &SafeKeyedRead) -> Self::Result;
    fn visit_pipe(&mut self, ast: &BindingPipe) -> Self::Result;
    fn visit_literal_primitive(&mut self, ast: &LiteralPrimitive) -> Self::Result;
    fn visit_literal_array(&mut self, ast: &LiteralArray) -> Self::Result;
    fn visit_literal_map(&mut self, ast: &LiteralMap) -> Self::Result;
    fn visit_interpolation(&mut self, ast: &Interpolation) -> Self::Result;
    fn visit_binary(&mut self, ast: &Binary) -> Self::Result;
    fn visit_unary(&mut self, ast: &Unary) -> Self::Result;
    fn visit_prefix_not(&mut self, ast: &PrefixNot) -> Self::Result;
    fn visit_typeof_expression(&mut self, ast: &TypeofExpression) -> Self::Result;
    fn visit_void_expression(&mut self, ast: &VoidExpression) -> Self::Result;
    fn visit_non_null_assert(&mut self, ast: &NonNullAssert) -> Self::Result;
    fn visit_call(&mut self, ast: &Call) -> Self::Result;
    fn visit_safe_call(&mut self, ast: &SafeCall) -> Self::Result;
    fn visit_template_literal(&mut self, ast: &TemplateLiteral) -> Self::Result;
    fn visit_template_literal_element(&mut self, ast: &TemplateLiteralElement) -> Self::Result;
    fn visit_tagged_template_literal(&mut self, ast: &TaggedTemplateLiteral) -> Self::Result;
    fn visit_parenthesized_expression(&mut self, ast: &ParenthesizedExpression) -> Self::Result;
    fn visit_arrow_function(&mut self, ast: &ArrowFunction) -> Self::Result;
    fn visit_regular_expression_literal(&mut self, ast: &RegularExpressionLiteral) -> Self::Result;
    fn visit_spread_element(&mut self, ast: &SpreadElement) -> Self::Result;

    fn visit_ast_with_source(&mut self, ast: &ASTWithSource) -> Self::Result {
        self.visit(&ast.ast)
    }
}

/// Recursive visitor trait with default child-traversal implementations for every [`AST`] node.
pub trait RecursiveAstVisitor {
    fn visit(&mut self, ast: &AST) {
        walk_ast_dispatch(self, ast);
    }

    fn visit_all(&mut self, asts: &[AST]) {
        for ast in asts {
            self.visit(ast);
        }
    }

    fn visit_unary(&mut self, ast: &Unary) {
        self.visit(&ast.expr);
    }

    fn visit_binary(&mut self, ast: &Binary) {
        self.visit(&ast.left);
        self.visit(&ast.right);
    }

    fn visit_chain(&mut self, ast: &Chain) {
        self.visit_all(&ast.expressions);
    }

    fn visit_conditional(&mut self, ast: &Conditional) {
        self.visit(&ast.condition);
        self.visit(&ast.true_exp);
        self.visit(&ast.false_exp);
    }

    fn visit_pipe(&mut self, ast: &BindingPipe) {
        self.visit(&ast.exp);
        self.visit_all(&ast.args);
    }

    fn visit_implicit_receiver(&mut self, _ast: &ImplicitReceiver) {}

    fn visit_this_receiver(&mut self, _ast: &ThisReceiver) {}

    fn visit_interpolation(&mut self, ast: &Interpolation) {
        self.visit_all(&ast.expressions);
    }

    fn visit_keyed_read(&mut self, ast: &KeyedRead) {
        self.visit(&ast.receiver);
        self.visit(&ast.key);
    }

    fn visit_literal_array(&mut self, ast: &LiteralArray) {
        self.visit_all(&ast.expressions);
    }

    fn visit_literal_map(&mut self, ast: &LiteralMap) {
        self.visit_all(&ast.values);
    }

    fn visit_literal_primitive(&mut self, _ast: &LiteralPrimitive) {}

    fn visit_prefix_not(&mut self, ast: &PrefixNot) {
        self.visit(&ast.expression);
    }

    fn visit_typeof_expression(&mut self, ast: &TypeofExpression) {
        self.visit(&ast.expression);
    }

    fn visit_void_expression(&mut self, ast: &VoidExpression) {
        self.visit(&ast.expression);
    }

    fn visit_non_null_assert(&mut self, ast: &NonNullAssert) {
        self.visit(&ast.expression);
    }

    fn visit_property_read(&mut self, ast: &PropertyRead) {
        self.visit(&ast.receiver);
    }

    fn visit_safe_property_read(&mut self, ast: &SafePropertyRead) {
        self.visit(&ast.receiver);
    }

    fn visit_safe_keyed_read(&mut self, ast: &SafeKeyedRead) {
        self.visit(&ast.receiver);
        self.visit(&ast.key);
    }

    fn visit_call(&mut self, ast: &Call) {
        self.visit(&ast.receiver);
        self.visit_all(&ast.args);
    }

    fn visit_safe_call(&mut self, ast: &SafeCall) {
        self.visit(&ast.receiver);
        self.visit_all(&ast.args);
    }

    fn visit_template_literal(&mut self, ast: &TemplateLiteral) {
        for (i, elem) in ast.elements.iter().enumerate() {
            let elem_ast = AST::TemplateLiteralElement(elem.clone());
            self.visit(&elem_ast);
            if let Some(expr) = ast.expressions.get(i) {
                self.visit(expr);
            }
        }
    }

    fn visit_template_literal_element(&mut self, _ast: &TemplateLiteralElement) {}

    fn visit_tagged_template_literal(&mut self, ast: &TaggedTemplateLiteral) {
        self.visit(&ast.tag);
        let tpl = AST::TemplateLiteral((*ast.template).clone());
        self.visit(&tpl);
    }

    fn visit_parenthesized_expression(&mut self, ast: &ParenthesizedExpression) {
        self.visit(&ast.expression);
    }

    fn visit_arrow_function(&mut self, ast: &ArrowFunction) {
        self.visit(&ast.body);
    }

    fn visit_regular_expression_literal(&mut self, _ast: &RegularExpressionLiteral) {}

    fn visit_spread_element(&mut self, ast: &SpreadElement) {
        self.visit(&ast.expression);
    }

    fn visit_empty_expr(&mut self, _ast: &EmptyExpr) {}

    fn visit_ast_with_source(&mut self, ast: &ASTWithSource) {
        self.visit(&ast.ast);
    }
}

/// Dispatches `ast` to the specific `visit_*` method on a [`RecursiveAstVisitor`].
pub fn walk_ast_dispatch<V: RecursiveAstVisitor + ?Sized>(visitor: &mut V, ast: &AST) {
    match ast {
        AST::EmptyExpr(n) => visitor.visit_empty_expr(n),
        AST::ImplicitReceiver(n) => visitor.visit_implicit_receiver(n),
        AST::ThisReceiver(n) => visitor.visit_this_receiver(n),
        AST::Chain(n) => visitor.visit_chain(n),
        AST::Conditional(n) => visitor.visit_conditional(n),
        AST::PropertyRead(n) => visitor.visit_property_read(n),
        AST::SafePropertyRead(n) => visitor.visit_safe_property_read(n),
        AST::KeyedRead(n) => visitor.visit_keyed_read(n),
        AST::SafeKeyedRead(n) => visitor.visit_safe_keyed_read(n),
        AST::BindingPipe(n) => visitor.visit_pipe(n),
        AST::LiteralPrimitive(n) => visitor.visit_literal_primitive(n),
        AST::LiteralArray(n) => visitor.visit_literal_array(n),
        AST::SpreadElement(n) => visitor.visit_spread_element(n),
        AST::LiteralMap(n) => visitor.visit_literal_map(n),
        AST::Interpolation(n) => visitor.visit_interpolation(n),
        AST::Binary(n) => visitor.visit_binary(n),
        AST::Unary(n) => visitor.visit_unary(n),
        AST::PrefixNot(n) => visitor.visit_prefix_not(n),
        AST::TypeofExpression(n) => visitor.visit_typeof_expression(n),
        AST::VoidExpression(n) => visitor.visit_void_expression(n),
        AST::NonNullAssert(n) => visitor.visit_non_null_assert(n),
        AST::Call(n) => visitor.visit_call(n),
        AST::SafeCall(n) => visitor.visit_safe_call(n),
        AST::TaggedTemplateLiteral(n) => visitor.visit_tagged_template_literal(n),
        AST::TemplateLiteral(n) => visitor.visit_template_literal(n),
        AST::TemplateLiteralElement(n) => visitor.visit_template_literal_element(n),
        AST::ParenthesizedExpression(n) => visitor.visit_parenthesized_expression(n),
        AST::ArrowFunction(n) => visitor.visit_arrow_function(n),
        AST::RegularExpressionLiteral(n) => visitor.visit_regular_expression_literal(n),
    }
}

/// Walks the children of `ast` using `visitor` (equivalent to `super.visit*(ast)` in TypeScript).
pub fn walk_ast<V: RecursiveAstVisitor + ?Sized>(visitor: &mut V, ast: &AST) {
    match ast {
        AST::EmptyExpr(_)
        | AST::ImplicitReceiver(_)
        | AST::ThisReceiver(_)
        | AST::LiteralPrimitive(_)
        | AST::TemplateLiteralElement(_)
        | AST::RegularExpressionLiteral(_) => {}
        AST::Unary(n) => visitor.visit(&n.expr),
        AST::Binary(n) => {
            visitor.visit(&n.left);
            visitor.visit(&n.right);
        }
        AST::Chain(n) => visitor.visit_all(&n.expressions),
        AST::Conditional(n) => {
            visitor.visit(&n.condition);
            visitor.visit(&n.true_exp);
            visitor.visit(&n.false_exp);
        }
        AST::BindingPipe(n) => {
            visitor.visit(&n.exp);
            visitor.visit_all(&n.args);
        }
        AST::Interpolation(n) => visitor.visit_all(&n.expressions),
        AST::KeyedRead(n) => {
            visitor.visit(&n.receiver);
            visitor.visit(&n.key);
        }
        AST::SafeKeyedRead(n) => {
            visitor.visit(&n.receiver);
            visitor.visit(&n.key);
        }
        AST::LiteralArray(n) => visitor.visit_all(&n.expressions),
        AST::LiteralMap(n) => visitor.visit_all(&n.values),
        AST::PrefixNot(n) => visitor.visit(&n.expression),
        AST::TypeofExpression(n) => visitor.visit(&n.expression),
        AST::VoidExpression(n) => visitor.visit(&n.expression),
        AST::NonNullAssert(n) => visitor.visit(&n.expression),
        AST::PropertyRead(n) => visitor.visit(&n.receiver),
        AST::SafePropertyRead(n) => visitor.visit(&n.receiver),
        AST::Call(n) => {
            visitor.visit(&n.receiver);
            visitor.visit_all(&n.args);
        }
        AST::SafeCall(n) => {
            visitor.visit(&n.receiver);
            visitor.visit_all(&n.args);
        }
        AST::TemplateLiteral(n) => {
            for (i, elem) in n.elements.iter().enumerate() {
                let elem_ast = AST::TemplateLiteralElement(elem.clone());
                visitor.visit(&elem_ast);
                if let Some(expr) = n.expressions.get(i) {
                    visitor.visit(expr);
                }
            }
        }
        AST::TaggedTemplateLiteral(n) => {
            visitor.visit(&n.tag);
            let tpl = AST::TemplateLiteral((*n.template).clone());
            visitor.visit(&tpl);
        }
        AST::ParenthesizedExpression(n) => visitor.visit(&n.expression),
        AST::ArrowFunction(n) => visitor.visit(&n.body),
        AST::SpreadElement(n) => visitor.visit(&n.expression),
    }
}

/// AST rewriter trait with default recursive cloning/transformation for every [`AST`] variant.
pub trait AstTransformer {
    fn transform(&mut self, ast: &AST) -> AST {
        match ast {
            AST::EmptyExpr(n) => self.visit_empty_expr(n),
            AST::ImplicitReceiver(n) => self.visit_implicit_receiver(n),
            AST::ThisReceiver(n) => self.visit_this_receiver(n),
            AST::Chain(n) => self.visit_chain(n),
            AST::Conditional(n) => self.visit_conditional(n),
            AST::PropertyRead(n) => self.visit_property_read(n),
            AST::SafePropertyRead(n) => self.visit_safe_property_read(n),
            AST::KeyedRead(n) => self.visit_keyed_read(n),
            AST::SafeKeyedRead(n) => self.visit_safe_keyed_read(n),
            AST::BindingPipe(n) => self.visit_pipe(n),
            AST::LiteralPrimitive(n) => self.visit_literal_primitive(n),
            AST::LiteralArray(n) => self.visit_literal_array(n),
            AST::SpreadElement(n) => self.visit_spread_element(n),
            AST::LiteralMap(n) => self.visit_literal_map(n),
            AST::Interpolation(n) => self.visit_interpolation(n),
            AST::Binary(n) => self.visit_binary(n),
            AST::Unary(n) => self.visit_unary(n),
            AST::PrefixNot(n) => self.visit_prefix_not(n),
            AST::TypeofExpression(n) => self.visit_typeof_expression(n),
            AST::VoidExpression(n) => self.visit_void_expression(n),
            AST::NonNullAssert(n) => self.visit_non_null_assert(n),
            AST::Call(n) => self.visit_call(n),
            AST::SafeCall(n) => self.visit_safe_call(n),
            AST::TaggedTemplateLiteral(n) => self.visit_tagged_template_literal(n),
            AST::TemplateLiteral(n) => self.visit_template_literal(n),
            AST::TemplateLiteralElement(n) => self.visit_template_literal_element(n),
            AST::ParenthesizedExpression(n) => self.visit_parenthesized_expression(n),
            AST::ArrowFunction(n) => self.visit_arrow_function(n),
            AST::RegularExpressionLiteral(n) => self.visit_regular_expression_literal(n),
        }
    }

    fn visit_all(&mut self, asts: &[AST]) -> Vec<AST> {
        asts.iter().map(|ast| self.transform(ast)).collect()
    }

    fn visit_empty_expr(&mut self, ast: &EmptyExpr) -> AST {
        AST::EmptyExpr(ast.clone())
    }

    fn visit_implicit_receiver(&mut self, ast: &ImplicitReceiver) -> AST {
        AST::ImplicitReceiver(ast.clone())
    }

    fn visit_this_receiver(&mut self, ast: &ThisReceiver) -> AST {
        AST::ThisReceiver(ast.clone())
    }

    fn visit_chain(&mut self, ast: &Chain) -> AST {
        AST::Chain(Chain::new(
            ast.span,
            ast.source_span,
            self.visit_all(&ast.expressions),
        ))
    }

    fn visit_conditional(&mut self, ast: &Conditional) -> AST {
        AST::Conditional(Conditional::new(
            ast.span,
            ast.source_span,
            self.transform(&ast.condition),
            self.transform(&ast.true_exp),
            self.transform(&ast.false_exp),
        ))
    }

    fn visit_property_read(&mut self, ast: &PropertyRead) -> AST {
        AST::PropertyRead(PropertyRead::new(
            ast.span,
            ast.source_span,
            ast.name_span,
            self.transform(&ast.receiver),
            ast.name.clone(),
        ))
    }

    fn visit_safe_property_read(&mut self, ast: &SafePropertyRead) -> AST {
        AST::SafePropertyRead(SafePropertyRead::new(
            ast.span,
            ast.source_span,
            ast.name_span,
            self.transform(&ast.receiver),
            ast.name.clone(),
        ))
    }

    fn visit_keyed_read(&mut self, ast: &KeyedRead) -> AST {
        AST::KeyedRead(KeyedRead::new(
            ast.span,
            ast.source_span,
            self.transform(&ast.receiver),
            self.transform(&ast.key),
        ))
    }

    fn visit_safe_keyed_read(&mut self, ast: &SafeKeyedRead) -> AST {
        AST::SafeKeyedRead(SafeKeyedRead::new(
            ast.span,
            ast.source_span,
            self.transform(&ast.receiver),
            self.transform(&ast.key),
        ))
    }

    fn visit_pipe(&mut self, ast: &BindingPipe) -> AST {
        AST::BindingPipe(BindingPipe::with_type(
            ast.span,
            ast.source_span,
            self.transform(&ast.exp),
            ast.name.clone(),
            self.visit_all(&ast.args),
            ast.name_span,
            ast.pipe_type,
        ))
    }

    fn visit_literal_primitive(&mut self, ast: &LiteralPrimitive) -> AST {
        AST::LiteralPrimitive(ast.clone())
    }

    fn visit_literal_array(&mut self, ast: &LiteralArray) -> AST {
        AST::LiteralArray(LiteralArray::new(
            ast.span,
            ast.source_span,
            self.visit_all(&ast.expressions),
        ))
    }

    fn visit_spread_element(&mut self, ast: &SpreadElement) -> AST {
        AST::SpreadElement(SpreadElement::new(
            ast.span,
            ast.source_span,
            self.transform(&ast.expression),
        ))
    }

    fn visit_literal_map(&mut self, ast: &LiteralMap) -> AST {
        AST::LiteralMap(LiteralMap::new(
            ast.span,
            ast.source_span,
            ast.keys.clone(),
            self.visit_all(&ast.values),
        ))
    }

    fn visit_interpolation(&mut self, ast: &Interpolation) -> AST {
        AST::Interpolation(Interpolation::new(
            ast.span,
            ast.source_span,
            ast.strings.clone(),
            self.visit_all(&ast.expressions),
        ))
    }

    fn visit_binary(&mut self, ast: &Binary) -> AST {
        AST::Binary(Binary::new(
            ast.span,
            ast.source_span,
            ast.operation.clone(),
            self.transform(&ast.left),
            self.transform(&ast.right),
        ))
    }

    fn visit_unary(&mut self, ast: &Unary) -> AST {
        AST::Unary(Unary {
            span: ast.span,
            source_span: ast.source_span,
            operator: ast.operator.clone(),
            expr: Box::new(self.transform(&ast.expr)),
            is_prefix: ast.is_prefix,
        })
    }

    fn visit_prefix_not(&mut self, ast: &PrefixNot) -> AST {
        AST::PrefixNot(PrefixNot::new(
            ast.span,
            ast.source_span,
            self.transform(&ast.expression),
        ))
    }

    fn visit_typeof_expression(&mut self, ast: &TypeofExpression) -> AST {
        AST::TypeofExpression(TypeofExpression::new(
            ast.span,
            ast.source_span,
            self.transform(&ast.expression),
        ))
    }

    fn visit_void_expression(&mut self, ast: &VoidExpression) -> AST {
        AST::VoidExpression(VoidExpression::new(
            ast.span,
            ast.source_span,
            self.transform(&ast.expression),
        ))
    }

    fn visit_non_null_assert(&mut self, ast: &NonNullAssert) -> AST {
        AST::NonNullAssert(NonNullAssert::new(
            ast.span,
            ast.source_span,
            self.transform(&ast.expression),
        ))
    }

    fn visit_call(&mut self, ast: &Call) -> AST {
        AST::Call(Call::new(
            ast.span,
            ast.source_span,
            self.transform(&ast.receiver),
            self.visit_all(&ast.args),
            ast.argument_span,
        ))
    }

    fn visit_safe_call(&mut self, ast: &SafeCall) -> AST {
        AST::SafeCall(SafeCall::new(
            ast.span,
            ast.source_span,
            self.transform(&ast.receiver),
            self.visit_all(&ast.args),
            ast.argument_span,
        ))
    }

    fn visit_template_literal(&mut self, ast: &TemplateLiteral) -> AST {
        AST::TemplateLiteral(TemplateLiteral::new(
            ast.span,
            ast.source_span,
            ast.elements.clone(),
            self.visit_all(&ast.expressions),
        ))
    }

    fn visit_template_literal_element(&mut self, ast: &TemplateLiteralElement) -> AST {
        AST::TemplateLiteralElement(ast.clone())
    }

    fn visit_tagged_template_literal(&mut self, ast: &TaggedTemplateLiteral) -> AST {
        let tpl = match self.visit_template_literal(&ast.template) {
            AST::TemplateLiteral(t) => t,
            _ => (*ast.template).clone(),
        };
        AST::TaggedTemplateLiteral(TaggedTemplateLiteral::new(
            ast.span,
            ast.source_span,
            self.transform(&ast.tag),
            tpl,
        ))
    }

    fn visit_parenthesized_expression(&mut self, ast: &ParenthesizedExpression) -> AST {
        AST::ParenthesizedExpression(ParenthesizedExpression::new(
            ast.span,
            ast.source_span,
            self.transform(&ast.expression),
        ))
    }

    fn visit_arrow_function(&mut self, ast: &ArrowFunction) -> AST {
        AST::ArrowFunction(ArrowFunction::new(
            ast.span,
            ast.source_span,
            ast.parameters.clone(),
            self.transform(&ast.body),
        ))
    }

    fn visit_regular_expression_literal(&mut self, ast: &RegularExpressionLiteral) -> AST {
        AST::RegularExpressionLiteral(ast.clone())
    }
}

// ============================================================================
// Parsed Element / Directive Bindings
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ParsedPropertyType {
    #[default]
    Default,
    LiteralAttr,
    LegacyAnimation,
    TwoWay,
    Animation,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParsedProperty {
    pub name: String,
    pub expression: ASTWithSource,
    pub property_type: ParsedPropertyType,
    pub source_span: ParseSourceSpan,
    pub key_span: ParseSourceSpan,
    pub value_span: Option<ParseSourceSpan>,
    pub is_literal: bool,
    pub is_legacy_animation: bool,
    pub is_animation: bool,
}

impl ParsedProperty {
    pub fn new(
        name: impl Into<String>,
        expression: ASTWithSource,
        property_type: ParsedPropertyType,
        source_span: ParseSourceSpan,
        key_span: ParseSourceSpan,
        value_span: Option<ParseSourceSpan>,
    ) -> Self {
        Self {
            name: name.into(),
            expression,
            property_type,
            source_span,
            key_span,
            value_span,
            is_literal: property_type == ParsedPropertyType::LiteralAttr,
            is_legacy_animation: property_type == ParsedPropertyType::LegacyAnimation,
            is_animation: property_type == ParsedPropertyType::Animation,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ParsedEventType {
    /// DOM or Directive event.
    #[default]
    Regular,
    /// Legacy animation specific event.
    LegacyAnimation,
    /// Event side of a two-way binding (e.g. `[(property)]="expression"`).
    TwoWay,
    /// Animation specific event.
    Animation,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParsedEvent {
    pub name: String,
    pub target_or_phase: Option<String>,
    pub event_type: ParsedEventType,
    pub handler: ASTWithSource,
    pub source_span: ParseSourceSpan,
    pub handler_span: ParseSourceSpan,
    pub key_span: ParseSourceSpan,
}

impl ParsedEvent {
    pub fn new(
        name: impl Into<String>,
        target_or_phase: Option<String>,
        event_type: ParsedEventType,
        handler: ASTWithSource,
        source_span: ParseSourceSpan,
        handler_span: ParseSourceSpan,
        key_span: ParseSourceSpan,
    ) -> Self {
        Self {
            name: name.into(),
            target_or_phase,
            event_type,
            handler,
            source_span,
            handler_span,
            key_span,
        }
    }
}

/// Variable declaration in a microsyntax or template reference expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedVariable {
    pub name: String,
    pub value: String,
    pub source_span: ParseSourceSpan,
    pub key_span: ParseSourceSpan,
    pub value_span: Option<ParseSourceSpan>,
}

impl ParsedVariable {
    pub fn new(
        name: impl Into<String>,
        value: impl Into<String>,
        source_span: ParseSourceSpan,
        key_span: ParseSourceSpan,
        value_span: Option<ParseSourceSpan>,
    ) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
            source_span,
            key_span,
            value_span,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum BindingType {
    /// Regular binding to a property (e.g. `[property]="expression"`).
    #[default]
    Property,
    /// Binding to an element attribute (e.g. `[attr.name]="expression"`).
    Attribute,
    /// Binding to a CSS class (e.g. `[class.name]="condition"`).
    Class,
    /// Binding to a style rule (e.g. `[style.rule]="expression"`).
    Style,
    /// Binding to a legacy animation reference (e.g. `[@key]="expression"`).
    LegacyAnimation,
    /// Property side of a two-way binding (e.g. `[(property)]="expression"`).
    TwoWay,
    /// Binding to an animation CSS class or function (e.g. `[animate.leave]="expression"`).
    Animation,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BoundElementProperty {
    pub name: String,
    pub binding_type: BindingType,
    pub security_context: SecurityContext,
    pub value: ASTWithSource,
    pub unit: Option<String>,
    pub source_span: ParseSourceSpan,
    pub key_span: Option<ParseSourceSpan>,
    pub value_span: Option<ParseSourceSpan>,
}

impl BoundElementProperty {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        name: impl Into<String>,
        binding_type: BindingType,
        security_context: SecurityContext,
        value: ASTWithSource,
        unit: Option<String>,
        source_span: ParseSourceSpan,
        key_span: Option<ParseSourceSpan>,
        value_span: Option<ParseSourceSpan>,
    ) -> Self {
        Self {
            name: name.into(),
            binding_type,
            security_context,
            value,
            unit,
            source_span,
            key_span,
            value_span,
        }
    }
}
