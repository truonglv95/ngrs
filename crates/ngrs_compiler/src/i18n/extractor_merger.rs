//! Port of `@angular/compiler/src/i18n/extractor_merger.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/i18n/extractor_merger.ts`

use std::collections::HashMap;
use std::hash::BuildHasher;

use indexmap::IndexMap;

use crate::i18n::i18n_ast as i18n;
use crate::i18n::i18n_parser::{I18nMessageFactory, create_i18n_message_factory};
use crate::i18n::translation_bundle::TranslationBundle;
use crate::ml_parser::ast as html;
use crate::ml_parser::parser::ParseTreeResult;
use crate::ml_parser::tokens::TokenType;
use crate::util::ParseError;

const I18N_ATTR: &str = "i18n";
const I18N_ATTR_PREFIX: &str = "i18n-";
const MEANING_SEPARATOR: char = '|';
const ID_SEPARATOR: &str = "@@";

/// Result of extracting translatable messages from an HTML AST.
#[derive(Debug, Clone)]
pub struct ExtractionResult {
    pub messages: Vec<i18n::Message>,
    pub errors: Vec<ParseError>,
}

impl ExtractionResult {
    pub fn new(messages: Vec<i18n::Message>, errors: Vec<ParseError>) -> Self {
        Self { messages, errors }
    }
}

/// Extract translatable messages from an HTML AST.
pub fn extract_messages<S: BuildHasher>(
    nodes: &[html::Node],
    implicit_tags: &[String],
    implicit_attrs: &HashMap<String, Vec<String>, S>,
    preserve_significant_whitespace: bool,
) -> ExtractionResult {
    let mut visitor = ExtractorMergerVisitor::new(
        implicit_tags,
        implicit_attrs,
        preserve_significant_whitespace,
    );
    visitor.extract(nodes)
}

/// Merge translated messages from `translations` into an HTML AST.
pub fn merge_translations<S: BuildHasher>(
    nodes: &[html::Node],
    translations: &TranslationBundle,
    implicit_tags: &[String],
    implicit_attrs: &HashMap<String, Vec<String>, S>,
) -> ParseTreeResult {
    let mut visitor = ExtractorMergerVisitor::new(implicit_tags, implicit_attrs, true);
    visitor.merge(nodes, translations)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum VisitorMode {
    Extract,
    Merge,
}

struct ParsedMeta {
    meaning: String,
    description: String,
    id: String,
}

struct ExtractorMergerVisitor<'a, S: BuildHasher> {
    implicit_tags: &'a [String],
    implicit_attrs: &'a HashMap<String, Vec<String>, S>,
    preserve_significant_whitespace: bool,

    depth: usize,
    in_i18n_node: bool,
    in_implicit_node: bool,

    in_i18n_block: bool,
    block_meaning_and_desc: String,
    block_children: Vec<html::Node>,
    block_start_depth: usize,

    in_icu: bool,
    msg_count_at_section_start: Option<usize>,
    errors: Vec<ParseError>,
    mode: VisitorMode,

    messages: Vec<i18n::Message>,
    translations: Option<&'a TranslationBundle>,
    create_i18n_message: I18nMessageFactory,
}

impl<'a, S: BuildHasher> ExtractorMergerVisitor<'a, S> {
    fn new(
        implicit_tags: &'a [String],
        implicit_attrs: &'a HashMap<String, Vec<String>, S>,
        preserve_significant_whitespace: bool,
    ) -> Self {
        Self {
            implicit_tags,
            implicit_attrs,
            preserve_significant_whitespace,
            depth: 0,
            in_i18n_node: false,
            in_implicit_node: false,
            in_i18n_block: false,
            block_meaning_and_desc: String::new(),
            block_children: Vec::new(),
            block_start_depth: 0,
            in_icu: false,
            msg_count_at_section_start: None,
            errors: Vec::new(),
            mode: VisitorMode::Extract,
            messages: Vec::new(),
            translations: None,
            create_i18n_message: create_i18n_message_factory(
                !preserve_significant_whitespace,
                preserve_significant_whitespace,
            ),
        }
    }

