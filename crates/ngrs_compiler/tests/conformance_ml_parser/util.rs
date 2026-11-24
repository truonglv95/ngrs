//! Port of `@angular/compiler/test/ml_parser/util/util.ts`,
//! `@angular/compiler/test/ml_parser/ast_spec_utils.ts`, and lexer/parser spec helpers.

use std::any::Any;

use ngrs_compiler::ml_parser::ast::{self, Node, Visitor};
use ngrs_compiler::ml_parser::html_tags::get_html_tag_definition;
use ngrs_compiler::ml_parser::lexer::{tokenize, TokenizeOptions, TokenizeResult};
use ngrs_compiler::ml_parser::parser::{ParseTreeResult, TreeError};
use ngrs_compiler::ml_parser::tags::TagDefinition;
use ngrs_compiler::ml_parser::tokens::{Token, TokenType};
use ngrs_compiler::util::{ParseError, ParseLocation, ParseSourceSpan};

// ============================================================================
// Port of `util/util.ts` (`serializeNodes`)
// ============================================================================

struct SerializerVisitor {
    output: Vec<String>,
}

impl SerializerVisitor {
    fn new() -> Self {
        Self { output: Vec::new() }
    }

    fn serialize_one(&mut self, node: &Node) -> String {
        let mut dummy: () = ();
        node.visit(self, &mut dummy);
        self.output.pop().unwrap_or_default()
    }

    fn visit_all_nodes(&mut self, nodes: &[Node], separator: &str, prefix: &str) -> String {
        if nodes.is_empty() {
            String::new()
        } else {
            let parts: Vec<String> = nodes.iter().map(|n| self.serialize_one(n)).collect();
            format!("{prefix}{}", parts.join(separator))
        }
    }
}

impl Visitor for SerializerVisitor {
    fn visit_element(&mut self, element: &ast::Element, _context: &mut dyn Any) -> Option<Node> {
        let attr_nodes: Vec<Node> = element
            .attrs
            .iter()
            .cloned()
            .map(Node::Attribute)
            .collect();
        let attrs = self.visit_all_nodes(&attr_nodes, " ", " ");

        let s = if get_html_tag_definition(&element.name).is_void() {
            format!("<{}{attrs}/>", element.name)
        } else {
            let children = self.visit_all_nodes(&element.children, "", "");
            format!("<{}{attrs}>{children}</{}>", element.name, element.name)
        };
        self.output.push(s);
        None
    }

    fn visit_attribute(
        &mut self,
        attribute: &ast::Attribute,
        _context: &mut dyn Any,
    ) -> Option<Node> {
        self.output
            .push(format!("{}=\"{}\"", attribute.name, attribute.value));
        None
    }

    fn visit_text(&mut self, text: &ast::Text, _context: &mut dyn Any) -> Option<Node> {
        self.output.push(text.value.clone());
        None
    }

    fn visit_comment(&mut self, comment: &ast::Comment, _context: &mut dyn Any) -> Option<Node> {
        let val = comment.value.as_deref().unwrap_or("null");
        self.output.push(format!("<!--{val}-->"));
        None
    }

    fn visit_expansion(
        &mut self,
        expansion: &ast::Expansion,
        _context: &mut dyn Any,
    ) -> Option<Node> {
        let case_nodes: Vec<Node> = expansion
            .cases
            .iter()
            .cloned()
            .map(Node::ExpansionCase)
            .collect();
        let cases = self.visit_all_nodes(&case_nodes, "", "");
        self.output.push(format!(
            "{{{}, {},{cases}}}",
            expansion.switch_value, expansion.r#type
        ));
        None
    }

    fn visit_expansion_case(
        &mut self,
        expansion_case: &ast::ExpansionCase,
        _context: &mut dyn Any,
    ) -> Option<Node> {
        let expr = self.visit_all_nodes(&expansion_case.expression, "", "");
        self.output
            .push(format!(" {} {{{expr}}}", expansion_case.value));
        None
    }

    fn visit_block(&mut self, block: &ast::Block, _context: &mut dyn Any) -> Option<Node> {
        let param_nodes: Vec<Node> = block
            .parameters
            .iter()
            .cloned()
            .map(Node::BlockParameter)
            .collect();
        let params = if param_nodes.is_empty() {
            " ".to_string()
        } else {
            format!(" ({}) ", self.visit_all_nodes(&param_nodes, ";", " "))
        };
        let children = self.visit_all_nodes(&block.children, "", "");
        self.output
            .push(format!("@{}{params}{{{children}}}", block.name));
        None
    }

