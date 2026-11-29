//! Port of `@angular/compiler/src/i18n/i18n_parser.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/i18n/i18n_parser.ts`

use indexmap::IndexMap;

use crate::expression_parser::{Lexer as ExpressionLexer, Parser as ExpressionParser, serialize};
use crate::i18n::i18n_ast as i18n;
use crate::i18n::serializers::placeholder::PlaceholderRegistry;
use crate::ml_parser::ast as html;
use crate::ml_parser::html_tags::get_html_tag_definition;
use crate::ml_parser::tags::TagDefinition;
use crate::ml_parser::tokens::{Token, TokenType};
use crate::util::ParseSourceSpan;

/// Optional callback invoked when converting an HTML AST node into an i18n AST node.
pub type VisitNodeFn<'a> = &'a mut dyn FnMut(&html::Node, i18n::Node) -> i18n::Node;

/// Factory converting HTML AST nodes into an [`i18n::Message`].
pub struct I18nMessageFactory {
    expression_parser: ExpressionParser,
    retain_empty_tokens: bool,
    preserve_expression_whitespace: bool,
}

impl std::fmt::Debug for I18nMessageFactory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("I18nMessageFactory")
            .field("retain_empty_tokens", &self.retain_empty_tokens)
            .field(
                "preserve_expression_whitespace",
                &self.preserve_expression_whitespace,
            )
            .finish_non_exhaustive()
    }
}

/// Returns a factory converting HTML nodes to an i18n [`i18n::Message`].
pub fn create_i18n_message_factory(
    retain_empty_tokens: bool,
    preserve_expression_whitespace: bool,
) -> I18nMessageFactory {
    I18nMessageFactory {
        expression_parser: ExpressionParser::new(ExpressionLexer::new()),
        retain_empty_tokens,
        preserve_expression_whitespace,
    }
}

impl I18nMessageFactory {
    /// Converts `nodes` into an [`i18n::Message`].
    pub fn create_message(
        &self,
        nodes: &[html::Node],
        meaning: Option<&str>,
        description: Option<&str>,
        custom_id: Option<&str>,
        visit_node_fn: Option<VisitNodeFn<'_>>,
    ) -> i18n::Message {
        let mut noop = |_html: &html::Node, i18n_node: i18n::Node| i18n_node;
        let visit_fn: VisitNodeFn<'_> = match visit_node_fn {
            Some(f) => f,
            None => &mut noop,
        };

        let mut context = I18nMessageVisitorContext {
            is_icu: nodes.len() == 1 && matches!(nodes[0], html::Node::Expansion(_)),
            icu_depth: 0,
            placeholder_registry: PlaceholderRegistry::new(),
            placeholder_to_content: IndexMap::new(),
            placeholder_to_message: IndexMap::new(),
            visit_node_fn: visit_fn,
        };

        let i18n_nodes = self.visit_all(nodes, &mut context);

