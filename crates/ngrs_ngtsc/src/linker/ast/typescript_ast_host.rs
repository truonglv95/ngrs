//! `tsrs_ast` implementation of [`AstHost`] (`TypeScriptAstHost`).
//!
//! 1:1 port of BOTH `@angular/compiler-cli/linker/src/ast/typescript/typescript_ast_host.ts` AND
//! `@angular/compiler-cli/linker/babel/src/ast/babel_ast_host.ts` operating on `tsrs_ast::Node`
//! and optional fallback source text.

use indexmap::IndexMap;
use tsrs_ast::{
    Kind, Node, get_source_file_of_node, is_array_literal_expression, is_arrow_function,
    is_block, is_call_expression, is_function_expression, is_identifier,
    is_non_null_expression, is_numeric_literal, is_object_literal_expression,
    is_omitted_expression, is_parenthesized_expression, is_prefix_unary_expression,
    is_property_access_expression, is_property_assignment, is_return_statement,
    is_satisfies_expression, is_shorthand_property_assignment, is_spread_element,
    is_string_literal,
};
use tsrs_core::{
    P, compute_ecma_line_starts, position_to_line_and_byte_offset, utf16_len,
};

use super::super::fatal_linker_error::FatalLinkerError;
use super::ast_host::{AstHost, Range};
use super::utils::assert;
use crate::util::typescript::{line_and_character_of_position, node_start, skip_trivia};

/// `tsrs_ast`-backed [`AstHost`] capable of inspecting parsed JavaScript, ESM, and TypeScript AST
/// nodes.
///
/// Mirrors `TypeScriptAstHost` in
/// `@angular/compiler-cli/linker/src/ast/typescript/typescript_ast_host.ts` and `BabelAstHost` in
/// `@angular/compiler-cli/linker/babel/src/ast/babel_ast_host.ts`.
#[derive(Debug, Clone, Default)]
pub struct TypeScriptAstHost {
    source_text: Option<String>,
    line_starts: Option<Vec<u32>>,
}

impl TypeScriptAstHost {
    /// Creates a new [`TypeScriptAstHost`] that resolves ranges via each node's attached
    /// `tsrs_ast::SourceFile`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a [`TypeScriptAstHost`] with explicit source text used as a fallback when
    /// computing ranges if parent links are absent.
    pub fn with_source_text(source_text: impl Into<String>) -> Self {
        let text = source_text.into();
        let line_starts = compute_ecma_line_starts(&text);
        Self {
            source_text: Some(text),
            line_starts: Some(line_starts),
        }
    }

    /// Strips parenthesized wrappers and TypeScript type-only wrapper expressions (`(expr)`,
    /// `as T`, `<T>expr`, `satisfies T`, `expr!`) so parenthesized JS expressions (such as
    /// `(dep) => ({ ... })`, which Babel represents directly without a `ParenthesizedExpression`
    /// node) and TypeScript partial declarations evaluate identically to Babel's AST host.
    #[inline]
    pub fn unwrap_ts_expression(mut node: P<Node>) -> P<Node> {
        loop {
            if is_parenthesized_expression(node) {
                node = node.as_parenthesized_expression().expression();
            } else if node.kind() == Kind::AsExpression {
                node = node.as_as_expression().expression();
            } else if node.kind() == Kind::TypeAssertionExpression {
                node = node.as_type_assertion().expression();
            } else if is_satisfies_expression(node) {
                node = node.as_satisfies_expression().expression();
            } else if is_non_null_expression(node) {
                node = node.as_non_null_expression().expression();
            } else {
                return node;
            }
        }
    }
}

impl AstHost<P<Node>> for TypeScriptAstHost {
    fn get_symbol_name(&self, node: P<Node>) -> Option<String> {
        let node = Self::unwrap_ts_expression(node);
        if is_identifier(node) {
            Some(node.text().to_owned())
        } else if is_property_access_expression(node) {
            let name = node.as_property_access_expression().name();
            is_identifier(name).then(|| name.text().to_owned())
        } else {
            None
        }
    }

