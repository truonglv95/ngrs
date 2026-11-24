//! Faithful 1:1 Rust port of:
//! - `@angular/compiler/test/expression_parser/utils/span.ts`
//! - `@angular/compiler/test/expression_parser/utils/unparser.ts`
//! - `@angular/compiler/test/expression_parser/utils/validator.ts`

use std::fmt::Write as _;
use std::sync::Arc;

use ngrs_compiler::expression_parser::{
    AST, ASTWithSource, ArrowFunction, AstVisitor, Binary, BindingPipe, Call, Chain, Conditional,
    EmptyExpr, ImplicitReceiver, Interpolation, KeyedRead, LiteralArray, LiteralMap, LiteralMapKey,
    LiteralPrimitive, LiteralPrimitiveValue, NonNullAssert, ParenthesizedExpression, ParseSpan,
    PrefixNot, PropertyRead, RecursiveAstVisitor, RegularExpressionLiteral, SafeCall,
    SafeKeyedRead, SafePropertyRead, SpreadElement, TaggedTemplateLiteral, TemplateLiteral,
    TemplateLiteralElement, ThisReceiver, TypeofExpression, Unary, VoidExpression, walk_ast,
    walk_ast_dispatch,
};
use ngrs_compiler::util::{ParseLocation, ParseSourceFile, ParseSourceSpan};

// ============================================================================
// span.ts
// ============================================================================

/// Gets a fake `ParseSourceSpan` for testing purposes (`fileName = 'test.html'`).
pub fn get_fake_span() -> ParseSourceSpan {
    get_fake_span_with_file("test.html")
}

/// Gets a fake `ParseSourceSpan` for testing purposes with a custom `file_name`.
pub fn get_fake_span_with_file(file_name: &str) -> ParseSourceSpan {
    let file = Arc::new(ParseSourceFile::new("", file_name));
    let location = ParseLocation::new(file, 0, 0, 0);
    ParseSourceSpan::new(location.clone(), location)
}

// ============================================================================
// unparser.ts
// ============================================================================

fn json_stringify_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[derive(Default)]
struct Unparser {
    expression: String,
}

impl Unparser {
    fn unparse(&mut self, ast: &AST) -> String {
        self.expression.clear();
        self.visit_node(ast);
        std::mem::take(&mut self.expression)
    }

    fn visit_node(&mut self, ast: &AST) {
        ast.visit(self);
    }
}

impl AstVisitor for Unparser {
    type Result = ();

    fn visit_empty_expr(&mut self, _ast: &EmptyExpr) {}

    fn visit_property_read(&mut self, ast: &PropertyRead) {
        self.visit_node(&ast.receiver);
        if matches!(
            *ast.receiver,
            AST::ImplicitReceiver(_) | AST::ThisReceiver(_)
        ) {
            self.expression.push_str(&ast.name);
        } else {
            self.expression.push('.');
            self.expression.push_str(&ast.name);
        }
    }

    fn visit_unary(&mut self, ast: &Unary) {
        let previous = std::mem::take(&mut self.expression);
        self.visit_node(&ast.expr);
        let inner = std::mem::replace(&mut self.expression, previous);

        if ast.is_prefix {
            let op_first = ast.operator.chars().next().unwrap_or_default();
            let space = if inner.starts_with(op_first) { " " } else { "" };
            self.expression.push_str(&ast.operator);
            self.expression.push_str(space);
            self.expression.push_str(&inner);
        } else {
            self.expression.push_str(&inner);
            self.expression.push_str(&ast.operator);
        }
    }

    fn visit_binary(&mut self, ast: &Binary) {
        self.visit_node(&ast.left);
        self.expression.push(' ');
        self.expression.push_str(&ast.operation);
        self.expression.push(' ');
        self.visit_node(&ast.right);
    }

    fn visit_chain(&mut self, ast: &Chain) {
        let len = ast.expressions.len();
        for (i, expr) in ast.expressions.iter().enumerate() {
            self.visit_node(expr);
            self.expression
                .push_str(if i == len - 1 { ";" } else { "; " });
        }
    }

    fn visit_conditional(&mut self, ast: &Conditional) {
        self.visit_node(&ast.condition);
        self.expression.push_str(" ? ");
        self.visit_node(&ast.true_exp);
        self.expression.push_str(" : ");
        self.visit_node(&ast.false_exp);
    }

    fn visit_pipe(&mut self, ast: &BindingPipe) {
        self.expression.push('(');
        self.visit_node(&ast.exp);
        self.expression.push_str(" | ");
        self.expression.push_str(&ast.name);
        for arg in &ast.args {
            self.expression.push(':');
            self.visit_node(arg);
        }
        self.expression.push(')');
    }