    fn visit_block_parameter(
        &mut self,
        parameter: &ast::BlockParameter,
        _context: &mut dyn Any,
    ) -> Option<Node> {
        self.output.push(parameter.expression.clone());
        None
    }

    fn visit_let_declaration(
        &mut self,
        decl: &ast::LetDeclaration,
        _context: &mut dyn Any,
    ) -> Option<Node> {
        self.output
            .push(format!("@let {} = {};", decl.name, decl.value));
        None
    }
}

pub fn serialize_nodes(nodes: &[Node]) -> Vec<String> {
    let mut visitor = SerializerVisitor::new();
    nodes.iter().map(|node| visitor.serialize_one(node)).collect()
}

// ============================================================================
// Port of `ast_spec_utils.ts` (`humanizeDom`, `humanizeDomSourceSpans`, `humanizeNodes`, `humanizeLineColumn`)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    Element,
    Attribute,
    Text,
    Comment,
    Expansion,
    ExpansionCase,
    Block,
    BlockParameter,
    LetDeclaration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HumanValue {
    Kind(NodeKind),
    Str(String),
    Int(usize),
    Parts(Vec<String>),
    Null,
}

impl From<NodeKind> for HumanValue {
    fn from(k: NodeKind) -> Self {
        Self::Kind(k)
    }
}

impl From<&str> for HumanValue {
    fn from(s: &str) -> Self {
        Self::Str(s.to_string())
    }
}

impl From<String> for HumanValue {
    fn from(s: String) -> Self {
        Self::Str(s)
    }
}

impl From<usize> for HumanValue {
    fn from(n: usize) -> Self {
        Self::Int(n)
    }
}

impl From<i32> for HumanValue {
    fn from(n: i32) -> Self {
        Self::Int(n as usize)
    }
}

impl<const N: usize> From<[&str; N]> for HumanValue {
    fn from(arr: [&str; N]) -> Self {
        Self::Parts(arr.into_iter().map(String::from).collect())
    }
}

impl<const N: usize> From<[String; N]> for HumanValue {
    fn from(arr: [String; N]) -> Self {
        Self::Parts(arr.into_iter().collect())
    }
}

impl From<Vec<&str>> for HumanValue {
    fn from(v: Vec<&str>) -> Self {
        Self::Parts(v.into_iter().map(String::from).collect())
    }
}

impl From<Vec<String>> for HumanValue {
    fn from(v: Vec<String>) -> Self {
        Self::Parts(v)
    }
}

impl From<Option<&str>> for HumanValue {
    fn from(opt: Option<&str>) -> Self {
        match opt {
            Some(s) => Self::Str(s.to_string()),
            None => Self::Null,
        }
    }
}

macro_rules! h_item {
    (null) => {
        $crate::conformance_ml_parser::util::HumanValue::Null
    };
    (Element) => {
        $crate::conformance_ml_parser::util::HumanValue::Kind(
            $crate::conformance_ml_parser::util::NodeKind::Element,
        )
    };
    (Attribute) => {
        $crate::conformance_ml_parser::util::HumanValue::Kind(
            $crate::conformance_ml_parser::util::NodeKind::Attribute,
        )
    };
    (Text) => {
        $crate::conformance_ml_parser::util::HumanValue::Kind(
            $crate::conformance_ml_parser::util::NodeKind::Text,
        )
    };
    (Comment) => {
        $crate::conformance_ml_parser::util::HumanValue::Kind(
            $crate::conformance_ml_parser::util::NodeKind::Comment,
        )
    };
    (Expansion) => {
        $crate::conformance_ml_parser::util::HumanValue::Kind(
            $crate::conformance_ml_parser::util::NodeKind::Expansion,
        )
    };
    (ExpansionCase) => {
        $crate::conformance_ml_parser::util::HumanValue::Kind(
            $crate::conformance_ml_parser::util::NodeKind::ExpansionCase,
        )
    };
    (Block) => {
        $crate::conformance_ml_parser::util::HumanValue::Kind(
            $crate::conformance_ml_parser::util::NodeKind::Block,
        )
    };
    (BlockParameter) => {
        $crate::conformance_ml_parser::util::HumanValue::Kind(
            $crate::conformance_ml_parser::util::NodeKind::BlockParameter,
        )
    };
    (LetDeclaration) => {
        $crate::conformance_ml_parser::util::HumanValue::Kind(
            $crate::conformance_ml_parser::util::NodeKind::LetDeclaration,
        )
    };
    ([$($p:expr),* $(,)?]) => {
        $crate::conformance_ml_parser::util::HumanValue::Parts(vec![$($p.to_string()),*])
    };
    ($val:expr) => {
        $crate::conformance_ml_parser::util::HumanValue::from($val)
    };
}