    fn is_string_literal(&self, node: P<Node>) -> bool {
        is_string_literal(Self::unwrap_ts_expression(node))
    }

    fn parse_string_literal(&self, str_node: P<Node>) -> Result<String, FatalLinkerError> {
        let unwrapped = Self::unwrap_ts_expression(str_node);
        assert(unwrapped, is_string_literal, "a string literal")?;
        Ok(unwrapped.text().to_owned())
    }

    fn is_null(&self, node: P<Node>) -> bool {
        Self::unwrap_ts_expression(node).kind() == Kind::NullKeyword
    }

    fn is_numeric_literal(&self, node: P<Node>) -> bool {
        is_numeric_literal(Self::unwrap_ts_expression(node))
    }

    fn parse_numeric_literal(&self, num: P<Node>) -> Result<f64, FatalLinkerError> {
        let unwrapped = Self::unwrap_ts_expression(num);
        assert(unwrapped, is_numeric_literal, "a numeric literal")?;
        parse_js_numeric_text(unwrapped.text()).ok_or_else(|| {
            FatalLinkerError::with_node(num, "Unsupported syntax, expected a numeric literal.")
        })
    }

    fn is_boolean_literal(&self, node: P<Node>) -> bool {
        let unwrapped = Self::unwrap_ts_expression(node);
        is_boolean_keyword(unwrapped) || is_minified_boolean_literal(unwrapped).is_some()
    }

    fn parse_boolean_literal(&self, bool_node: P<Node>) -> Result<bool, FatalLinkerError> {
        let unwrapped = Self::unwrap_ts_expression(bool_node);
        if is_boolean_keyword(unwrapped) {
            Ok(unwrapped.kind() == Kind::TrueKeyword)
        } else if let Some(val) = is_minified_boolean_literal(unwrapped) {
            Ok(val)
        } else {
            Err(FatalLinkerError::with_node(
                bool_node,
                "Unsupported syntax, expected a boolean literal.",
            ))
        }
    }

    fn is_array_literal(&self, node: P<Node>) -> bool {
        is_array_literal_expression(Self::unwrap_ts_expression(node))
    }

    fn parse_array_literal(&self, array: P<Node>) -> Result<Vec<P<Node>>, FatalLinkerError> {
        let unwrapped = Self::unwrap_ts_expression(array);
        assert(unwrapped, is_array_literal_expression, "an array literal")?;
        let elements = unwrapped.as_array_literal_expression().elements().nodes();
        let mut out = Vec::with_capacity(elements.len());
        for &element in elements {
            assert(
                element,
                |e| !is_omitted_expression(e),
                "element in array not to be empty",
            )?;
            assert(
                element,
                |e| !is_spread_element(e),
                "element in array not to use spread syntax",
            )?;
            out.push(element);
        }
        Ok(out)
    }

    fn is_object_literal(&self, node: P<Node>) -> bool {
        is_object_literal_expression(Self::unwrap_ts_expression(node))
    }

    fn parse_object_literal(
        &self,
        obj: P<Node>,
    ) -> Result<IndexMap<String, P<Node>>, FatalLinkerError> {
        let unwrapped = Self::unwrap_ts_expression(obj);
        assert(unwrapped, is_object_literal_expression, "an object literal")?;

        let properties = unwrapped.as_object_literal_expression().properties().nodes();
        let mut result = IndexMap::with_capacity(properties.len());
        for &property in properties {
            if is_property_assignment(property) {
                let pa = property.as_property_assignment();
                let name_node = pa.name();
                let key = extract_property_name(name_node)?;
                result.insert(key, pa.initializer());
            } else if is_shorthand_property_assignment(property) {
                // In Babel AST (`babel_ast_host.ts`), ES2015 `{ foo }` is an `ObjectProperty`
                // with `shorthand: true`, `key: Identifier("foo")`, `value: Identifier("foo")`.
                let spa = property.as_shorthand_property_assignment();
                let ident = spa.name();
                result.insert(ident.text().to_owned(), ident);
            } else {
                return Err(FatalLinkerError::with_node(
                    property,
                    "Unsupported syntax, expected a property assignment.",
                ));
            }
        }
        Ok(result)
    }