        i18n::Message::new(
            i18n_nodes,
            context.placeholder_to_content,
            context.placeholder_to_message,
            meaning.unwrap_or(""),
            description.unwrap_or(""),
            custom_id.unwrap_or(""),
        )
    }

    fn visit_all(
        &self,
        nodes: &[html::Node],
        context: &mut I18nMessageVisitorContext<'_>,
    ) -> Vec<i18n::Node> {
        let mut out = Vec::new();
        for node in nodes {
            if let Some(i18n_node) = self.visit_node(node, context) {
                out.push(i18n_node);
            }
        }
        out
    }

    fn visit_node(
        &self,
        html_node: &html::Node,
        context: &mut I18nMessageVisitorContext<'_>,
    ) -> Option<i18n::Node> {
        match html_node {
            html::Node::Element(el) => Some(self.visit_element_like(html_node, el, context)),
            html::Node::Attribute(attr) => Some(self.visit_attribute(html_node, attr, context)),
            html::Node::Text(text) => Some(self.visit_text(html_node, text, context)),
            html::Node::Expansion(icu) => Some(self.visit_expansion(html_node, icu, context)),
            html::Node::ExpansionCase(_) => unreachable!("ExpansionCase is handled by Expansion"),
            html::Node::Block(block) => Some(self.visit_block(html_node, block, context)),
            html::Node::BlockParameter(_) => unreachable!("BlockParameter is handled by Block"),
            html::Node::Comment(_)
            | html::Node::LetDeclaration(_)
            | html::Node::StartTagComment(_) => None,
        }
    }

    fn visit_attribute(
        &self,
        html_node: &html::Node,
        attribute: &html::Attribute,
        context: &mut I18nMessageVisitorContext<'_>,
    ) -> i18n::Node {
        let span = attribute
            .value_span
            .as_ref()
            .unwrap_or(&attribute.source_span);
        let node = match &attribute.value_tokens {
            None => i18n::Node::Text(i18n::Text::new(attribute.value.clone(), span.clone())),
            Some(tokens) if tokens.len() == 1 => {
                i18n::Node::Text(i18n::Text::new(attribute.value.clone(), span.clone()))
            }
            Some(tokens) => {
                self.visit_text_with_interpolation(tokens, span, context, attribute.i18n.as_ref())
            }
        };
        (context.visit_node_fn)(html_node, node)
    }

    fn visit_text(
        &self,
        html_node: &html::Node,
        text: &html::Text,
        context: &mut I18nMessageVisitorContext<'_>,
    ) -> i18n::Node {
        let node = if text.tokens.len() == 1 {
            i18n::Node::Text(i18n::Text::new(
                text.value.clone(),
                text.source_span.clone(),
            ))
        } else {
            self.visit_text_with_interpolation(
                &text.tokens,
                &text.source_span,
                context,
                text.i18n.as_ref(),
            )
        };
        (context.visit_node_fn)(html_node, node)
    }

    fn visit_expansion(
        &self,
        html_node: &html::Node,
        icu: &html::Expansion,
        context: &mut I18nMessageVisitorContext<'_>,
    ) -> i18n::Node {
        context.icu_depth += 1;
        let mut i18n_icu_cases = IndexMap::with_capacity(icu.cases.len());
        for caze in &icu.cases {
            let case_children = self.visit_all(&caze.expression, context);
            i18n_icu_cases.insert(
                caze.value.clone(),
                i18n::Node::Container(i18n::Container::new(
                    case_children,
                    caze.exp_source_span.clone(),
                )),
            );
        }
        context.icu_depth -= 1;

        let mut i18n_icu = i18n::Icu::new(
            icu.switch_value.clone(),
            icu.r#type.clone(),
            i18n_icu_cases,
            icu.source_span.clone(),
            None,
        );

        if context.is_icu || context.icu_depth > 0 {
            let exp_ph = context
                .placeholder_registry
                .get_unique_placeholder(&format!("VAR_{}", icu.r#type));
            i18n_icu.expression_placeholder = Some(exp_ph.clone());
            context.placeholder_to_content.insert(
                exp_ph,
                i18n::MessagePlaceholder::new(
                    icu.switch_value.clone(),
                    icu.switch_value_source_span.clone(),
                ),
            );
            return (context.visit_node_fn)(html_node, i18n::Node::Icu(i18n_icu));
        }

        let ph_name = context
            .placeholder_registry
            .get_placeholder_name("ICU", &icu.source_span.to_string());
        let sub_msg = self.create_message(std::slice::from_ref(html_node), None, None, None, None);
        context
            .placeholder_to_message
            .insert(ph_name.clone(), sub_msg);
        let node = i18n::Node::IcuPlaceholder(i18n::IcuPlaceholder::new(
            i18n_icu,
            ph_name,
            icu.source_span.clone(),
        ));
        (context.visit_node_fn)(html_node, node)
    }

    fn visit_block(
        &self,
        html_node: &html::Node,
        block: &html::Block,
        context: &mut I18nMessageVisitorContext<'_>,
    ) -> i18n::Node {
        let children = self.visit_all(&block.children, context);

        if block.name == "switch" {
            return i18n::Node::Container(i18n::Container::new(children, block.source_span.clone()));
        }

        let parameters: Vec<String> = block
            .parameters
            .iter()
            .map(|param| param.expression.clone())
            .collect();
        let start_ph_name = context
            .placeholder_registry
            .get_start_block_placeholder_name(&block.name, &parameters);
        let close_ph_name = context
            .placeholder_registry
            .get_close_block_placeholder_name(&block.name);

        context.placeholder_to_content.insert(
            start_ph_name.clone(),
            i18n::MessagePlaceholder::new(
                block.start_source_span.to_string(),
                block.start_source_span.clone(),
            ),
        );

        let close_text = block
            .end_source_span
            .as_ref()
            .map_or_else(|| "}".to_string(), ToString::to_string);
        let close_span = block
            .end_source_span
            .clone()
            .unwrap_or_else(|| block.source_span.clone());
        context.placeholder_to_content.insert(
            close_ph_name.clone(),
            i18n::MessagePlaceholder::new(close_text, close_span),
        );

        let node = i18n::Node::BlockPlaceholder(i18n::BlockPlaceholder::new(
            block.name.clone(),
            parameters,
            start_ph_name,
            close_ph_name,
            children,
            block.source_span.clone(),
            Some(block.start_source_span.clone()),
            block.end_source_span.clone(),
        ));
        (context.visit_node_fn)(html_node, node)
    }

    fn visit_element_like(
        &self,
        html_node: &html::Node,
        node: &html::Element,
        context: &mut I18nMessageVisitorContext<'_>,
    ) -> i18n::Node {
        let children = self.visit_all(&node.children, context);
        let mut attrs = IndexMap::with_capacity(node.attrs.len());
        for attr in &node.attrs {
            attrs.insert(attr.name.clone(), attr.value.clone());
        }

        let node_name = &node.name;
        let is_void = get_html_tag_definition(node_name).is_void();

        let start_ph_name = context
            .placeholder_registry
            .get_start_tag_placeholder_name(node_name, &attrs, is_void);
        context.placeholder_to_content.insert(
            start_ph_name.clone(),
            i18n::MessagePlaceholder::new(
                node.start_source_span.to_string(),
                node.start_source_span.clone(),
            ),
        );

        let mut close_ph_name = String::new();
        if !is_void {
            close_ph_name = context
                .placeholder_registry
                .get_close_tag_placeholder_name(node_name);
            context.placeholder_to_content.insert(
                close_ph_name.clone(),
                i18n::MessagePlaceholder::new(
                    format!("</{node_name}>"),
                    node.end_source_span
                        .clone()
                        .unwrap_or_else(|| node.source_span.clone()),
                ),
            );
        }

        let i18n_node = i18n::Node::TagPlaceholder(i18n::TagPlaceholder::new(
            node_name.clone(),
            attrs,
            start_ph_name,
            close_ph_name,
            children,
            is_void,
            node.source_span.clone(),
            Some(node.start_source_span.clone()),
            node.end_source_span.clone(),
        ));
        (context.visit_node_fn)(html_node, i18n_node)
    }

    fn visit_text_with_interpolation(
        &self,
        tokens: &[Token],
        source_span: &ParseSourceSpan,
        context: &mut I18nMessageVisitorContext<'_>,
        previous_i18n: Option<&i18n::I18nMeta>,
    ) -> i18n::Node {
        let mut nodes: Vec<i18n::Node> = Vec::new();
        let mut has_interpolation = false;

        for token in tokens {
            match token.token_type {
                TokenType::Interpolation | TokenType::AttrValueInterpolation => {
                    has_interpolation = true;
                    let start_marker = token.parts.first().map_or("", String::as_str);
                    let expression = token.parts.get(1).map_or("", String::as_str);
                    let end_marker = token.parts.get(2).map_or("", String::as_str);
                    let base_name =
                        extract_placeholder_name(expression).unwrap_or("INTERPOLATION");
                    let ph_name = context
                        .placeholder_registry
                        .get_placeholder_name(base_name, expression);

                    if self.preserve_expression_whitespace {
                        context.placeholder_to_content.insert(
                            ph_name.clone(),
                            i18n::MessagePlaceholder::new(
                                token.parts.join(""),
                                token.source_span.clone(),
                            ),
                        );
                        nodes.push(i18n::Node::Placeholder(i18n::Placeholder::new(
                            expression,
                            ph_name,
                            token.source_span.clone(),
                        )));
                    } else {
                        let normalized = self.normalize_expression(token);
                        context.placeholder_to_content.insert(
                            ph_name.clone(),
                            i18n::MessagePlaceholder::new(
                                format!("{start_marker}{normalized}{end_marker}"),
                                token.source_span.clone(),
                            ),
                        );
                        nodes.push(i18n::Node::Placeholder(i18n::Placeholder::new(
                            normalized,
                            ph_name,
                            token.source_span.clone(),
                        )));
                    }
                }
                _ => {
                    let part = token.parts.first().map_or("", String::as_str);
                    if !part.is_empty() || self.retain_empty_tokens {
                        if let Some(i18n::Node::Text(previous)) = nodes.last_mut() {
                            previous.value.push_str(part);
                            previous.source_span = ParseSourceSpan::with_full_start(
                                previous.source_span.start.clone(),
                                token.source_span.end.clone(),
                                previous.source_span.full_start.clone(),
                                previous.source_span.details.clone(),
                            );
                        } else {
                            nodes.push(i18n::Node::Text(i18n::Text::new(
                                part,
                                token.source_span.clone(),
                            )));
                        }
                    } else if self.retain_empty_tokens {
                        nodes.push(i18n::Node::Text(i18n::Text::new(
                            part,
                            token.source_span.clone(),
                        )));
                    }
                }
            }
        }

        if has_interpolation {
            reuse_previous_source_spans(&mut nodes, previous_i18n);
            i18n::Node::Container(i18n::Container::new(nodes, source_span.clone()))
        } else {
            nodes.into_iter().next().unwrap_or_else(|| {
                i18n::Node::Text(i18n::Text::new(String::new(), source_span.clone()))
            })
        }
    }

    fn normalize_expression(&self, token: &Token) -> String {
        let expression = token.parts.get(1).map_or("", String::as_str);
        let expr = self.expression_parser.parse_binding(
            expression,
            &token.source_span,
            token.source_span.start.offset,
        );
        serialize(&expr)
    }
}

struct I18nMessageVisitorContext<'a> {
    is_icu: bool,
    icu_depth: usize,
    placeholder_registry: PlaceholderRegistry,
    placeholder_to_content: IndexMap<String, i18n::MessagePlaceholder>,
    placeholder_to_message: IndexMap<String, i18n::Message>,
    visit_node_fn: VisitNodeFn<'a>,
}