    fn init(&mut self, mode: VisitorMode) {
        self.mode = mode;
        self.in_i18n_block = false;
        self.in_i18n_node = false;
        self.depth = 0;
        self.in_icu = false;
        self.msg_count_at_section_start = None;
        self.errors.clear();
        self.messages.clear();
        self.in_implicit_node = false;
        self.create_i18n_message = create_i18n_message_factory(
            !self.preserve_significant_whitespace,
            self.preserve_significant_whitespace,
        );
    }

    fn extract(&mut self, nodes: &[html::Node]) -> ExtractionResult {
        self.init(VisitorMode::Extract);

        for node in nodes {
            self.visit_node(node);
        }

        if self.in_i18n_block
            && let Some(last) = nodes.last()
        {
            self.report_error(last, "Unclosed block");
        }

        ExtractionResult::new(
            std::mem::take(&mut self.messages),
            std::mem::take(&mut self.errors),
        )
    }

    fn merge(&mut self, nodes: &[html::Node], translations: &'a TranslationBundle) -> ParseTreeResult {
        self.init(VisitorMode::Merge);
        self.translations = Some(translations);

        // Mirror Angular's fake `<wrapper>` element around root nodes.
        self.depth += 1;
        let child_nodes = self.merge_child_list(nodes);
        self.depth -= 1;

        if self.in_i18n_block
            && let Some(last) = nodes.last()
        {
            self.report_error(last, "Unclosed block");
        }

        ParseTreeResult::new(child_nodes, std::mem::take(&mut self.errors))
    }

    fn merge_child_list(&mut self, visit_nodes: &[html::Node]) -> Vec<html::Node> {
        let mut child_nodes = Vec::new();
        for child in visit_nodes {
            let visited = self.visit_node(child);
            if !visited.is_empty() && !self.is_in_translatable_section() {
                child_nodes.extend(visited);
            }
        }
        child_nodes
    }

    fn visit_all(&mut self, nodes: &[html::Node]) -> Vec<html::Node> {
        let mut out = Vec::new();
        for node in nodes {
            out.extend(self.visit_node(node));
        }
        out
    }

    fn visit_node(&mut self, node: &html::Node) -> Vec<html::Node> {
        match node {
            html::Node::Element(el) => self
                .visit_element_like(node, el)
                .into_iter()
                .collect(),
            html::Node::Text(text) => vec![self.visit_text(node, text)],
            html::Node::Comment(comment) => self.visit_comment(node, comment),
            html::Node::Expansion(icu) => vec![html::Node::Expansion(self.visit_expansion(node, icu))],
            html::Node::ExpansionCase(c) => self
                .visit_expansion_case(c)
                .map(html::Node::ExpansionCase)
                .into_iter()
                .collect(),
            html::Node::Block(block) => self.visit_block(block),
            html::Node::LetDeclaration(decl) => {
                if self.mode == VisitorMode::Merge {
                    vec![html::Node::LetDeclaration(decl.clone())]
                } else {
                    Vec::new()
                }
            }
            html::Node::Attribute(_) => {
                unreachable!("Attributes are visited via visit_attributes_of")
            }
            html::Node::BlockParameter(_) | html::Node::StartTagComment(_) => Vec::new(),
        }
    }

    fn visit_expansion_case(&mut self, icu_case: &html::ExpansionCase) -> Option<html::ExpansionCase> {
        let expression = self.visit_all(&icu_case.expression);
        if self.mode == VisitorMode::Merge {
            Some(html::ExpansionCase {
                value: icu_case.value.clone(),
                expression,
                source_span: icu_case.source_span.clone(),
                value_source_span: icu_case.value_source_span.clone(),
                exp_source_span: icu_case.exp_source_span.clone(),
            })
        } else {
            None
        }
    }