macro_rules! h {
    ($($item:tt),* $(,)?) => {
        vec![$(h_item!($item)),*]
    };
}

pub fn humanize_dom(parse_result: &ParseTreeResult, add_source_span: bool) -> Vec<Vec<HumanValue>> {
    if !parse_result.errors.is_empty() {
        let error_string = parse_result
            .errors
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n");
        panic!("Unexpected parse errors:\n{error_string}");
    }

    humanize_nodes(&parse_result.root_nodes, add_source_span)
}

pub fn humanize_dom_simple(parse_result: &ParseTreeResult) -> Vec<Vec<HumanValue>> {
    humanize_dom(parse_result, false)
}

pub fn humanize_dom_source_spans(parse_result: &ParseTreeResult) -> Vec<Vec<HumanValue>> {
    humanize_dom(parse_result, true)
}

pub fn humanize_nodes(nodes: &[Node], add_source_span: bool) -> Vec<Vec<HumanValue>> {
    let mut humanizer = Humanizer::new(add_source_span);
    let mut dummy: () = ();
    ast::visit_all(&mut humanizer, nodes, &mut dummy);
    humanizer.result
}

pub fn humanize_line_column(location: &ParseLocation) -> String {
    format!("{}:{}", location.line, location.col)
}

struct Humanizer {
    result: Vec<Vec<HumanValue>>,
    el_depth: usize,
    include_source_span: bool,
}

impl Humanizer {
    fn new(include_source_span: bool) -> Self {
        Self {
            result: Vec::new(),
            el_depth: 0,
            include_source_span,
        }
    }

    fn append_context(&self, source_span: &ParseSourceSpan, mut input: Vec<HumanValue>) -> Vec<HumanValue> {
        if !self.include_source_span {
            return input;
        }
        input.push(HumanValue::Str(source_span.to_string()));
        if source_span.full_start.offset != source_span.start.offset {
            let content = &source_span.full_start.file.content;
            input.push(HumanValue::Str(
                content[source_span.full_start.offset..source_span.end.offset].to_string(),
            ));
        }
        input
    }
}

impl Visitor for Humanizer {
    fn visit_element(&mut self, element: &ast::Element, context: &mut dyn Any) -> Option<Node> {
        let depth = self.el_depth;
        self.el_depth += 1;
        let mut res = self.append_context(
            &element.source_span,
            vec![
                HumanValue::Kind(NodeKind::Element),
                HumanValue::Str(element.name.clone()),
                HumanValue::Int(depth),
            ],
        );
        if element.is_self_closing {
            res.push(HumanValue::Str("#selfClosing".to_string()));
        }
        if self.include_source_span {
            res.push(HumanValue::Str(element.start_source_span.to_string()));
            res.push(match &element.end_source_span {
                Some(s) => HumanValue::Str(s.to_string()),
                None => HumanValue::Null,
            });
        }
        self.result.push(res);
        let attr_nodes: Vec<Node> = element.attrs.iter().cloned().map(Node::Attribute).collect();
        ast::visit_all(self, &attr_nodes, context);
        ast::visit_all(self, &element.children, context);
        self.el_depth -= 1;
        None
    }

    fn visit_attribute(&mut self, attribute: &ast::Attribute, _context: &mut dyn Any) -> Option<Node> {
        let mut base = vec![
            HumanValue::Kind(NodeKind::Attribute),
            HumanValue::Str(attribute.name.clone()),
            HumanValue::Str(attribute.value.clone()),
        ];
        if let Some(value_tokens) = &attribute.value_tokens {
            for token in value_tokens {
                base.push(HumanValue::Parts(token.parts.clone()));
            }
        }
        let res = self.append_context(&attribute.source_span, base);
        self.result.push(res);
        None
    }