/// Re-use the source-spans from `previous_i18n` metadata for `nodes`.
fn reuse_previous_source_spans(
    nodes: &mut [i18n::Node],
    previous_i18n: Option<&i18n::I18nMeta>,
) {
    let prev_node = match previous_i18n {
        Some(i18n::I18nMeta::Message(msg)) => {
            assert_single_container_message(msg);
            Some(&msg.nodes[0])
        }
        Some(i18n::I18nMeta::Node(n)) => Some(&**n),
        None => None,
    };

    if let Some(i18n::Node::Container(container)) = prev_node {
        assert_equivalent_nodes(&container.children, nodes);
        for (node, prev) in nodes.iter_mut().zip(container.children.iter()) {
            *node.source_span_mut() = prev.source_span().clone();
        }
    }
}

fn assert_single_container_message(message: &i18n::Message) {
    assert!(
        message.nodes.len() == 1 && matches!(message.nodes[0], i18n::Node::Container(_)),
        "Unexpected previous i18n message - expected it to consist of only a single `Container` node."
    );
}

fn assert_equivalent_nodes(previous_nodes: &[i18n::Node], nodes: &[i18n::Node]) {
    if previous_nodes.len() != nodes.len() {
        let first_pass = previous_nodes
            .iter()
            .map(|n| format!("\"{}\"", n.source_span()))
            .collect::<Vec<_>>()
            .join("\n");
        let second_pass = nodes
            .iter()
            .map(|n| format!("\"{}\"", n.source_span()))
            .collect::<Vec<_>>()
            .join("\n");
        panic!(
            "The number of i18n message children changed between first and second pass.\n\n\
             First pass ({} tokens):\n{first_pass}\n\n\
             Second pass ({} tokens):\n{second_pass}",
            previous_nodes.len(),
            nodes.len()
        );
    }
    if previous_nodes
        .iter()
        .zip(nodes.iter())
        .any(|(a, b)| std::mem::discriminant(a) != std::mem::discriminant(b))
    {
        panic!("The types of the i18n message children changed between first and second pass.");
    }
}