    fn visit_expansion(&mut self, html_node: &html::Node, icu: &html::Expansion) -> html::Expansion {
        self.maybe_add_block_children(html_node);

        let was_in_icu = self.in_icu;

        if !self.in_icu {
            if self.is_in_translatable_section() {
                self.add_message(std::slice::from_ref(html_node), None);
            }
            self.in_icu = true;
        }

        let mut merged_cases = Vec::with_capacity(icu.cases.len());
        for c in &icu.cases {
            if let Some(mc) = self.visit_expansion_case(c) {
                merged_cases.push(mc);
            }
        }

        self.in_icu = was_in_icu;

        if self.mode == VisitorMode::Merge {
            html::Expansion {
                switch_value: icu.switch_value.clone(),
                r#type: icu.r#type.clone(),
                cases: merged_cases,
                source_span: icu.source_span.clone(),
                switch_value_source_span: icu.switch_value_source_span.clone(),
                i18n: None,
            }
        } else {
            icu.clone()
        }
    }

    fn visit_comment(&mut self, html_node: &html::Node, comment: &html::Comment) -> Vec<html::Node> {
        let is_opening = is_opening_comment(comment);

        if is_opening && self.is_in_translatable_section() {
            self.report_error(
                html_node,
                "Could not start a block inside a translatable section",
            );
            return Vec::new();
        }

        let is_closing = is_closing_comment(comment);

        if is_closing && !self.in_i18n_block {
            self.report_error(html_node, "Trying to close an unopened block");
            return Vec::new();
        }

        if !self.in_i18n_node && !self.in_icu {
            if !self.in_i18n_block {
                if is_opening {
                    self.in_i18n_block = true;
                    self.block_start_depth = self.depth;
                    self.block_children.clear();
                    let raw = comment.value.as_deref().unwrap_or("");
                    let stripped = raw
                        .strip_prefix("i18n:")
                        .or_else(|| raw.strip_prefix("i18n"))
                        .unwrap_or(raw)
                        .trim();
                    self.block_meaning_and_desc = stripped.to_string();
                    self.open_translatable_section(html_node);
                }
            } else if is_closing {
                if self.depth == self.block_start_depth {
                    let block_children = std::mem::take(&mut self.block_children);
                    let block_meta = self.block_meaning_and_desc.clone();
                    self.close_translatable_section(html_node, &block_children);
                    self.in_i18n_block = false;
                    let message = self.add_message(&block_children, Some(&block_meta));
                    if self.mode == VisitorMode::Merge {
                        let nodes = self
                            .translate_message(html_node, message.as_ref())
                            .unwrap_or(block_children);
                        return self.visit_all(&nodes);
                    }
                    return Vec::new();
                }
                self.report_error(
                    html_node,
                    "I18N blocks should not cross element boundaries",
                );
                return Vec::new();
            }
        }

        Vec::new()
    }

    fn visit_text(&mut self, html_node: &html::Node, _text: &html::Text) -> html::Node {
        if self.is_in_translatable_section() {
            self.maybe_add_block_children(html_node);
        }
        html_node.clone()
    }

    fn visit_block(&mut self, block: &html::Block) -> Vec<html::Node> {
        if self.mode == VisitorMode::Extract {
            self.visit_all(&block.children);
            Vec::new()
        } else {
            self.depth += 1;
            let children = self.merge_child_list(&block.children);
            self.depth -= 1;
            vec![html::Node::Block(html::Block {
                name: block.name.clone(),
                parameters: block.parameters.clone(),
                children,
                source_span: block.source_span.clone(),
                name_span: block.name_span.clone(),
                start_source_span: block.start_source_span.clone(),
                end_source_span: block.end_source_span.clone(),
                i18n: None,
            })]
        }
    }

