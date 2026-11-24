//! Port of `@angular/compiler/src/ml_parser/html_whitespaces.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/ml_parser/html_whitespaces.ts`
//!
//! Whitespace trimming and normalization for the HTML parser.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use crate::ml_parser::ast::{self, Visitor};
use crate::ml_parser::entities::NGSP_UNICODE;
use crate::ml_parser::parser::ParseTreeResult;
use crate::ml_parser::tokens::TokenType;

/// Attribute name used to preserve whitespace in a template element.
pub const PRESERVE_WS_ATTR_NAME: &str = "ngPreserveWhitespaces";

/// Tags inside which whitespace trimming is skipped.
static SKIP_WS_TRIM_TAGS: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
    let mut s = HashSet::new();
    s.insert("pre");
    s.insert("template");
    s.insert("textarea");
    s.insert("script");
    s.insert("style");
    s
});

/// Returns `true` if any of the attributes is `ngPreserveWhitespaces`.
fn has_preserve_whitespaces_attr(attrs: &[ast::Attribute]) -> bool {
    attrs.iter().any(|attr| attr.name == PRESERVE_WS_ATTR_NAME)
}

/// Replaces the `\u{E500}` NGSP pseudo-entity character with a regular space.
pub fn replace_ngsp(value: &str) -> String {
    value.replace(NGSP_UNICODE, " ")
}

/// Collapses consecutive whitespace characters into a single space.
/// Also replaces NGSP pseudo-entity with space.
fn process_whitespace(text: &str) -> String {
    let replaced = replace_ngsp(text);
    collapse_whitespace(&replaced)
}

/// Collapse 2+ whitespace chars into a single space, preserving single whitespace chars
/// (such as a single `\n` or `\t`) unchanged.
/// Equivalent to JS `[WS_CHARS]{2,}` regex replacement.
fn collapse_whitespace(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut pending_single_ws: Option<char> = None;
    let mut in_multi_ws = false;

    for ch in text.chars() {
        if is_ws_char(ch) {
            if pending_single_ws.is_some() {
                pending_single_ws = None;
                in_multi_ws = true;
            } else if !in_multi_ws {
                pending_single_ws = Some(ch);
            }
        } else {
            if let Some(ws) = pending_single_ws.take() {
                result.push(ws);
            } else if in_multi_ws {
                result.push(' ');
                in_multi_ws = false;
            }
            result.push(ch);
        }
    }

    if let Some(ws) = pending_single_ws {
        result.push(ws);
    } else if in_multi_ws {
        result.push(' ');
    }

    result
}

/// Returns true if the character is considered whitespace for trimming purposes.
/// Equivalent to `\s` minus `\u{00A0}` (non-breaking space).
fn is_ws_char(ch: char) -> bool {
    matches!(
        ch,
        ' ' | '\u{000C}' | '\n' | '\r' | '\t' | '\u{000B}'
        | '\u{1680}' | '\u{180E}'
        | '\u{2000}'..='\u{200A}'
        | '\u{2028}' | '\u{2029}' | '\u{202F}' | '\u{205F}'
        | '\u{3000}' | '\u{FEFF}'
    )
}

/// Returns true if the string contains at least one non-whitespace character.
fn has_non_ws(text: &str) -> bool {
    text.chars().any(|ch| !is_ws_char(ch))
}

/// Context passed to the visitor containing sibling information.
struct SiblingVisitorContext {
    prev: Option<ast::Node>,
    next: Option<ast::Node>,
}

// ============================================================================
// WhitespaceVisitor
// ============================================================================

/// A visitor that removes and trims whitespace from the AST.
///
/// Rules:
/// - Spaces, tabs, and newlines are whitespace characters.
/// - Text nodes consisting only of whitespace are dropped.
/// - Consecutive whitespace characters are collapsed to one space.
/// - `&ngsp;` pseudo-entity is converted to a single space.
pub struct WhitespaceVisitor {
    preserve_significant_whitespace: bool,
    #[allow(dead_code)]
    original_node_map: Option<HashMap<usize, ast::Node>>,
    require_context: bool,
    icu_expansion_depth: usize,
    /// Counter used to generate unique IDs for the node map.
    #[allow(dead_code)]
    node_id_counter: usize,
}

impl WhitespaceVisitor {
    /// Creates a new whitespace visitor.
    pub fn new(preserve_significant_whitespace: bool) -> Self {
        Self {
            preserve_significant_whitespace,
            original_node_map: None,
            require_context: true,
            icu_expansion_depth: 0,
            node_id_counter: 0,
        }
    }

    /// Creates a new whitespace visitor with an original node map.
    pub fn with_node_map(
        preserve_significant_whitespace: bool,
        original_node_map: HashMap<usize, ast::Node>,
    ) -> Self {
        Self {
            preserve_significant_whitespace,
            original_node_map: Some(original_node_map),
            require_context: true,
            icu_expansion_depth: 0,
            node_id_counter: 0,
        }
    }

