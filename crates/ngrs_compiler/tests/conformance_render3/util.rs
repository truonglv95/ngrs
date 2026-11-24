//! 1:1 port of `@angular/compiler/test/render3/view/util.ts` (plus `unparse` from
//! `test/expression_parser/utils/unparser.ts`).

use std::collections::HashMap;
use std::fmt::Write as _;

use ngrs_compiler::LEADING_TRIVIA_CHARS;
use ngrs_compiler::expression_parser::{
    AST, ArrowFunction, AstVisitor, Binary, BindingPipe, Call, Chain, Conditional, EmptyExpr,
    ImplicitReceiver, Interpolation, KeyedRead, Lexer, LiteralArray, LiteralMap, LiteralMapKey,
    LiteralPrimitive, LiteralPrimitiveValue, NonNullAssert, ParenthesizedExpression, Parser,
    PrefixNot, PropertyRead, RegularExpressionLiteral, SafeCall, SafeKeyedRead, SafePropertyRead,
    SpreadElement, TaggedTemplateLiteral, TemplateLiteral, TemplateLiteralElement, ThisReceiver,
    TypeofExpression, Unary, VoidExpression,
};
use ngrs_compiler::ml_parser::html_parser::HtmlParser;
use ngrs_compiler::ml_parser::html_whitespaces::{WhitespaceVisitor, visit_all_with_siblings};
use ngrs_compiler::ml_parser::lexer::TokenizeOptions;
use ngrs_compiler::ml_parser::parser::ParseTreeResult;
use ngrs_compiler::render3::r3_ast as a;
use ngrs_compiler::render3::r3_template_transform::{
    Render3ParseOptions, Render3ParseResult, html_ast_to_render3_ast,
};
use ngrs_compiler::render3::view::i18n::I18nMetaVisitor;
use ngrs_compiler::schema::{
    AnimationStyleInput, AnimationStyleValueResult, DomElementSchemaRegistry,
    ElementSchemaRegistry, SchemaMetadata, SecurityContext, ValidationResult,
};
use ngrs_compiler::template_parser::binding_parser::BindingParser;

pub struct MockSchemaRegistry {
    dom_schema: DomElementSchemaRegistry,
    pub existing_properties: HashMap<&'static str, bool>,
    pub attr_prop_mapping: HashMap<&'static str, &'static str>,
    pub existing_elements: HashMap<&'static str, bool>,
    pub invalid_properties: Vec<&'static str>,
    pub invalid_attributes: Vec<&'static str>,
}

impl MockSchemaRegistry {
    pub fn new(
        existing_properties: HashMap<&'static str, bool>,
        attr_prop_mapping: HashMap<&'static str, &'static str>,
        existing_elements: HashMap<&'static str, bool>,
        invalid_properties: Vec<&'static str>,
        invalid_attributes: Vec<&'static str>,
    ) -> Self {
        Self {
            dom_schema: DomElementSchemaRegistry::new(),
            existing_properties,
            attr_prop_mapping,
            existing_elements,
            invalid_properties,
            invalid_attributes,
        }
    }
}

impl ElementSchemaRegistry for MockSchemaRegistry {
    fn has_property(
        &self,
        _tag_name: &str,
        prop_name: &str,
        _schema_metas: &[SchemaMetadata],
    ) -> bool {
        self.existing_properties
            .get(prop_name)
            .copied()
            .unwrap_or(true)
    }

    fn has_element(&self, tag_name: &str, _schema_metas: &[SchemaMetadata]) -> bool {
        let lower = tag_name.to_lowercase();
        self.existing_elements
            .get(lower.as_str())
            .copied()
            .unwrap_or(true)
    }

    fn security_context(
        &self,
        _element_name: &str,
        _prop_name: &str,
        _is_attribute: bool,
    ) -> SecurityContext {
        SecurityContext::None
    }

    fn all_known_element_names(&self) -> Vec<String> {
        self.existing_elements
            .keys()
            .map(|&s| s.to_string())
            .collect()
    }