    fn visit_call(&mut self, ast: &Call) {
        self.visit_node(&ast.receiver);
        self.expression.push('(');
        let mut is_first = true;
        for arg in &ast.args {
            if !is_first {
                self.expression.push_str(", ");
            }
            is_first = false;
            self.visit_node(arg);
        }
        self.expression.push(')');
    }

    fn visit_safe_call(&mut self, ast: &SafeCall) {
        self.visit_node(&ast.receiver);
        self.expression.push_str("?.(");
        let mut is_first = true;
        for arg in &ast.args {
            if !is_first {
                self.expression.push_str(", ");
            }
            is_first = false;
            self.visit_node(arg);
        }
        self.expression.push(')');
    }

    fn visit_implicit_receiver(&mut self, _ast: &ImplicitReceiver) {}

    fn visit_this_receiver(&mut self, _ast: &ThisReceiver) {}

    fn visit_interpolation(&mut self, ast: &Interpolation) {
        for i in 0..ast.strings.len() {
            self.expression.push_str(&ast.strings[i]);
            if i < ast.expressions.len() {
                self.expression.push_str("{{ ");
                self.visit_node(&ast.expressions[i]);
                self.expression.push_str(" }}");
            }
        }
    }

    fn visit_keyed_read(&mut self, ast: &KeyedRead) {
        self.visit_node(&ast.receiver);
        self.expression.push('[');
        self.visit_node(&ast.key);
        self.expression.push(']');
    }

    fn visit_literal_array(&mut self, ast: &LiteralArray) {
        self.expression.push('[');
        let mut is_first = true;
        for expression in &ast.expressions {
            if !is_first {
                self.expression.push_str(", ");
            }
            is_first = false;
            self.visit_node(expression);
        }
        self.expression.push(']');
    }

    fn visit_literal_map(&mut self, ast: &LiteralMap) {
        self.expression.push('{');
        let mut is_first = true;
        for i in 0..ast.keys.len() {
            if !is_first {
                self.expression.push_str(", ");
            }
            is_first = false;
            match &ast.keys[i] {
                LiteralMapKey::Spread(_) => {
                    self.expression.push_str("...");
                }
                LiteralMapKey::Property(key) => {
                    if key.quoted {
                        self.expression.push_str(&json_stringify_string(&key.key));
                    } else {
                        self.expression.push_str(&key.key);
                    }
                    self.expression.push_str(": ");
                }
            }
            self.visit_node(&ast.values[i]);
        }
        self.expression.push('}');
    }

    fn visit_literal_primitive(&mut self, ast: &LiteralPrimitive) {
        match &ast.value {
            LiteralPrimitiveValue::String(s) => {
                // Matches `ast.value.replace(Unparser._quoteRegExp, '"')` in `unparser.ts`
                self.expression.push('"');
                self.expression.push_str(s);
                self.expression.push('"');
            }
            other => {
                self.expression.push_str(&other.to_string());
            }
        }
    }

    fn visit_prefix_not(&mut self, ast: &PrefixNot) {
        self.expression.push('!');
        self.visit_node(&ast.expression);
    }

    fn visit_typeof_expression(&mut self, ast: &TypeofExpression) {
        self.expression.push_str("typeof ");
        self.visit_node(&ast.expression);
    }

    fn visit_void_expression(&mut self, ast: &VoidExpression) {
        self.expression.push_str("void ");
        self.visit_node(&ast.expression);
    }

    fn visit_non_null_assert(&mut self, ast: &NonNullAssert) {
        self.visit_node(&ast.expression);
        self.expression.push('!');
    }

    fn visit_safe_property_read(&mut self, ast: &SafePropertyRead) {
        self.visit_node(&ast.receiver);
        self.expression.push_str("?.");
        self.expression.push_str(&ast.name);
    }

    fn visit_safe_keyed_read(&mut self, ast: &SafeKeyedRead) {
        self.visit_node(&ast.receiver);
        self.expression.push_str("?.[");
        self.visit_node(&ast.key);
        self.expression.push(']');
    }

    fn visit_template_literal(&mut self, ast: &TemplateLiteral) {
        self.expression.push('`');
        for i in 0..ast.elements.len() {
            self.visit_template_literal_element(&ast.elements[i]);
            if let Some(expression) = ast.expressions.get(i) {
                self.expression.push_str("${");
                self.visit_node(expression);
                self.expression.push('}');
            }
        }
        self.expression.push('`');
    }

    fn visit_template_literal_element(&mut self, ast: &TemplateLiteralElement) {
        self.expression.push_str(&ast.text);
    }

    fn visit_tagged_template_literal(&mut self, ast: &TaggedTemplateLiteral) {
        self.visit_node(&ast.tag);
        self.visit_template_literal(&ast.template);
    }

    fn visit_parenthesized_expression(&mut self, ast: &ParenthesizedExpression) {
        self.expression.push('(');
        self.visit_node(&ast.expression);
        self.expression.push(')');
    }