    #[allow(dead_code)]
    fn next_id(&mut self) -> usize {
        self.node_id_counter += 1;
        self.node_id_counter
    }

    fn visit_element_impl(
        &mut self,
        element: &ast::Element,
        context: &SiblingVisitorContext,
    ) -> ast::Node {
        let _ = context;
        if SKIP_WS_TRIM_TAGS.contains(element.name.as_str())
            || has_preserve_whitespaces_attr(&element.attrs)
        {
            // Preserve whitespace: visit attrs to remove the marker attribute, keep children
            let new_attrs: Vec<ast::Attribute> = element
                .attrs
                .iter()
                .filter(|a| a.name != PRESERVE_WS_ATTR_NAME)
                .cloned()
                .collect();

            let new_element = ast::Element {
                name: element.name.clone(),
                attrs: new_attrs,
                children: element.children.clone(),
                is_self_closing: element.is_self_closing,
                source_span: element.source_span.clone(),
                start_source_span: element.start_source_span.clone(),
                end_source_span: element.end_source_span.clone(),
                is_void: element.is_void,
                i18n: element.i18n.clone(),
                comments: element.comments.clone(),
            };

            ast::Node::Element(new_element)
        } else {
            let new_children = visit_all_with_siblings(self, &element.children);

            let new_element = ast::Element {
                name: element.name.clone(),
                attrs: element.attrs.clone(),
                children: new_children,
                is_self_closing: element.is_self_closing,
                source_span: element.source_span.clone(),
                start_source_span: element.start_source_span.clone(),
                end_source_span: element.end_source_span.clone(),
                is_void: element.is_void,
                i18n: element.i18n.clone(),
                comments: element.comments.clone(),
            };

            ast::Node::Element(new_element)
        }
    }

    fn visit_text_impl(
        &mut self,
        text: &ast::Text,
        context: &SiblingVisitorContext,
    ) -> Option<ast::Node> {
        let is_not_blank = has_non_ws(&text.value);
        let has_expansion_sibling = context.prev.as_ref().is_some_and(is_expansion_node)
            || context.next.as_ref().is_some_and(is_expansion_node);

        // Don't trim within ICU expansions when preserving significant whitespace
        let in_icu_expansion = self.icu_expansion_depth > 0;
        if in_icu_expansion && self.preserve_significant_whitespace {
            return Some(ast::Node::Text(text.clone()));
        }

        if is_not_blank || has_expansion_sibling {
            // Process whitespace in the text tokens
            let tokens: Vec<_> = text
                .tokens
                .iter()
                .map(|token| {
                    if token.token_type == TokenType::Text {
                        create_whitespace_processed_text_token(token)
                    } else {
                        token.clone()
                    }
                })
                .collect();

            // Fully trim when significant whitespace is not preserved
            let tokens = if !self.preserve_significant_whitespace && !tokens.is_empty() {
                let mut tokens = tokens;
                // Trim leading
                let first = &tokens[0];
                if first.token_type == TokenType::Text && context.prev.is_none() {
                    tokens[0] = transform_text_token(first, trim_start_ws);
                }
                // Trim trailing (might be the same token)
                let last_idx = tokens.len() - 1;
                let last = &tokens[last_idx];
                if last.token_type == TokenType::Text && context.next.is_none() {
                    tokens[last_idx] = transform_text_token(last, trim_end_ws);
                }
                tokens
            } else {
                tokens
            };

            let processed = process_whitespace(&text.value);
            let value = if self.preserve_significant_whitespace {
                processed
            } else {
                trim_leading_and_trailing_whitespace(&processed, context)
            };

            let result = ast::Text {
                value,
                source_span: text.source_span.clone(),
                tokens,
                i18n: text.i18n.clone(),
            };

            Some(ast::Node::Text(result))
        } else {
            None
        }
    }

    fn visit_expansion_impl(
        &mut self,
        expansion: &ast::Expansion,
        _context: &SiblingVisitorContext,
    ) -> ast::Node {
        self.icu_expansion_depth += 1;
        let new_cases = visit_all_with_siblings(self, &expansion.cases.iter().map(|c| ast::Node::ExpansionCase(c.clone())).collect::<Vec<_>>());
        self.icu_expansion_depth -= 1;

        let cases: Vec<ast::ExpansionCase> = new_cases
            .into_iter()
            .filter_map(|n| {
                if let ast::Node::ExpansionCase(c) = n {
                    Some(c)
                } else {
                    None
                }
            })
            .collect();

        let new_expansion = ast::Expansion {
            switch_value: expansion.switch_value.clone(),
            r#type: expansion.r#type.clone(),
            cases,
            source_span: expansion.source_span.clone(),
            switch_value_source_span: expansion.switch_value_source_span.clone(),
            i18n: expansion.i18n.clone(),
        };

        ast::Node::Expansion(new_expansion)
    }