    fn is_function_expression(&self, node: P<Node>) -> bool {
        let unwrapped = Self::unwrap_ts_expression(node);
        is_function_expression(unwrapped) || is_arrow_function(unwrapped)
    }

    fn parse_return_value(&self, fn_node: P<Node>) -> Result<P<Node>, FatalLinkerError> {
        let unwrapped = Self::unwrap_ts_expression(fn_node);
        assert(unwrapped, |n| self.is_function_expression(n), "a function")?;

        let body = function_body(unwrapped).ok_or_else(|| {
            FatalLinkerError::with_node(
                unwrapped,
                "Unsupported syntax, expected a function body with a single return statement.",
            )
        })?;

        if !is_block(body) {
            // Concise arrow function expression: `(...) => expr`
            return Ok(body);
        }

        let stmts = body.statements();
        if stmts.len() != 1 {
            return Err(FatalLinkerError::with_node(
                body,
                "Unsupported syntax, expected a function body with a single return statement.",
            ));
        }

        let stmt = stmts[0];
        assert(
            stmt,
            is_return_statement,
            "a function body with a single return statement",
        )?;

        stmt.as_return_statement().expression().ok_or_else(|| {
            FatalLinkerError::with_node(
                stmt,
                "Unsupported syntax, expected function to return a value.",
            )
        })
    }

    fn parse_parameters(&self, fn_node: P<Node>) -> Result<Vec<P<Node>>, FatalLinkerError> {
        let unwrapped = Self::unwrap_ts_expression(fn_node);
        assert(unwrapped, |n| self.is_function_expression(n), "a function")?;

        let params = function_parameters(unwrapped);
        let mut out = Vec::with_capacity(params.len());
        for param in params {
            let pd = param.as_parameter_declaration();
            let name = pd.name();
            assert(name, is_identifier, "an identifier")?;
            if pd.dot_dot_dot_token().is_some() {
                let err_node = function_body(unwrapped).unwrap_or(param);
                return Err(FatalLinkerError::with_node(
                    err_node,
                    "Unsupported syntax, expected an identifier.",
                ));
            }
            out.push(name);
        }
        Ok(out)
    }

    fn is_call_expression(&self, node: P<Node>) -> bool {
        is_call_expression(Self::unwrap_ts_expression(node))
    }

    fn parse_callee(&self, call: P<Node>) -> Result<P<Node>, FatalLinkerError> {
        let unwrapped = Self::unwrap_ts_expression(call);
        assert(unwrapped, is_call_expression, "a call expression")?;
        Ok(unwrapped.as_call_expression().expression())
    }

    fn parse_arguments(&self, call: P<Node>) -> Result<Vec<P<Node>>, FatalLinkerError> {
        let unwrapped = Self::unwrap_ts_expression(call);
        assert(unwrapped, is_call_expression, "a call expression")?;
        let args = unwrapped.as_call_expression().arguments().nodes();
        let mut out = Vec::with_capacity(args.len());
        for &arg in args {
            assert(
                arg,
                |a| !is_spread_element(a),
                "argument not to use spread syntax",
            )?;
            out.push(arg);
        }
        Ok(out)
    }

