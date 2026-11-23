//! Port of `@angular/compiler/src/template/pipeline/src/conversion.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/conversion.ts`

use crate::output::output_ast as o;

use super::super::ir;

/// Mapping table of expression AST binary operator strings to Output AST [`o::BinaryOperator`]s.
pub const BINARY_OPERATORS: &[(&str, o::BinaryOperator)] = &[
    ("&&", o::BinaryOperator::And),
    (">", o::BinaryOperator::Bigger),
    (">=", o::BinaryOperator::BiggerEquals),
    ("|", o::BinaryOperator::BitwiseOr),
    ("&", o::BinaryOperator::BitwiseAnd),
    ("/", o::BinaryOperator::Divide),
    ("=", o::BinaryOperator::Assign),
    ("==", o::BinaryOperator::Equals),
    ("===", o::BinaryOperator::Identical),
    ("<", o::BinaryOperator::Lower),
    ("<=", o::BinaryOperator::LowerEquals),
    ("-", o::BinaryOperator::Minus),
    ("%", o::BinaryOperator::Modulo),
    ("**", o::BinaryOperator::Exponentiation),
    ("*", o::BinaryOperator::Multiply),
    ("!=", o::BinaryOperator::NotEquals),
    ("!==", o::BinaryOperator::NotIdentical),
    ("??", o::BinaryOperator::NullishCoalesce),
    ("||", o::BinaryOperator::Or),
    ("+", o::BinaryOperator::Plus),
    ("in", o::BinaryOperator::In),
    ("instanceof", o::BinaryOperator::InstanceOf),
    ("+=", o::BinaryOperator::AdditionAssignment),
    ("-=", o::BinaryOperator::SubtractionAssignment),
    ("*=", o::BinaryOperator::MultiplicationAssignment),
    ("/=", o::BinaryOperator::DivisionAssignment),
    ("%=", o::BinaryOperator::RemainderAssignment),
    ("**=", o::BinaryOperator::ExponentiationAssignment),
    ("&&=", o::BinaryOperator::AndAssignment),
    ("||=", o::BinaryOperator::OrAssignment),
    ("??=", o::BinaryOperator::NullishCoalesceAssignment),
];

/// Looks up an [`o::BinaryOperator`] by its operator token string.
pub fn binary_operator_for_str(op: &str) -> Option<o::BinaryOperator> {
    match op {
        "&&" => Some(o::BinaryOperator::And),
        ">" => Some(o::BinaryOperator::Bigger),
        ">=" => Some(o::BinaryOperator::BiggerEquals),
        "|" => Some(o::BinaryOperator::BitwiseOr),
        "&" => Some(o::BinaryOperator::BitwiseAnd),
        "/" => Some(o::BinaryOperator::Divide),
        "=" => Some(o::BinaryOperator::Assign),
        "==" => Some(o::BinaryOperator::Equals),
        "===" => Some(o::BinaryOperator::Identical),
        "<" => Some(o::BinaryOperator::Lower),
        "<=" => Some(o::BinaryOperator::LowerEquals),
        "-" => Some(o::BinaryOperator::Minus),
        "%" => Some(o::BinaryOperator::Modulo),
        "**" => Some(o::BinaryOperator::Exponentiation),
        "*" => Some(o::BinaryOperator::Multiply),
        "!=" => Some(o::BinaryOperator::NotEquals),
        "!==" => Some(o::BinaryOperator::NotIdentical),
        "??" => Some(o::BinaryOperator::NullishCoalesce),
        "||" => Some(o::BinaryOperator::Or),
        "+" => Some(o::BinaryOperator::Plus),
        "in" => Some(o::BinaryOperator::In),
        "instanceof" => Some(o::BinaryOperator::InstanceOf),
        "+=" => Some(o::BinaryOperator::AdditionAssignment),
        "-=" => Some(o::BinaryOperator::SubtractionAssignment),
        "*=" => Some(o::BinaryOperator::MultiplicationAssignment),
        "/=" => Some(o::BinaryOperator::DivisionAssignment),
        "%=" => Some(o::BinaryOperator::RemainderAssignment),
        "**=" => Some(o::BinaryOperator::ExponentiationAssignment),
        "&&=" => Some(o::BinaryOperator::AndAssignment),
        "||=" => Some(o::BinaryOperator::OrAssignment),
        "??=" => Some(o::BinaryOperator::NullishCoalesceAssignment),
        _ => None,
    }
}