    fn visit_expansion_case_impl(
        &mut self,
        expansion_case: &ast::ExpansionCase,
        _context: &SiblingVisitorContext,
    ) -> ast::Node {
        let new_expression = visit_all_with_siblings(self, &expansion_case.expression);
        let new_case = ast::ExpansionCase {
            value: expansion_case.value.clone(),
            expression: new_expression,
            source_span: expansion_case.source_span.clone(),
            value_source_span: expansion_case.value_source_span.clone(),
            exp_source_span: expansion_case.exp_source_span.clone(),
        };

        ast::Node::ExpansionCase(new_case)
    }

    fn visit_block_impl(
        &mut self,
        block: &ast::Block,
        _context: &SiblingVisitorContext,
    ) -> ast::Node {
        let new_children = visit_all_with_siblings(self, &block.children);
        let new_block = ast::Block {
            name: block.name.clone(),
            parameters: block.parameters.clone(),
            children: new_children,
            source_span: block.source_span.clone(),
            name_span: block.name_span.clone(),
            start_source_span: block.start_source_span.clone(),
            end_source_span: block.end_source_span.clone(),
            i18n: block.i18n.clone(),
        };

        ast::Node::Block(new_block)
    }
}

impl Visitor for WhitespaceVisitor {
    fn visit_element(
        &mut self,
        element: &ast::Element,
        context: &mut dyn std::any::Any,
    ) -> Option<ast::Node> {
        let ctx = context
            .downcast_ref::<SiblingVisitorContext>()
            .expect("WhitespaceVisitor requires SiblingVisitorContext");
        // We need to work around the borrow checker
        let prev = ctx.prev.clone();
        let next = ctx.next.clone();
        let fake_ctx = SiblingVisitorContext { prev, next };
        Some(self.visit_element_impl(element, &fake_ctx))
    }

    fn visit_attribute(
        &mut self,
        attribute: &ast::Attribute,
        _context: &mut dyn std::any::Any,
    ) -> Option<ast::Node> {
        if attribute.name != PRESERVE_WS_ATTR_NAME {
            Some(ast::Node::Attribute(attribute.clone()))
        } else {
            None
        }
    }

    fn visit_text(
        &mut self,
        text: &ast::Text,
        context: &mut dyn std::any::Any,
    ) -> Option<ast::Node> {
        let ctx = context
            .downcast_ref::<SiblingVisitorContext>()
            .expect("WhitespaceVisitor requires SiblingVisitorContext");
        let prev = ctx.prev.clone();
        let next = ctx.next.clone();
        let fake_ctx = SiblingVisitorContext { prev, next };
        self.visit_text_impl(text, &fake_ctx)
    }

    fn visit_comment(
        &mut self,
        comment: &ast::Comment,
        _context: &mut dyn std::any::Any,
    ) -> Option<ast::Node> {
        Some(ast::Node::Comment(comment.clone()))
    }

    fn visit_expansion(
        &mut self,
        expansion: &ast::Expansion,
        context: &mut dyn std::any::Any,
    ) -> Option<ast::Node> {
        let ctx = context
            .downcast_ref::<SiblingVisitorContext>()
            .expect("WhitespaceVisitor requires SiblingVisitorContext");
        let prev = ctx.prev.clone();
        let next = ctx.next.clone();
        let fake_ctx = SiblingVisitorContext { prev, next };
        Some(self.visit_expansion_impl(expansion, &fake_ctx))
    }

    fn visit_expansion_case(
        &mut self,
        expansion_case: &ast::ExpansionCase,
        context: &mut dyn std::any::Any,
    ) -> Option<ast::Node> {
        let ctx = context
            .downcast_ref::<SiblingVisitorContext>()
            .expect("WhitespaceVisitor requires SiblingVisitorContext");
        let prev = ctx.prev.clone();
        let next = ctx.next.clone();
        let fake_ctx = SiblingVisitorContext { prev, next };
        Some(self.visit_expansion_case_impl(expansion_case, &fake_ctx))
    }

    fn visit_block(
        &mut self,
        block: &ast::Block,
        context: &mut dyn std::any::Any,
    ) -> Option<ast::Node> {
        let ctx = context
            .downcast_ref::<SiblingVisitorContext>()
            .expect("WhitespaceVisitor requires SiblingVisitorContext");
        let prev = ctx.prev.clone();
        let next = ctx.next.clone();
        let fake_ctx = SiblingVisitorContext { prev, next };
        Some(self.visit_block_impl(block, &fake_ctx))
    }