    fn visit_regular_expression_literal(&mut self, ast: &RegularExpressionLiteral) {
        self.expression.push('/');
        self.expression.push_str(&ast.body);
        self.expression.push('/');
        if let Some(flags) = &ast.flags {
            self.expression.push_str(flags);
        }
    }

    fn visit_spread_element(&mut self, ast: &SpreadElement) {
        self.expression.push_str("...");
        self.visit_node(&ast.expression);
    }

    fn visit_arrow_function(&mut self, ast: &ArrowFunction) {
        if ast.parameters.len() == 1 {
            self.expression.push_str(&ast.parameters[0].name);
        } else {
            self.expression.push('(');
            let joined = ast
                .parameters
                .iter()
                .map(|e| e.name.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            self.expression.push_str(&joined);
            self.expression.push(')');
        }
        self.expression.push_str(" => ");
        self.visit_node(&ast.body);
    }
}

pub fn unparse<T: AsRef<AST> + ?Sized>(ast: &T) -> String {
    Unparser::default().unparse(ast.as_ref())
}

/// `[unparsed AST, original source code of AST]`
pub type UnparsedWithSpan = (String, String);

pub fn js_substring(source: &str, start: usize, end: usize) -> &str {
    let len = source.len();
    let mut s = start.min(len);
    let mut e = end.min(len);
    if s > e {
        std::mem::swap(&mut s, &mut e);
    }
    &source[s..e]
}

struct RecursiveSpanUnparser<'a> {
    source: &'a str,
    unparsed_list: &'a mut Vec<UnparsedWithSpan>,
}

impl RecursiveSpanUnparser<'_> {
    fn record_unparsed(&mut self, ast: &AST, span_key: &str, start: usize, end: usize) {
        let prefix = if span_key == "span" {
            String::new()
        } else {
            format!("[{span_key}] ")
        };
        let src = js_substring(self.source, start, end);
        self.unparsed_list
            .push((unparse(ast), format!("{prefix}{src}")));
    }
}

impl RecursiveAstVisitor for RecursiveSpanUnparser<'_> {
    fn visit(&mut self, ast: &AST) {
        let span = ast.span();
        self.record_unparsed(ast, "span", span.start, span.end);
        match ast {
            AST::PropertyRead(n) => {
                self.record_unparsed(ast, "nameSpan", n.name_span.start, n.name_span.end);
            }
            AST::SafePropertyRead(n) => {
                self.record_unparsed(ast, "nameSpan", n.name_span.start, n.name_span.end);
            }
            AST::BindingPipe(n) => {
                self.record_unparsed(ast, "nameSpan", n.name_span.start, n.name_span.end);
            }
            AST::Call(n) => {
                self.record_unparsed(
                    ast,
                    "argumentSpan",
                    n.argument_span.start,
                    n.argument_span.end,
                );
            }
            AST::SafeCall(n) => {
                self.record_unparsed(
                    ast,
                    "argumentSpan",
                    n.argument_span.start,
                    n.argument_span.end,
                );
            }
            _ => {}
        }
        walk_ast_dispatch(self, ast);
    }
}

pub fn unparse_with_span(ast: &ASTWithSource) -> Vec<UnparsedWithSpan> {
    let mut unparsed: Vec<UnparsedWithSpan> = Vec::new();
    let source = ast
        .source
        .as_deref()
        .expect("ASTWithSource.source must be Some in unparse_with_span");

    let mut visitor = RecursiveSpanUnparser {
        source,
        unparsed_list: &mut unparsed,
    };
    visitor.visit_all(std::slice::from_ref(&ast.ast));
    unparsed
}

// ============================================================================
// validator.ts
// ============================================================================

fn in_span(span: ParseSpan, parent_span: Option<ParseSpan>) -> bool {
    span.start <= span.end
        && match parent_span {
            None => true,
            Some(parent) => span.start >= parent.start && span.end <= parent.end,
        }
}

#[derive(Default)]
struct ASTValidator {
    parent_span: Option<ParseSpan>,
}

impl ASTValidator {
    fn validate_root(&mut self, ast: &AST) {
        self.parent_span = None;
        walk_ast_dispatch(self, ast);
    }

    fn validate_node(&mut self, ast: &AST, check_parent: bool) {
        let effective_parent = if check_parent { self.parent_span } else { None };
        if !in_span(ast.span(), effective_parent) {
            if let Some(parent_span) = effective_parent {
                panic!(
                    "Invalid AST span [expected ({}, {}) to be in ({},  {}) for {}",
                    ast.span().start,
                    ast.span().end,
                    parent_span.start,
                    parent_span.end,
                    unparse(ast)
                );
            }
            panic!("Invalid root AST span for {}", unparse(ast));
        }
        let old_parent = self.parent_span;
        self.parent_span = Some(ast.span());
        walk_ast(self, ast);
        self.parent_span = old_parent;
    }
}