    fn get_mapped_prop_name<'a>(&self, prop_name: &'a str) -> &'a str {
        self.attr_prop_mapping
            .get(prop_name)
            .copied()
            .unwrap_or(prop_name)
    }

    fn get_default_component_element_name(&self) -> &'static str {
        "ng-component"
    }

    fn validate_property(&self, name: &str) -> ValidationResult {
        if self.invalid_properties.contains(&name) {
            return ValidationResult {
                error: true,
                msg: Some(format!(
                    "Binding to property '{name}' is disallowed for security reasons"
                )),
            };
        }
        self.dom_schema.validate_property(name)
    }

    fn validate_attribute(&self, name: &str) -> ValidationResult {
        if self.invalid_attributes.contains(&name) {
            return ValidationResult {
                error: true,
                msg: Some(format!(
                    "Binding to attribute '{name}' is disallowed for security reasons"
                )),
            };
        }
        self.dom_schema.validate_attribute(name)
    }

    fn normalize_animation_style_property(&self, prop_name: &str) -> String {
        prop_name.to_string()
    }

    fn normalize_animation_style_value(
        &self,
        _camel_case_prop: &str,
        _user_provided_prop: &str,
        val: AnimationStyleInput<'_>,
    ) -> AnimationStyleValueResult {
        AnimationStyleValueResult {
            error: None,
            value: val.to_string(),
        }
    }
}

pub fn find_expression<'a>(tmpl: &'a [a::Node], expr: &str) -> Option<&'a AST> {
    for node in tmpl {
        if let Some(found) = find_expression_in_node(node, expr) {
            return Some(found);
        }
    }
    None
}

fn find_expression_in_node<'a>(node: &'a a::Node, expr: &str) -> Option<&'a AST> {
    match node {
        a::Node::Element(el) => {
            for input in &el.inputs {
                if to_string_expression(&input.value.ast) == expr {
                    return Some(&input.value.ast);
                }
            }
            for output in &el.outputs {
                if to_string_expression(&output.handler.ast) == expr {
                    return Some(&output.handler.ast);
                }
            }
            find_expression(&el.children, expr)
        }
        a::Node::Template(tpl) => {
            for input in &tpl.inputs {
                if to_string_expression(&input.value.ast) == expr {
                    return Some(&input.value.ast);
                }
            }
            for output in &tpl.outputs {
                if to_string_expression(&output.handler.ast) == expr {
                    return Some(&output.handler.ast);
                }
            }
            find_expression(&tpl.children, expr)
        }
        a::Node::BoundAttribute(attr) => {
            (to_string_expression(&attr.value.ast) == expr).then_some(&attr.value.ast)
        }
        a::Node::BoundText(bt) => {
            (to_string_expression(&bt.value.ast) == expr).then_some(&bt.value.ast)
        }
        a::Node::BoundEvent(ev) => {
            (to_string_expression(&ev.handler.ast) == expr).then_some(&ev.handler.ast)
        }
        _ => None,
    }
}

pub fn to_string_expression(expr: &AST) -> String {
    match expr {
        AST::PropertyRead(pr) => match *pr.receiver {
            AST::ImplicitReceiver(_) | AST::ThisReceiver(_) => pr.name.clone(),
            _ => format!("{}.{}", to_string_expression(&pr.receiver), pr.name),
        },
        AST::ImplicitReceiver(_) => String::new(),
        AST::Interpolation(interp) => {
            let mut s = String::from("{{");
            for i in 0..interp.expressions.len() {
                s.push_str(&interp.strings[i]);
                s.push_str(&to_string_expression(&interp.expressions[i]));
            }
            s.push_str(&interp.strings[interp.strings.len() - 1]);
            s.push_str("}}");
            s
        }
        other => panic!("Unsupported type in toStringExpression: {other:?}"),
    }
}

#[derive(Debug, Clone, Default)]
pub struct ParseR3Options {
    pub preserve_whitespaces: bool,
    pub leading_trivia_chars: Option<Vec<char>>,
    pub ignore_error: bool,
}