    fn get_range(&self, node: P<Node>) -> Result<Range, FatalLinkerError> {
        if let Some(sf) = get_source_file_of_node(node) {
            let start_pos = node_start(node, Some(sf)).ok_or_else(|| {
                FatalLinkerError::with_node(
                    node,
                    "Unable to read range for node - it is missing parent information.",
                )
            })? as usize;
            let end_pos = node.end().source_offset().ok_or_else(|| {
                FatalLinkerError::with_node(
                    node,
                    "Unable to read range for node - it is missing parent information.",
                )
            })? as usize;
            let (start_line, start_col_u32) =
                line_and_character_of_position(&sf, start_pos as u32);
            return Ok(Range {
                start_pos,
                start_line,
                start_col: start_col_u32 as usize,
                end_pos,
            });
        }

        if let (Some(text), Some(line_starts), Some(raw_pos), Some(end_u32)) = (
            self.source_text.as_deref(),
            self.line_starts.as_deref(),
            node.pos().source_offset(),
            node.end().source_offset(),
        ) {
            let start_u32 = skip_trivia(text, raw_pos).min(end_u32);
            let clamped = start_u32.min(text.len() as u32);
            let (start_line, _) = position_to_line_and_byte_offset(clamped, line_starts);
            let line_start = (line_starts[start_line] as usize).min(clamped as usize);
            let start_col = utf16_len(&text[line_start..clamped as usize]) as usize;
            return Ok(Range {
                start_pos: start_u32 as usize,
                start_line,
                start_col,
                end_pos: end_u32 as usize,
            });
        }

        Err(FatalLinkerError::with_node(
            node,
            "Unable to read range for node - it is missing parent information.",
        ))
    }
}

fn extract_property_name(name: P<Node>) -> Result<String, FatalLinkerError> {
    if is_identifier(name) || is_string_literal(name) || is_numeric_literal(name) {
        return Ok(name.text().to_owned());
    }
    Err(FatalLinkerError::with_node(
        name,
        "Unsupported syntax, expected a property name.",
    ))
}

#[inline]
fn is_boolean_keyword(node: P<Node>) -> bool {
    matches!(node.kind(), Kind::TrueKeyword | Kind::FalseKeyword)
}

/// Returns `Some(true)` for `!0`, `Some(false)` for `!1`, and `None` otherwise.
fn is_minified_boolean_literal(node: P<Node>) -> Option<bool> {
    if !is_prefix_unary_expression(node) {
        return None;
    }
    let pue = node.as_prefix_unary_expression();
    if pue.operator() != Kind::ExclamationToken {
        return None;
    }
    let operand = pue.operand();
    if !is_numeric_literal(operand) {
        return None;
    }
    match operand.text() {
        "0" => Some(true),
        "1" => Some(false),
        _ => None,
    }
}

fn function_body(fn_node: P<Node>) -> Option<P<Node>> {
    if is_function_expression(fn_node) {
        fn_node.as_function_expression().body()
    } else if is_arrow_function(fn_node) {
        fn_node.as_arrow_function().body()
    } else {
        None
    }
}

fn function_parameters(fn_node: P<Node>) -> Vec<P<Node>> {
    if is_function_expression(fn_node) {
        fn_node
            .as_function_expression()
            .parameters()
            .map_or_else(Vec::new, |list| list.nodes().to_vec())
    } else if is_arrow_function(fn_node) {
        fn_node
            .as_arrow_function()
            .parameters()
            .map_or_else(Vec::new, |list| list.nodes().to_vec())
    } else {
        Vec::new()
    }
}

fn parse_js_numeric_text(raw: &str) -> Option<f64> {
    let cleaned: String = if raw.contains('_') {
        raw.chars().filter(|&c| c != '_').collect()
    } else {
        return parse_clean_js_number(raw);
    };
    parse_clean_js_number(&cleaned)
}

fn parse_clean_js_number(s: &str) -> Option<f64> {
    if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        u64::from_str_radix(hex, 16).ok().map(|v| v as f64)
    } else if let Some(bin) = s.strip_prefix("0b").or_else(|| s.strip_prefix("0B")) {
        u64::from_str_radix(bin, 2).ok().map(|v| v as f64)
    } else if let Some(oct) = s.strip_prefix("0o").or_else(|| s.strip_prefix("0O")) {
        u64::from_str_radix(oct, 8).ok().map(|v| v as f64)
    } else {
        s.parse::<f64>().ok()
    }
}