    fn visit_element_like(
        &mut self,
        html_node: &html::Node,
        node: &html::Element,
    ) -> Option<html::Node> {
        self.maybe_add_block_children(html_node);
        self.depth += 1;
        let was_in_i18n_node = self.in_i18n_node;
        let was_in_implicit_node = self.in_implicit_node;
        let mut child_nodes: Vec<html::Node> = Vec::new();
        let mut translated_child_nodes: Option<Vec<html::Node>> = None;

        let node_name = &node.name;
        let i18n_attr = get_i18n_attr(node);
        let i18n_meta = i18n_attr.map_or("", |a| a.value.as_str());
        let is_implicit = self.implicit_tags.iter().any(|tag| tag == node_name)
            && !self.in_icu
            && !self.is_in_translatable_section();
        let is_top_level_implicit = !was_in_implicit_node && is_implicit;
        self.in_implicit_node = was_in_implicit_node || is_implicit;

        if !self.is_in_translatable_section() && !self.in_icu {
            if i18n_attr.is_some() || is_top_level_implicit {
                self.in_i18n_node = true;
                let message = self.add_message(&node.children, Some(i18n_meta));
                translated_child_nodes = self.translate_message(html_node, message.as_ref());
            }

            if self.mode == VisitorMode::Extract {
                let is_translatable = i18n_attr.is_some() || is_top_level_implicit;
                if is_translatable {
                    self.open_translatable_section(html_node);
                }
                self.visit_all(&node.children);
                if is_translatable {
                    self.close_translatable_section(html_node, &node.children);
                }
            }
        } else {
            if i18n_attr.is_some() || is_top_level_implicit {
                self.report_error(
                    html_node,
                    "Could not mark an element as translatable inside a translatable section",
                );
            }

            if self.mode == VisitorMode::Extract {
                self.visit_all(&node.children);
            }
        }

        if self.mode == VisitorMode::Merge {
            let visit_nodes = translated_child_nodes.as_deref().unwrap_or(&node.children);
            child_nodes = self.merge_child_list(visit_nodes);
        }

        self.visit_attributes_of(node);

        self.depth -= 1;
        self.in_i18n_node = was_in_i18n_node;
        self.in_implicit_node = was_in_implicit_node;

        if self.mode == VisitorMode::Merge {
            let translated_attrs = self.translate_attributes(html_node, node);
            Some(html::Node::Element(html::Element {
                name: node.name.clone(),
                attrs: translated_attrs,
                children: child_nodes,
                is_self_closing: node.is_self_closing,
                source_span: node.source_span.clone(),
                start_source_span: node.start_source_span.clone(),
                end_source_span: node.end_source_span.clone(),
                is_void: node.is_void,
                i18n: None,
                comments: node.comments.clone(),
            }))
        } else {
            None
        }
    }

    fn visit_attributes_of(&mut self, el: &html::Element) {
        let mut explicit_attr_name_to_value: IndexMap<&str, &str> = IndexMap::new();
        let implicit_attr_names = self
            .implicit_attrs
            .get(&el.name)
            .map_or(&[][..], Vec::as_slice);

        for attr in &el.attrs {
            if let Some(target_name) = attr.name.strip_prefix(I18N_ATTR_PREFIX) {
                explicit_attr_name_to_value.insert(target_name, attr.value.as_str());
            }
        }

        for attr in &el.attrs {
            if let Some(&meta_val) = explicit_attr_name_to_value.get(attr.name.as_str()) {
                self.add_message(&[html::Node::Attribute(attr.clone())], Some(meta_val));
            } else if implicit_attr_names.iter().any(|name| name == &attr.name) {
                self.add_message(&[html::Node::Attribute(attr.clone())], None);
            }
        }
    }

    fn add_message(&mut self, ast: &[html::Node], msg_meta: Option<&str>) -> Option<i18n::Message> {
        if ast.is_empty()
            || is_empty_attribute_value(ast)
            || is_placeholder_only_attribute_value(ast)
            || is_placeholder_only_message(ast)
        {
            return None;
        }

        let ParsedMeta {
            meaning,
            description,
            id,
        } = parse_message_meta(msg_meta);
        let message = self.create_i18n_message.create_message(
            ast,
            Some(&meaning),
            Some(&description),
            Some(&id),
            None,
        );
        self.messages.push(message.clone());
        Some(message)
    }

    fn translate_message(
        &mut self,
        el: &html::Node,
        message: Option<&i18n::Message>,
    ) -> Option<Vec<html::Node>> {
        if let (Some(msg), VisitorMode::Merge, Some(translations)) =
            (message, self.mode, self.translations)
        {
            if let Ok(nodes) = translations.get(msg) {
                Some(nodes)
            } else {
                let id = translations.digest(msg);
                self.report_error(
                    el,
                    format!("Translation unavailable for message id=\"{id}\""),
                );
                Some(Vec::new())
            }
        } else {
            None
        }
    }