pub fn try_parse_r3(input: &str, options: ParseR3Options) -> Result<Render3ParseResult, String> {
    let html_parser = HtmlParser::new();
    let tokenize_opts = TokenizeOptions {
        tokenize_expansion_forms: Some(true),
        leading_trivia_chars: Some(
            options
                .leading_trivia_chars
                .unwrap_or_else(|| LEADING_TRIVIA_CHARS.to_vec()),
        ),
        ..TokenizeOptions::default()
    };
    let parse_result = html_parser.parse(input, "path:://to/template", &tokenize_opts);

    if !parse_result.errors.is_empty() && !options.ignore_error {
        let msg = parse_result
            .errors
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n");
        return Err(msg);
    }

    let mut html_nodes = process_i18n_meta(parse_result).root_nodes;

    if !options.preserve_whitespaces {
        let mut ws_visitor = WhitespaceVisitor::new(true);
        html_nodes = visit_all_with_siblings(&mut ws_visitor, &html_nodes);
    }

    let expression_parser = Parser::new(Lexer::new());
    let mut existing_props = HashMap::new();
    existing_props.insert("invalidProp", false);
    let mut attr_map = HashMap::new();
    attr_map.insert("mappedAttr", "mappedProp");
    let mut existing_els = HashMap::new();
    existing_els.insert("unknown", false);
    existing_els.insert("un-known", false);

    let schema_registry = MockSchemaRegistry::new(
        existing_props,
        attr_map,
        existing_els,
        vec!["onEvent"],
        vec!["onEvent"],
    );
    let mut binding_parser = BindingParser::new(&expression_parser, &schema_registry, Vec::new());
    let r3_result = html_ast_to_render3_ast(
        &html_nodes,
        &mut binding_parser,
        Render3ParseOptions {
            collect_comment_nodes: false,
        },
    );

    if !r3_result.errors.is_empty() && !options.ignore_error {
        let msg = r3_result
            .errors
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n");
        return Err(msg);
    }

    Ok(r3_result)
}

pub fn parse_r3(input: &str) -> Render3ParseResult {
    try_parse_r3(input, ParseR3Options::default())
        .unwrap_or_else(|msg| panic!("parseR3 failed: {msg}"))
}

pub fn parse_r3_with_options(input: &str, options: ParseR3Options) -> Render3ParseResult {
    try_parse_r3(input, options).unwrap_or_else(|msg| panic!("parseR3 failed: {msg}"))
}

pub fn process_i18n_meta(html_ast_with_errors: ParseTreeResult) -> ParseTreeResult {
    let mut visitor = I18nMetaVisitor::default();
    let res = visitor.visit_all_with_errors(&html_ast_with_errors.root_nodes);
    ParseTreeResult::new(res.root_nodes, html_ast_with_errors.errors)
}

// ============================================================================
// Expression Unparser (`test/expression_parser/utils/unparser.ts`)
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
        ast.visit(self);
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
        for (i, arg) in ast.args.iter().enumerate() {
            if i > 0 {
                self.expression.push_str(", ");
            }
            self.visit_node(arg);
        }
        self.expression.push(')');
    }

    fn visit_safe_call(&mut self, ast: &SafeCall) {
        self.visit_node(&ast.receiver);
        self.expression.push_str("?.(");
        for (i, arg) in ast.args.iter().enumerate() {
            if i > 0 {
                self.expression.push_str(", ");
            }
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
        for (i, expression) in ast.expressions.iter().enumerate() {
            if i > 0 {
                self.expression.push_str(", ");
            }
            self.visit_node(expression);
        }
        self.expression.push(']');
    }

    fn visit_literal_map(&mut self, ast: &LiteralMap) {
        self.expression.push('{');
        for i in 0..ast.keys.len() {
            if i > 0 {
                self.expression.push_str(", ");
            }
            match &ast.keys[i] {
                LiteralMapKey::Spread(_) => self.expression.push_str("..."),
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
                self.expression.push('"');
                self.expression.push_str(s);
                self.expression.push('"');
            }
            other => self.expression.push_str(&other.to_string()),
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