    fn visit_block_parameter(
        &mut self,
        parameter: &ast::BlockParameter,
        _context: &mut dyn std::any::Any,
    ) -> Option<ast::Node> {
        Some(ast::Node::BlockParameter(parameter.clone()))
    }

    fn visit_let_declaration(
        &mut self,
        decl: &ast::LetDeclaration,
        _context: &mut dyn std::any::Any,
    ) -> Option<ast::Node> {
        Some(ast::Node::LetDeclaration(decl.clone()))
    }

    fn visit(
        &mut self,
        _node: &ast::Node,
        context: &mut dyn std::any::Any,
    ) -> Option<ast::Node> {
        // `visit_all_with_siblings` provides the necessary context.
        assert!(
            !self.require_context || context.is::<SiblingVisitorContext>(),
            "WhitespaceVisitor requires context. Visit via `visit_all_with_siblings` to get this context."
        );
        None
    }
}

// ============================================================================
// Helper functions
// ============================================================================

fn is_expansion_node(node: &ast::Node) -> bool {
    matches!(node, ast::Node::Expansion(_))
}

fn create_whitespace_processed_text_token(
    token: &crate::ml_parser::tokens::Token,
) -> crate::ml_parser::tokens::Token {
    crate::ml_parser::tokens::Token {
        token_type: token.token_type,
        parts: vec![process_whitespace(&token.parts[0])],
        source_span: token.source_span.clone(),
    }
}

fn transform_text_token(
    token: &crate::ml_parser::tokens::Token,
    transform: impl Fn(&str) -> String,
) -> crate::ml_parser::tokens::Token {
    crate::ml_parser::tokens::Token {
        token_type: token.token_type,
        parts: vec![transform(&token.parts[0])],
        source_span: token.source_span.clone(),
    }
}

/// Trim leading whitespace characters (the `WS_CHARS` set, not `\u{00A0}`).
fn trim_start_ws(text: &str) -> String {
    text.trim_start_matches(is_ws_char).to_string()
}

/// Trim trailing whitespace characters.
fn trim_end_ws(text: &str) -> String {
    text.trim_end_matches(is_ws_char).to_string()
}

fn trim_leading_and_trailing_whitespace(
    text: &str,
    context: &SiblingVisitorContext,
) -> String {
    let is_first_in_tag = context.prev.is_none();
    let is_last_in_tag = context.next.is_none();

    let result = if is_first_in_tag {
        trim_start_ws(text)
    } else {
        text.to_string()
    };

    if is_last_in_tag {
        trim_end_ws(&result)
    } else {
        result
    }
}

/// Visits all nodes with sibling context information.
pub fn visit_all_with_siblings(
    visitor: &mut WhitespaceVisitor,
    nodes: &[ast::Node],
) -> Vec<ast::Node> {
    let mut result = Vec::new();

    for (i, node) in nodes.iter().enumerate() {
        let mut context = SiblingVisitorContext {
            prev: if i > 0 { Some(nodes[i - 1].clone()) } else { None },
            next: nodes.get(i + 1).cloned(),
        };

        let ast_result = node.visit(visitor, &mut context);
        if let Some(r) = ast_result {
            result.push(r);
        }
    }

    result
}

/// Removes whitespace from a slice of HTML AST nodes.
pub fn remove_whitespace_nodes(
    nodes: &[ast::Node],
    preserve_significant_whitespace: bool,
) -> Vec<ast::Node> {
    let mut visitor = WhitespaceVisitor::new(preserve_significant_whitespace);
    visit_all_with_siblings(&mut visitor, nodes)
}

/// Removes whitespace from `nodes` without top-level sibling context (`html.visitAll(new WhitespaceVisitor(preserve, undefined, false), nodes)`
/// in Angular's `parseTemplate`), while still visiting element/block/expansion children with sibling context.
pub fn remove_whitespace_nodes_without_root_context(
    nodes: &[ast::Node],
    preserve_significant_whitespace: bool,
) -> Vec<ast::Node> {
    let mut visitor = WhitespaceVisitor {
        preserve_significant_whitespace,
        original_node_map: None,
        require_context: false,
        icu_expansion_depth: 0,
        node_id_counter: 0,
    };
    let mut empty_ctx = SiblingVisitorContext {
        prev: None,
        next: None,
    };
    nodes
        .iter()
        .filter_map(|node| node.visit(&mut visitor, &mut empty_ctx))
        .collect()
}

/// Removes whitespace from a parsed HTML AST.
pub fn remove_whitespaces(
    html_ast_with_errors: ParseTreeResult,
    preserve_significant_whitespace: bool,
) -> ParseTreeResult {
    let new_nodes =
        remove_whitespace_nodes(&html_ast_with_errors.root_nodes, preserve_significant_whitespace);
    ParseTreeResult::new(new_nodes, html_ast_with_errors.errors)
}