    fn translate_attributes(
        &mut self,
        el_node: &html::Node,
        node: &html::Element,
    ) -> Vec<html::Attribute> {
        let mut i18n_parsed_meta: HashMap<&str, ParsedMeta> = HashMap::new();
        for attr in &node.attrs {
            if let Some(target_name) = attr.name.strip_prefix(I18N_ATTR_PREFIX) {
                i18n_parsed_meta.insert(target_name, parse_message_meta(Some(&attr.value)));
            }
        }
        let implicit_attr_names = self
            .implicit_attrs
            .get(&node.name)
            .map_or(&[][..], Vec::as_slice);

        let mut translated_attributes = Vec::new();

        for attr in &node.attrs {
            if attr.name == I18N_ATTR || attr.name.starts_with(I18N_ATTR_PREFIX) {
                continue;
            }

            let meta_opt = i18n_parsed_meta.get(attr.name.as_str()).cloned_meta().or_else(|| {
                if implicit_attr_names.iter().any(|n| n == &attr.name) {
                    Some(parse_message_meta(None))
                } else {
                    None
                }
            });

            if !attr.value.is_empty()
                && let Some(ParsedMeta {
                    meaning,
                    description,
                    id,
                }) = meta_opt
            {
                let message = self.create_i18n_message.create_message(
                    &[html::Node::Attribute(attr.clone())],
                    Some(&meaning),
                    Some(&description),
                    Some(&id),
                    None,
                );
                if let Some(translations) = self.translations {
                    if let Ok(nodes) = translations.get(&message) {
                        if nodes.is_empty() {
                            translated_attributes.push(html::Attribute {
                                name: attr.name.clone(),
                                value: String::new(),
                                source_span: attr.source_span.clone(),
                                key_span: None,
                                value_span: None,
                                value_tokens: None,
                                i18n: None,
                            });
                        } else if let html::Node::Text(text_node) = &nodes[0] {
                            translated_attributes.push(html::Attribute {
                                name: attr.name.clone(),
                                value: text_node.value.clone(),
                                source_span: attr.source_span.clone(),
                                key_span: None,
                                value_span: None,
                                value_tokens: None,
                                i18n: None,
                            });
                        } else {
                            let msg_id = if id.is_empty() {
                                translations.digest(&message)
                            } else {
                                id
                            };
                            self.report_error(
                                el_node,
                                format!(
                                    "Unexpected translation for attribute \"{}\" (id=\"{msg_id}\")",
                                    attr.name
                                ),
                            );
                        }
                    } else {
                        let msg_id = if id.is_empty() {
                            translations.digest(&message)
                        } else {
                            id
                        };
                        self.report_error(
                            el_node,
                            format!(
                                "Translation unavailable for attribute \"{}\" (id=\"{msg_id}\")",
                                attr.name
                            ),
                        );
                    }
                }
            } else {
                translated_attributes.push(attr.clone());
            }
        }

        translated_attributes
    }

    fn maybe_add_block_children(&mut self, node: &html::Node) {
        if self.in_i18n_block && !self.in_icu && self.depth == self.block_start_depth {
            self.block_children.push(node.clone());
        }
    }

    fn open_translatable_section(&mut self, node: &html::Node) {
        if self.is_in_translatable_section() {
            self.report_error(node, "Unexpected section start");
        } else {
            self.msg_count_at_section_start = Some(self.messages.len());
        }
    }

    fn is_in_translatable_section(&self) -> bool {
        self.msg_count_at_section_start.is_some()
    }