/// Port of `_CUSTOM_PH_EXP = /\/\/[\s\S]*i18n[\s\S]*\([\s\S]*ph[\s\S]*=[\s\S]*("|')([\s\S]*?)\1[\s\S]*\)/g`
fn extract_placeholder_name(input: &str) -> Option<&str> {
    let mut search_from = 0;
    while let Some(rel_comment) = input[search_from..].find("//") {
        let after_comment = search_from + rel_comment + 2;
        if let Some(found) = match_after_comment(&input[after_comment..]) {
            return if found.is_empty() { None } else { Some(found) };
        }
        search_from = after_comment;
    }
    None
}

fn match_after_comment(s: &str) -> Option<&str> {
    for (i18n_pos, _) in s.rmatch_indices("i18n") {
        let after_i18n = &s[i18n_pos + 4..];
        for (lparen_pos, _) in after_i18n.rmatch_indices('(') {
            let after_lparen = &after_i18n[lparen_pos + 1..];
            for (ph_pos, _) in after_lparen.rmatch_indices("ph") {
                let after_ph = &after_lparen[ph_pos + 2..];
                for (eq_pos, _) in after_ph.rmatch_indices('=') {
                    let after_eq = &after_ph[eq_pos + 1..];
                    for (q_pos, ch) in after_eq
                        .char_indices()
                        .rev()
                        .filter(|&(_, c)| c == '"' || c == '\'')
                    {
                        let after_open_q = &after_eq[q_pos + 1..];
                        for (close_q_pos, _) in after_open_q.match_indices(ch) {
                            let after_close_q = &after_open_q[close_q_pos + 1..];
                            if after_close_q.contains(')') {
                                return Some(&after_open_q[..close_q_pos]);
                            }
                        }
                    }
                }
            }
        }
    }
    None
}