/// Mapping table of expression AST unary operator strings to Output AST [`o::UnaryOperator`]s.
pub const UNARY_OPERATORS: &[(&str, o::UnaryOperator)] = &[
    ("+", o::UnaryOperator::Plus),
    ("-", o::UnaryOperator::Minus),
    ("++", o::UnaryOperator::Increment),
    ("--", o::UnaryOperator::Decrement),
];

/// Looks up an [`o::UnaryOperator`] by its operator token string.
pub fn unary_operator_for_str(op: &str) -> Option<o::UnaryOperator> {
    match op {
        "+" => Some(o::UnaryOperator::Plus),
        "-" => Some(o::UnaryOperator::Minus),
        "++" => Some(o::UnaryOperator::Increment),
        "--" => Some(o::UnaryOperator::Decrement),
        _ => None,
    }
}

/// Maps a namespace prefix key (`"svg"`, `"math"`, or `None`) to [`ir::Namespace`].
pub fn namespace_for_key(namespace_prefix_key: Option<&str>) -> ir::Namespace {
    match namespace_prefix_key {
        Some("svg") => ir::Namespace::SVG,
        Some("math") => ir::Namespace::Math,
        _ => ir::Namespace::HTML,
    }
}

/// Maps an [`ir::Namespace`] back to its prefix key (`Some("svg")`, `Some("math")`, or `None`).
pub const fn key_for_namespace(namespace: ir::Namespace) -> Option<&'static str> {
    match namespace {
        ir::Namespace::HTML => None,
        ir::Namespace::SVG => Some("svg"),
        ir::Namespace::Math => Some("math"),
    }
}

/// Formats `stripped_tag` with `:ns:tag` prefix if `namespace` is non-HTML.
pub fn prefix_with_namespace(stripped_tag: &str, namespace: ir::Namespace) -> String {
    match key_for_namespace(namespace) {
        None => stripped_tag.to_string(),
        Some(ns) => format!(":{ns}:{stripped_tag}"),
    }
}

/// Recursive literal value (`string | number | boolean | null | Array<LiteralType>`).
#[derive(Debug, Clone, PartialEq)]
pub enum LiteralType {
    String(String),
    Number(f64),
    Int(i64),
    Bool(bool),
    Null,
    Array(Vec<LiteralType>),
}

impl From<&str> for LiteralType {
    fn from(s: &str) -> Self {
        Self::String(s.to_string())
    }
}

impl From<String> for LiteralType {
    fn from(s: String) -> Self {
        Self::String(s)
    }
}

impl From<f64> for LiteralType {
    fn from(n: f64) -> Self {
        Self::Number(n)
    }
}

impl From<i64> for LiteralType {
    fn from(n: i64) -> Self {
        Self::Int(n)
    }
}

impl From<bool> for LiteralType {
    fn from(b: bool) -> Self {
        Self::Bool(b)
    }
}

/// Converts a [`LiteralType`] into an Output AST literal or array literal [`o::Expression`].
pub fn literal_or_array_literal(value: LiteralType) -> o::Expression {
    match value {
        LiteralType::String(s) => o::literal(s),
        LiteralType::Number(n) => o::literal(n),
        LiteralType::Int(i) => o::literal(i),
        LiteralType::Bool(b) => o::literal(b),
        LiteralType::Null => o::literal(o::LiteralValue::Null),
        LiteralType::Array(items) => {
            o::literal_arr(items.into_iter().map(literal_or_array_literal).collect())
        }
    }
}