    fn close_translatable_section(&mut self, node: &html::Node, direct_children: &[html::Node]) {
        let Some(start_index) = self.msg_count_at_section_start else {
            self.report_error(node, "Unexpected section end");
            return;
        };

        let significant_children = direct_children
            .iter()
            .filter(|n| !matches!(n, html::Node::Comment(_)))
            .count();

        if significant_children == 1 {
            for i in (start_index..self.messages.len()).rev() {
                let ast = &self.messages[i].nodes;
                if !(ast.len() == 1 && matches!(ast[0], i18n::Node::Text(_))) {
                    self.messages.remove(i);
                    break;
                }
            }
        }

        self.msg_count_at_section_start = None;
    }

    fn report_error(&mut self, node: &html::Node, msg: impl Into<String>) {
        self.errors
            .push(ParseError::new(node.source_span().clone(), msg));
    }
}

trait ClonedMeta {
    fn cloned_meta(self) -> Option<ParsedMeta>;
}

impl ClonedMeta for Option<&ParsedMeta> {
    fn cloned_meta(self) -> Option<ParsedMeta> {
        self.map(|m| ParsedMeta {
            meaning: m.meaning.clone(),
            description: m.description.clone(),
            id: m.id.clone(),
        })
    }
}

fn is_opening_comment(comment: &html::Comment) -> bool {
    comment
        .value
        .as_deref()
        .is_some_and(|v| v.starts_with("i18n"))
}

fn is_closing_comment(comment: &html::Comment) -> bool {
    comment.value.as_deref() == Some("/i18n")
}

fn get_i18n_attr(el: &html::Element) -> Option<&html::Attribute> {
    el.attrs.iter().find(|attr| attr.name == I18N_ATTR)
}

fn parse_message_meta(i18n_meta: Option<&str>) -> ParsedMeta {
    let Some(meta) = i18n_meta.filter(|s| !s.is_empty()) else {
        return ParsedMeta {
            meaning: String::new(),
            description: String::new(),
            id: String::new(),
        };
    };

    let (meaning_and_desc, id) = match meta.find(ID_SEPARATOR) {
        Some(id_idx) => (&meta[..id_idx], &meta[id_idx + ID_SEPARATOR.len()..]),
        None => (meta, ""),
    };

    let (meaning, description) = match meta.find(MEANING_SEPARATOR) {
        Some(desc_idx) => {
            let split_at = desc_idx.min(meaning_and_desc.len());
            let after = (desc_idx + 1).min(meaning_and_desc.len());
            (&meaning_and_desc[..split_at], &meaning_and_desc[after..])
        }
        None => ("", meaning_and_desc),
    };

    ParsedMeta {
        meaning: meaning.to_string(),
        description: description.to_string(),
        id: id.trim().to_string(),
    }
}

fn is_empty_attribute_value(ast: &[html::Node]) -> bool {
    if ast.len() != 1 {
        return false;
    }
    match &ast[0] {
        html::Node::Attribute(attr) => attr.value.trim().is_empty(),
        _ => false,
    }
}

fn is_placeholder_only_attribute_value(ast: &[html::Node]) -> bool {
    if ast.len() != 1 {
        return false;
    }
    let html::Node::Attribute(attr) = &ast[0] else {
        return false;
    };
    let tokens = attr.value_tokens.as_deref().unwrap_or(&[]);
    let interpolations = tokens
        .iter()
        .filter(|t| t.token_type == TokenType::AttrValueInterpolation)
        .count();
    let plain_text_non_empty = tokens
        .iter()
        .filter(|t| t.token_type == TokenType::AttrValueText)
        .any(|t| t.parts.first().is_some_and(|p| !p.trim().is_empty()));
    interpolations == 1 && !plain_text_non_empty
}

fn is_placeholder_only_message(ast: &[html::Node]) -> bool {
    if ast.len() != 1 {
        return false;
    }
    let html::Node::Text(text) = &ast[0] else {
        return false;
    };
    let interpolations = text
        .tokens
        .iter()
        .filter(|t| t.token_type == TokenType::Interpolation)
        .count();
    let plain_text_non_empty = text
        .tokens
        .iter()
        .filter(|t| t.token_type == TokenType::Text)
        .any(|t| t.parts.first().is_some_and(|p| !p.trim().is_empty()));
    interpolations == 1 && !plain_text_non_empty
}