impl RecursiveAstVisitor for ASTValidator {
    fn visit_unary(&mut self, ast: &Unary) {
        self.validate_node(&AST::Unary(ast.clone()), true);
    }

    fn visit_binary(&mut self, ast: &Binary) {
        self.validate_node(&AST::Binary(ast.clone()), true);
    }

    fn visit_chain(&mut self, ast: &Chain) {
        self.validate_node(&AST::Chain(ast.clone()), true);
    }

    fn visit_conditional(&mut self, ast: &Conditional) {
        self.validate_node(&AST::Conditional(ast.clone()), true);
    }

    fn visit_implicit_receiver(&mut self, ast: &ImplicitReceiver) {
        // Note: In Angular's `validator.ts`, `override visit()` resets `this.parentSpan = undefined`
        // before dispatching, because `ImplicitReceiver` after trivia can have swapped preceding
        // trivia spans (e.g. `' '` in `'a.b ??= c'`). We still validate `start <= end` on it!
        self.validate_node(&AST::ImplicitReceiver(ast.clone()), false);
    }

    fn visit_interpolation(&mut self, ast: &Interpolation) {
        self.validate_node(&AST::Interpolation(ast.clone()), true);
    }

    fn visit_keyed_read(&mut self, ast: &KeyedRead) {
        self.validate_node(&AST::KeyedRead(ast.clone()), true);
    }

    fn visit_literal_array(&mut self, ast: &LiteralArray) {
        self.validate_node(&AST::LiteralArray(ast.clone()), true);
    }

    fn visit_literal_map(&mut self, ast: &LiteralMap) {
        self.validate_node(&AST::LiteralMap(ast.clone()), true);
    }

    fn visit_literal_primitive(&mut self, ast: &LiteralPrimitive) {
        self.validate_node(&AST::LiteralPrimitive(ast.clone()), true);
    }

    fn visit_pipe(&mut self, ast: &BindingPipe) {
        self.validate_node(&AST::BindingPipe(ast.clone()), true);
    }

    fn visit_prefix_not(&mut self, ast: &PrefixNot) {
        self.validate_node(&AST::PrefixNot(ast.clone()), true);
    }

    fn visit_typeof_expression(&mut self, ast: &TypeofExpression) {
        self.validate_node(&AST::TypeofExpression(ast.clone()), true);
    }

    fn visit_void_expression(&mut self, ast: &VoidExpression) {
        self.validate_node(&AST::VoidExpression(ast.clone()), true);
    }

    fn visit_property_read(&mut self, ast: &PropertyRead) {
        self.validate_node(&AST::PropertyRead(ast.clone()), true);
    }

    fn visit_safe_property_read(&mut self, ast: &SafePropertyRead) {
        self.validate_node(&AST::SafePropertyRead(ast.clone()), true);
    }

    fn visit_safe_keyed_read(&mut self, ast: &SafeKeyedRead) {
        self.validate_node(&AST::SafeKeyedRead(ast.clone()), true);
    }

    fn visit_call(&mut self, ast: &Call) {
        self.validate_node(&AST::Call(ast.clone()), true);
    }

    fn visit_safe_call(&mut self, ast: &SafeCall) {
        self.validate_node(&AST::SafeCall(ast.clone()), true);
    }

    fn visit_template_literal(&mut self, ast: &TemplateLiteral) {
        self.validate_node(&AST::TemplateLiteral(ast.clone()), true);
    }

    fn visit_template_literal_element(&mut self, ast: &TemplateLiteralElement) {
        self.validate_node(&AST::TemplateLiteralElement(ast.clone()), true);
    }

    fn visit_tagged_template_literal(&mut self, ast: &TaggedTemplateLiteral) {
        self.validate_node(&AST::TaggedTemplateLiteral(ast.clone()), true);
    }

    fn visit_parenthesized_expression(&mut self, ast: &ParenthesizedExpression) {
        self.validate_node(&AST::ParenthesizedExpression(ast.clone()), true);
    }

    fn visit_regular_expression_literal(&mut self, ast: &RegularExpressionLiteral) {
        self.validate_node(&AST::RegularExpressionLiteral(ast.clone()), true);
    }

    fn visit_spread_element(&mut self, ast: &SpreadElement) {
        self.validate_node(&AST::SpreadElement(ast.clone()), true);
    }

    fn visit_arrow_function(&mut self, ast: &ArrowFunction) {
        self.validate_node(&AST::ArrowFunction(ast.clone()), true);
    }
}

pub fn validate<T: AsRef<AST>>(ast: T) -> T {
    let mut validator = ASTValidator::default();
    validator.validate_root(ast.as_ref());
    ast
}