    fn visit_text(&mut self, text: &ast::Text, _context: &mut dyn Any) -> Option<Node> {
        let mut base = vec![
            HumanValue::Kind(NodeKind::Text),
            HumanValue::Str(text.value.clone()),
            HumanValue::Int(self.el_depth),
        ];
        for token in &text.tokens {
            base.push(HumanValue::Parts(token.parts.clone()));
        }
        let res = self.append_context(&text.source_span, base);
        self.result.push(res);
        None
    }

    fn visit_comment(&mut self, comment: &ast::Comment, _context: &mut dyn Any) -> Option<Node> {
        let val = match &comment.value {
            Some(v) => HumanValue::Str(v.clone()),
            None => HumanValue::Null,
        };
        let res = self.append_context(
            &comment.source_span,
            vec![
                HumanValue::Kind(NodeKind::Comment),
                val,
                HumanValue::Int(self.el_depth),
            ],
        );
        self.result.push(res);
        None
    }

    fn visit_expansion(&mut self, expansion: &ast::Expansion, context: &mut dyn Any) -> Option<Node> {
        let depth = self.el_depth;
        self.el_depth += 1;
        let res = self.append_context(
            &expansion.source_span,
            vec![
                HumanValue::Kind(NodeKind::Expansion),
                HumanValue::Str(expansion.switch_value.clone()),
                HumanValue::Str(expansion.r#type.clone()),
                HumanValue::Int(depth),
            ],
        );
        self.result.push(res);
        let case_nodes: Vec<Node> = expansion
            .cases
            .iter()
            .cloned()
            .map(Node::ExpansionCase)
            .collect();
        ast::visit_all(self, &case_nodes, context);
        self.el_depth -= 1;
        None
    }

    fn visit_expansion_case(
        &mut self,
        expansion_case: &ast::ExpansionCase,
        _context: &mut dyn Any,
    ) -> Option<Node> {
        let res = self.append_context(
            &expansion_case.source_span,
            vec![
                HumanValue::Kind(NodeKind::ExpansionCase),
                HumanValue::Str(expansion_case.value.clone()),
                HumanValue::Int(self.el_depth),
            ],
        );
        self.result.push(res);
        None
    }

    fn visit_block(&mut self, block: &ast::Block, context: &mut dyn Any) -> Option<Node> {
        let depth = self.el_depth;
        self.el_depth += 1;
        let mut res = self.append_context(
            &block.source_span,
            vec![
                HumanValue::Kind(NodeKind::Block),
                HumanValue::Str(block.name.clone()),
                HumanValue::Int(depth),
            ],
        );
        if self.include_source_span {
            res.push(HumanValue::Str(block.start_source_span.to_string()));
            res.push(match &block.end_source_span {
                Some(s) => HumanValue::Str(s.to_string()),
                None => HumanValue::Null,
            });
        }
        self.result.push(res);
        let param_nodes: Vec<Node> = block
            .parameters
            .iter()
            .cloned()
            .map(Node::BlockParameter)
            .collect();
        ast::visit_all(self, &param_nodes, context);
        ast::visit_all(self, &block.children, context);
        self.el_depth -= 1;
        None
    }

    fn visit_block_parameter(
        &mut self,
        parameter: &ast::BlockParameter,
        _context: &mut dyn Any,
    ) -> Option<Node> {
        let res = self.append_context(
            &parameter.source_span,
            vec![
                HumanValue::Kind(NodeKind::BlockParameter),
                HumanValue::Str(parameter.expression.clone()),
            ],
        );
        self.result.push(res);
        None
    }

    fn visit_let_declaration(
        &mut self,
        decl: &ast::LetDeclaration,
        _context: &mut dyn Any,
    ) -> Option<Node> {
        let mut res = self.append_context(
            &decl.source_span,
            vec![
                HumanValue::Kind(NodeKind::LetDeclaration),
                HumanValue::Str(decl.name.clone()),
                HumanValue::Str(decl.value.clone()),
            ],
        );
        if self.include_source_span {
            res.push(HumanValue::Str(decl.name_span.to_string()));
            res.push(HumanValue::Str(decl.value_span.to_string()));
        }
        self.result.push(res);
        None
    }
}

// ============================================================================
// Parser `humanizeErrors` helper (`html_parser_spec.ts`)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HumanParserError {
    /// `[elementName, msg, line:col]` for `TreeError` instances
    Tree(Option<String>, String, String),
    /// `[msg, line:col]` for `ParseError` (tokenizer) instances
    Lexer(String, String),
}

pub fn humanize_errors(errors: &[ParseError]) -> Vec<HumanParserError> {
    errors
        .iter()
        .map(|e| {
            if let Some(tree_err) = TreeError::from_parse_error(e) {
                HumanParserError::Tree(
                    tree_err.element_name,
                    tree_err.error.msg,
                    humanize_line_column(&tree_err.error.span.start),
                )
            } else {
                HumanParserError::Lexer(e.msg.clone(), humanize_line_column(&e.span.start))
            }
        })
        .collect()
}

// ============================================================================
// Lexer test helpers (`lexer_spec.ts`)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HumanTokenParts {
    pub token_type: TokenType,
    pub parts: Vec<String>,
}

macro_rules! tp {
    ($tt:expr $(, $part:expr)* $(,)?) => {
        $crate::conformance_ml_parser::util::HumanTokenParts {
            token_type: $tt,
            parts: vec![$($part.to_string()),*],
        }
    };
}

pub fn tokenize_without_errors(input: &str, options: &TokenizeOptions) -> TokenizeResult {
    let tokenize_result = tokenize(
        input,
        "someUrl",
        &|tag_name| get_html_tag_definition(tag_name) as &dyn TagDefinition,
        options,
    );

    if !tokenize_result.errors.is_empty() {
        let error_string = tokenize_result
            .errors
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n");
        panic!("Unexpected parse errors:\n{error_string}");
    }

    tokenize_result
}

pub fn humanize_parts(tokens: &[Token]) -> Vec<HumanTokenParts> {
    tokens
        .iter()
        .map(|token| HumanTokenParts {
            token_type: token.token_type,
            parts: token.parts.clone(),
        })
        .collect()
}

pub fn tokenize_and_humanize_parts(input: &str) -> Vec<HumanTokenParts> {
    tokenize_and_humanize_parts_with_options(input, &TokenizeOptions::default())
}

pub fn tokenize_and_humanize_parts_with_options(
    input: &str,
    options: &TokenizeOptions,
) -> Vec<HumanTokenParts> {
    humanize_parts(&tokenize_without_errors(input, options).tokens)
}

pub fn tokenize_and_humanize_source_spans(input: &str) -> Vec<(TokenType, String)> {
    tokenize_and_humanize_source_spans_with_options(input, &TokenizeOptions::default())
}

pub fn tokenize_and_humanize_source_spans_with_options(
    input: &str,
    options: &TokenizeOptions,
) -> Vec<(TokenType, String)> {
    tokenize_without_errors(input, options)
        .tokens
        .into_iter()
        .map(|token| (token.token_type, token.source_span.to_string()))
        .collect()
}

pub fn tokenize_and_humanize_line_column(input: &str) -> Vec<(TokenType, String)> {
    tokenize_and_humanize_line_column_with_options(input, &TokenizeOptions::default())
}

pub fn tokenize_and_humanize_line_column_with_options(
    input: &str,
    options: &TokenizeOptions,
) -> Vec<(TokenType, String)> {
    tokenize_without_errors(input, options)
        .tokens
        .into_iter()
        .map(|token| (token.token_type, humanize_line_column(&token.source_span.start)))
        .collect()
}

pub fn tokenize_and_humanize_full_start(
    input: &str,
    options: &TokenizeOptions,
) -> Vec<(TokenType, String, String)> {
    tokenize_without_errors(input, options)
        .tokens
        .into_iter()
        .map(|token| {
            (
                token.token_type,
                humanize_line_column(&token.source_span.start),
                humanize_line_column(&token.source_span.full_start),
            )
        })
        .collect()
}

pub fn tokenize_and_humanize_errors(input: &str) -> Vec<(String, String)> {
    tokenize_and_humanize_errors_with_options(input, &TokenizeOptions::default())
}

pub fn tokenize_and_humanize_errors_with_options(
    input: &str,
    options: &TokenizeOptions,
) -> Vec<(String, String)> {
    tokenize(
        input,
        "someUrl",
        &|tag_name| get_html_tag_definition(tag_name) as &dyn TagDefinition,
        options,
    )
    .errors
    .into_iter()
    .map(|e| (e.msg, humanize_line_column(&e.span.start)))
    .collect()
}
