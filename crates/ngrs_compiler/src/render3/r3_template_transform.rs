//! Port of `@angular/compiler/src/render3/r3_template_transform.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/r3_template_transform.ts`

use std::collections::HashMap;

use indexmap::IndexMap;

use crate::expression_parser::ast::{
    AST, BindingType, ParsedEvent, ParsedProperty, ParsedVariable,
};
use crate::i18n::i18n_ast::I18nMeta;
use crate::ml_parser::ast as html;
use crate::ml_parser::html_whitespaces::replace_ngsp;
use crate::ml_parser::tags::{is_ng_template, split_ns_name};
use crate::ml_parser::tokens::Token as MlToken;
use crate::render3::r3_ast::{
    BoundAttribute, BoundEvent, BoundText, Comment, Content, Element, HtmlToR3Visitor, Icu,
    IcuPlaceholderValue, LetDeclaration, Node, Reference, Template, TemplateAttr, Text,
    TextAttribute, UnknownBlock, Variable,
};
use crate::render3::r3_boundaries::{create_boundary_block, is_connected_boundary_error_block};
use crate::render3::r3_content_blocks::create_content_block;
use crate::render3::r3_control_flow::{
    create_for_loop, create_if_block, create_switch_block, is_connected_for_loop_block,
    is_connected_if_loop_block,
};
use crate::render3::r3_deferred_blocks::{create_deferred_block, is_connected_defer_loop_block};
use crate::render3::view::i18n::util::I18N_ICU_VAR_PREFIX;
use crate::style_url_resolver::is_style_url_resolvable;
use crate::template_parser::binding_parser::{BindingParser, MatchableAttr};
use crate::template_parser::template_preparser::{PreparsedElementType, preparse_element};
use crate::util::{ParseError, ParseErrorLevel, ParseSourceSpan};

const TEMPLATE_ATTR_PREFIX: &str = "*";

/// Checks whether `meta` represents the root of an i18n message (`meta instanceof i18n.Message`).
#[inline]
pub fn is_i18n_root_node(meta: Option<&I18nMeta>) -> bool {
    matches!(meta, Some(I18nMeta::Message(_)))
}

/// Options controlling HTML AST to Render3 AST transformation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Render3ParseOptions {
    pub collect_comment_nodes: bool,
}

/// Result of the HTML AST to Render3 AST transformation.
#[derive(Debug, Clone)]
pub struct Render3ParseResult {
    pub nodes: Vec<Node>,
    pub errors: Vec<ParseError>,
    pub styles: Vec<String>,
    pub style_urls: Vec<String>,
    pub ng_content_selectors: Vec<String>,
    pub comment_nodes: Option<Vec<Comment>>,
}

/// Transforms a slice of HTML [`html::Node`]s into Render3 AST [`Node`]s.
pub fn html_ast_to_render3_ast(
    html_nodes: &[html::Node],
    binding_parser: &mut BindingParser<'_>,
    options: Render3ParseOptions,
) -> Render3ParseResult {
    let mut transformer = HtmlAstToIvyAst::new(options);
    let ivy_nodes = transformer.visit_nodes(html_nodes, binding_parser);

    let mut all_errors = binding_parser.errors.clone();
    all_errors.extend(transformer.errors);

    let comment_nodes = options
        .collect_comment_nodes
        .then_some(transformer.comment_nodes);

    Render3ParseResult {
        nodes: ivy_nodes,
        errors: all_errors,
        styles: transformer.styles,
        style_urls: transformer.style_urls,
        ng_content_selectors: transformer.ng_content_selectors,
        comment_nodes,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BindPrefixKind {
    Bind,
    Let,
    Ref,
    On,
    Bindon,
    At,
}

/// Matches `/^(?:(bind-)|(let-)|(ref-|#)|(on-)|(bindon-)|(@))(.*)$/`.
fn match_bind_name(name: &str) -> Option<(BindPrefixKind, &str, &str)> {
    if let Some(rest) = name.strip_prefix("bindon-") {
        Some((BindPrefixKind::Bindon, "bindon-", rest))
    } else if let Some(rest) = name.strip_prefix("bind-") {
        Some((BindPrefixKind::Bind, "bind-", rest))
    } else if let Some(rest) = name.strip_prefix("let-") {
        Some((BindPrefixKind::Let, "let-", rest))
    } else if let Some(rest) = name.strip_prefix("ref-") {
        Some((BindPrefixKind::Ref, "ref-", rest))
    } else if let Some(rest) = name.strip_prefix('#') {
        Some((BindPrefixKind::Ref, "#", rest))
    } else if let Some(rest) = name.strip_prefix("on-") {
        Some((BindPrefixKind::On, "on-", rest))
    } else if let Some(rest) = name.strip_prefix('@') {
        Some((BindPrefixKind::At, "@", rest))
    } else {
        None
    }
}

enum ParsedElementNode {
    Content(Content),
    Template(Template),
    Element(Element),
}

impl ParsedElementNode {
    fn into_node(self) -> Node {
        match self {
            Self::Content(c) => Node::Content(c),
            Self::Template(t) => Node::Template(t),
            Self::Element(e) => Node::Element(e),
        }
    }

    fn source_span(&self) -> &ParseSourceSpan {
        match self {
            Self::Content(c) => &c.source_span,
            Self::Template(t) => &t.source_span,
            Self::Element(e) => &e.source_span,
        }
    }

    fn start_source_span(&self) -> &ParseSourceSpan {
        match self {
            Self::Content(c) => &c.start_source_span,
            Self::Template(t) => &t.start_source_span,
            Self::Element(e) => &e.start_source_span,
        }
    }

    fn end_source_span(&self) -> Option<ParseSourceSpan> {
        match self {
            Self::Content(c) => c.end_source_span.clone(),
            Self::Template(t) => t.end_source_span.clone(),
            Self::Element(e) => e.end_source_span.clone(),
        }
    }

    fn i18n(&self) -> Option<I18nMeta> {
        match self {
            Self::Content(c) => c.i18n.clone(),
            Self::Template(t) => t.i18n.clone(),
            Self::Element(e) => e.i18n.clone(),
        }
    }

    fn tag_name_for_wrapper(&self) -> Option<String> {
        match self {
            Self::Template(_) => None,
            Self::Content(c) => Some(c.name.clone()),
            Self::Element(e) => Some(e.name.clone()),
        }
    }
}

struct PreparedAttributes {
    attributes: Vec<TextAttribute>,
    bound_events: Vec<BoundEvent>,
    references: Vec<Reference>,
    variables: Vec<Variable>,
    template_variables: Vec<Variable>,
    element_has_inline_template: bool,
    parsed_properties: Vec<ParsedProperty>,
    template_parsed_properties: Vec<ParsedProperty>,
    i18n_attrs_meta: Option<HashMap<String, I18nMeta>>,
}

struct HtmlAstToIvyAst {
    options: Render3ParseOptions,
    errors: Vec<ParseError>,
    styles: Vec<String>,
    style_urls: Vec<String>,
    ng_content_selectors: Vec<String>,
    comment_nodes: Vec<Comment>,
    in_i18n_block: bool,
}

impl HtmlToR3Visitor for HtmlAstToIvyAst {
    fn visit_nodes(
        &mut self,
        nodes: &[html::Node],
        binding_parser: &mut BindingParser<'_>,
    ) -> Vec<Node> {
        let mut out = Vec::with_capacity(nodes.len());
        let mut processed: smallvec::SmallVec<[bool; 32]> =
            smallvec::smallvec![false; nodes.len()];

        for i in 0..nodes.len() {
            if processed[i] {
                continue;
            }
            let maybe_node = match &nodes[i] {
                html::Node::Element(el) => self.visit_element(el, binding_parser),
                html::Node::Attribute(attr) => Some(Node::TextAttribute(self.visit_attribute(attr))),
                html::Node::Text(text) => Some(self.visit_text_node(text, binding_parser)),
                html::Node::Comment(comment) => {
                    self.visit_comment(comment);
                    None
                }
                html::Node::StartTagComment(comment) => {
                    self.visit_start_tag_comment(comment);
                    None
                }
                html::Node::Expansion(expansion) => {
                    self.visit_expansion(expansion, binding_parser).map(Node::Icu)
                }
                html::Node::ExpansionCase(_) | html::Node::BlockParameter(_) => None,
                html::Node::LetDeclaration(decl) => {
                    Some(Node::LetDeclaration(self.visit_let_declaration(decl, binding_parser)))
                }
                html::Node::Block(block) => {
                    self.visit_block(block, i, nodes, &mut processed, binding_parser)
                }
            };
            if let Some(n) = maybe_node {
                out.push(n);
            }
        }

        out
    }
}

impl HtmlAstToIvyAst {
    fn new(options: Render3ParseOptions) -> Self {
        Self {
            options,
            errors: Vec::new(),
            styles: Vec::new(),
            style_urls: Vec::new(),
            ng_content_selectors: Vec::new(),
            comment_nodes: Vec::new(),
            in_i18n_block: false,
        }
    }

    fn visit_element(
        &mut self,
        element: &html::Element,
        binding_parser: &mut BindingParser<'_>,
    ) -> Option<Node> {
        let is_i18n_root_element = is_i18n_root_node(element.i18n.as_ref());
        if is_i18n_root_element {
            if self.in_i18n_block {
                self.report_error(
                    "Cannot mark an element as translatable inside of a translatable section. Please remove the nested i18n marker.",
                    &element.source_span,
                    ParseErrorLevel::Error,
                );
            }
            self.in_i18n_block = true;
        }

        let preparsed_element = preparse_element(element);
        if preparsed_element.element_type == PreparsedElementType::Script {
            if is_i18n_root_element {
                self.in_i18n_block = false;
            }
            return None;
        } else if preparsed_element.element_type == PreparsedElementType::Style {
            if let Some(contents) = text_contents(element) {
                self.styles.push(contents);
            }
            if is_i18n_root_element {
                self.in_i18n_block = false;
            }
            return None;
        } else if preparsed_element.element_type == PreparsedElementType::Stylesheet
            && is_style_url_resolvable(preparsed_element.href_attr.as_deref())
        {
            if let Some(href) = preparsed_element.href_attr {
                self.style_urls.push(href);
            }
            if is_i18n_root_element {
                self.in_i18n_block = false;
            }
            return None;
        }

        let is_template_element = is_ng_template(&element.name);
        let prepared =
            self.prepare_attributes(&element.attrs, is_template_element, binding_parser);

        let children = if preparsed_element.non_bindable {
            NonBindableVisitor.visit_nodes(&element.children, binding_parser)
        } else {
            self.visit_nodes(&element.children, binding_parser)
        };

        let mut parsed_element =
            if preparsed_element.element_type == PreparsedElementType::NgContent {
                let selector = preparsed_element.select_attr;
                let attrs: Vec<TextAttribute> = element
                    .attrs
                    .iter()
                    .map(|attr| self.visit_attribute(attr))
                    .collect();
                let content = Content::new(
                    selector.clone(),
                    attrs,
                    children,
                    element.is_self_closing,
                    element.source_span.clone(),
                    element.start_source_span.clone(),
                    element.end_source_span.clone(),
                    element.i18n.clone(),
                );
                self.ng_content_selectors.push(selector);
                ParsedElementNode::Content(content)
            } else if is_template_element {
                let (bound, _) = self.categorize_property_attributes(
                    Some(&element.name),
                    &prepared.parsed_properties,
                    prepared.i18n_attrs_meta.as_ref(),
                    binding_parser,
                );
                ParsedElementNode::Template(Template::new(
                    Some(element.name.clone()),
                    prepared.attributes,
                    bound,
                    prepared.bound_events,
                    Vec::new(),
                    children,
                    prepared.references,
                    prepared.variables,
                    element.is_self_closing,
                    element.source_span.clone(),
                    element.start_source_span.clone(),
                    element.end_source_span.clone(),
                    element.i18n.clone(),
                ))
            } else {
                let (bound, _) = self.categorize_property_attributes(
                    Some(&element.name),
                    &prepared.parsed_properties,
                    prepared.i18n_attrs_meta.as_ref(),
                    binding_parser,
                );

                if element.name == "ng-container" {
                    for b in &bound {
                        if b.r#type == BindingType::Attribute {
                            self.report_error(
                                "Attribute bindings are not supported on ng-container. Use property bindings instead.",
                                &b.source_span,
                                ParseErrorLevel::Error,
                            );
                        }
                    }
                }

                ParsedElementNode::Element(Element::new(
                    element.name.clone(),
                    prepared.attributes,
                    bound,
                    prepared.bound_events,
                    children,
                    prepared.references,
                    element.is_self_closing,
                    element.source_span.clone(),
                    element.start_source_span.clone(),
                    element.end_source_span.clone(),
                    element.is_void,
                    element.i18n.clone(),
                ))
            };

        if self.options.collect_comment_nodes {
            for comment in &element.comments {
                self.comment_nodes
                    .push(Comment::new(comment.value.clone(), comment.source_span.clone()));
            }
        }

        if prepared.element_has_inline_template {
            let wrapped = self.wrap_in_template(
                parsed_element,
                &prepared.template_parsed_properties,
                prepared.template_variables,
                prepared.i18n_attrs_meta.as_ref(),
                is_template_element,
                is_i18n_root_element,
                binding_parser,
            );
            parsed_element = ParsedElementNode::Template(wrapped);
        }

        if is_i18n_root_element {
            self.in_i18n_block = false;
        }

        Some(parsed_element.into_node())
    }

    fn visit_attribute(&self, attribute: &html::Attribute) -> TextAttribute {
        TextAttribute::new(
            attribute.name.clone(),
            attribute.value.clone(),
            attribute.source_span.clone(),
            attribute.key_span.clone(),
            attribute.value_span.clone(),
            attribute.i18n.clone(),
        )
    }

    fn visit_text_node(
        &mut self,
        text: &html::Text,
        binding_parser: &mut BindingParser<'_>,
    ) -> Node {
        match self.visit_text_with_interpolation(
            &text.value,
            &text.source_span,
            Some(&text.tokens),
            text.i18n.clone(),
            binding_parser,
        ) {
            IcuPlaceholderValue::Text(t) => Node::Text(t),
            IcuPlaceholderValue::BoundText(bt) => Node::BoundText(bt),
        }
    }

    fn visit_expansion(
        &mut self,
        expansion: &html::Expansion,
        binding_parser: &mut BindingParser<'_>,
    ) -> Option<Icu> {
        let meta = expansion.i18n.as_ref()?;
        let I18nMeta::Message(message) = meta else {
            panic!(
                "Invalid type for \"i18n\" property of {}. Expected a \"Message\"",
                expansion.source_span
            );
        };

        let mut vars: IndexMap<String, BoundText> = IndexMap::new();
        let mut placeholders: IndexMap<String, IcuPlaceholderValue> = IndexMap::new();

        for (key, value) in &message.placeholders {
            if key.starts_with(I18N_ICU_VAR_PREFIX) {
                let formatted_key = key.trim().to_string();
                let ast =
                    binding_parser.parse_interpolation_expression(&value.text, &value.source_span);
                vars.insert(
                    formatted_key,
                    BoundText::new(ast, value.source_span.clone(), None),
                );
            } else {
                let ph_val = self.visit_text_with_interpolation(
                    &value.text,
                    &value.source_span,
                    None,
                    None,
                    binding_parser,
                );
                placeholders.insert(key.clone(), ph_val);
            }
        }

        Some(Icu::new(
            vars,
            placeholders,
            expansion.source_span.clone(),
            Some(I18nMeta::Message(message.clone())),
        ))
    }

    fn visit_comment(&mut self, comment: &html::Comment) {
        if self.options.collect_comment_nodes {
            self.comment_nodes.push(Comment::new(
                comment.value.clone().unwrap_or_default(),
                comment.source_span.clone(),
            ));
        }
    }

    fn visit_start_tag_comment(&mut self, comment: &html::StartTagComment) {
        if self.options.collect_comment_nodes {
            self.comment_nodes
                .push(Comment::new(comment.value.clone(), comment.source_span.clone()));
        }
    }

    fn visit_let_declaration(
        &mut self,
        decl: &html::LetDeclaration,
        binding_parser: &mut BindingParser<'_>,
    ) -> LetDeclaration {
        let value = binding_parser.parse_binding(
            &decl.value,
            false,
            &decl.value_span,
            decl.value_span.start.offset,
        );

        if value.errors.is_empty() && matches!(value.ast, AST::EmptyExpr(_)) {
            self.report_error(
                "@let declaration value cannot be empty",
                &decl.value_span,
                ParseErrorLevel::Error,
            );
        }

        LetDeclaration::new(
            decl.name.clone(),
            value,
            decl.source_span.clone(),
            decl.name_span.clone(),
            decl.value_span.clone(),
        )
    }

    fn visit_block(
        &mut self,
        block: &html::Block,
        index: usize,
        siblings: &[html::Node],
        processed: &mut [bool],
        binding_parser: &mut BindingParser<'_>,
    ) -> Option<Node> {
        if processed[index] {
            return None;
        }

        match block.name.as_str() {
            "defer" => {
                let connected = Self::find_connected_blocks(
                    index,
                    siblings,
                    processed,
                    is_connected_defer_loop_block,
                );
                let res = create_deferred_block(block, &connected, self, binding_parser);
                self.errors.extend(res.errors);
                Some(Node::DeferredBlock(res.node))
            }
            "switch" => {
                let res = create_switch_block(block, self, binding_parser);
                self.errors.extend(res.errors);
                res.node.map(Node::SwitchBlock)
            }
            "content" => {
                let res = create_content_block(block, self, binding_parser);
                self.errors.extend(res.errors);
                res.node.map(Node::ContentBlock)
            }
            "for" => {
                let connected = Self::find_connected_blocks(
                    index,
                    siblings,
                    processed,
                    is_connected_for_loop_block,
                );
                let res = create_for_loop(block, &connected, self, binding_parser);
                self.errors.extend(res.errors);
                res.node.map(Node::ForLoopBlock)
            }
            "if" => {
                let connected = Self::find_connected_blocks(
                    index,
                    siblings,
                    processed,
                    is_connected_if_loop_block,
                );
                let res = create_if_block(block, &connected, self, binding_parser);
                self.errors.extend(res.errors);
                res.node.map(Node::IfBlock)
            }
            "boundary" => {
                let connected = Self::find_connected_blocks(
                    index,
                    siblings,
                    processed,
                    is_connected_boundary_error_block,
                );
                let res = create_boundary_block(block, &connected, self, binding_parser);
                self.errors.extend(res.errors);
                res.node.map(Node::BoundaryBlock)
            }
            _ => {
                let error_message = if is_connected_boundary_error_block(&block.name) {
                    processed[index] = true;
                    format!(
                        "@{} block can only be used after an @defer or @boundary block.",
                        block.name
                    )
                } else if is_connected_defer_loop_block(&block.name) {
                    processed[index] = true;
                    format!("@{} block can only be used after an @defer block.", block.name)
                } else if is_connected_for_loop_block(&block.name) {
                    processed[index] = true;
                    format!("@{} block can only be used after an @for block.", block.name)
                } else if is_connected_if_loop_block(&block.name) {
                    processed[index] = true;
                    format!(
                        "@{} block can only be used after an @if or @else if block.",
                        block.name
                    )
                } else {
                    format!("Unrecognized block @{}.", block.name)
                };

                self.errors
                    .push(ParseError::new(block.source_span.clone(), error_message));
                Some(Node::UnknownBlock(UnknownBlock::new(
                    block.name.clone(),
                    block.source_span.clone(),
                    block.name_span.clone(),
                )))
            }
        }
    }

    fn find_connected_blocks(
        primary_block_index: usize,
        siblings: &[html::Node],
        processed: &mut [bool],
        predicate: fn(&str) -> bool,
    ) -> Vec<html::Block> {
        let mut related_blocks: Vec<html::Block> = Vec::new();

        for i in (primary_block_index + 1)..siblings.len() {
            match &siblings[i] {
                html::Node::Comment(_) => {}
                html::Node::Text(text) if text.value.trim().is_empty() => {
                    processed[i] = true;
                }
                html::Node::Block(block) if predicate(&block.name) => {
                    related_blocks.push(block.clone());
                    processed[i] = true;
                }
                _ => break,
            }
        }

        related_blocks
    }

    fn categorize_property_attributes(
        &mut self,
        element_name: Option<&str>,
        properties: &[ParsedProperty],
        i18n_props_meta: Option<&HashMap<String, I18nMeta>>,
        binding_parser: &mut BindingParser<'_>,
    ) -> (Vec<BoundAttribute>, Vec<TextAttribute>) {
        let mut bound: Vec<BoundAttribute> = Vec::new();
        let mut literal: Vec<TextAttribute> = Vec::new();

        for prop in properties {
            let i18n = i18n_props_meta.and_then(|m| m.get(&prop.name).cloned());
            if prop.is_literal {
                literal.push(TextAttribute::new(
                    prop.name.clone(),
                    prop.expression.source.clone().unwrap_or_default(),
                    prop.source_span.clone(),
                    Some(prop.key_span.clone()),
                    prop.value_span.clone(),
                    i18n,
                ));
            } else {
                let is_attr = prop.name.starts_with("attr.");
                let attr_name = if is_attr { &prop.name[5..] } else { &prop.name };
                let (ns, ns_local_name) = split_ns_name(attr_name, false);
                let local_name = match attr_name.rfind(':') {
                    Some(colon_idx) => &attr_name[colon_idx + 1..],
                    None => attr_name,
                };
                let is_colon_or_on = (is_attr && attr_name.starts_with(':'))
                    || (ns.is_none() && attr_name.starts_with(':'))
                    || (is_attr
                        && local_name.len() >= 2
                        && local_name.as_bytes()[0].eq_ignore_ascii_case(&b'o')
                        && local_name.as_bytes()[1].eq_ignore_ascii_case(&b'n'))
                    || (ns.is_some()
                        && ns_local_name.len() >= 2
                        && ns_local_name.as_bytes()[0].eq_ignore_ascii_case(&b'o')
                        && ns_local_name.as_bytes()[1].eq_ignore_ascii_case(&b'n'));
                let bep = binding_parser.create_bound_element_property(
                    element_name,
                    prop,
                    !is_colon_or_on,
                    false,
                );
                bound.push(BoundAttribute::from_bound_element_property(bep, i18n));
            }
        }

        (bound, literal)
    }

    fn prepare_attributes(
        &mut self,
        attrs: &[html::Attribute],
        is_template_element: bool,
        binding_parser: &mut BindingParser<'_>,
    ) -> PreparedAttributes {
        let mut parsed_properties: Vec<ParsedProperty> = Vec::new();
        let mut bound_events: Vec<BoundEvent> = Vec::new();
        let mut variables: Vec<Variable> = Vec::new();
        let mut references: Vec<Reference> = Vec::new();
        let mut attributes: Vec<TextAttribute> = Vec::new();
        let mut template_parsed_properties: Vec<ParsedProperty> = Vec::new();
        let mut template_variables: Vec<Variable> = Vec::new();
        let mut i18n_attrs_meta: Option<HashMap<String, I18nMeta>> = None;
        let mut element_has_inline_template = false;
        let mut matchable_attrs: Vec<MatchableAttr> = Vec::new();
        let mut parsed_variables: Vec<ParsedVariable> = Vec::new();

        for attribute in attrs {
            let skip_colon_attr = if let Some(key_span) = &attribute.key_span {
                let s = &key_span.start.file.content;
                key_span.start.offset < key_span.end.offset
                    && s.as_bytes().get(key_span.start.offset) == Some(&b':')
            } else {
                attribute.name.starts_with(':') && split_ns_name(&attribute.name, false).0.is_none()
            };
            if skip_colon_attr {
                continue;
            }

            let mut has_binding = false;
            let mut is_template_binding = false;

            if let Some(i18n_meta) = &attribute.i18n {
                i18n_attrs_meta
                    .get_or_insert_with(HashMap::new)
                    .insert(attribute.name.clone(), i18n_meta.clone());
            }

            if let Some(template_key) = attribute.name.strip_prefix(TEMPLATE_ATTR_PREFIX) {
                if element_has_inline_template {
                    self.report_error(
                        "Can't have multiple template bindings on one element. Use only one attribute prefixed with *",
                        &attribute.source_span,
                        ParseErrorLevel::Error,
                    );
                }
                is_template_binding = true;
                element_has_inline_template = true;

                parsed_variables.clear();
                matchable_attrs.clear();
                let absolute_value_offset = attribute.value_span.as_ref().map_or_else(
                    || attribute.source_span.full_start.offset + attribute.name.len(),
                    |vs| vs.full_start.offset,
                );

                binding_parser.parse_inline_template_binding(
                    template_key,
                    &attribute.value,
                    &attribute.source_span,
                    absolute_value_offset,
                    &mut matchable_attrs,
                    &mut template_parsed_properties,
                    &mut parsed_variables,
                    true,
                );
                template_variables.extend(parsed_variables.drain(..).map(|v| {
                    Variable::new(v.name, v.value, v.source_span, v.key_span, v.value_span)
                }));
            } else {
                matchable_attrs.clear();
                has_binding = self.parse_attribute(
                    is_template_element,
                    attribute,
                    &mut matchable_attrs,
                    &mut parsed_properties,
                    &mut bound_events,
                    &mut variables,
                    &mut references,
                    binding_parser,
                );
            }

            if !has_binding && !is_template_binding {
                attributes.push(self.visit_attribute(attribute));
            }
        }

        PreparedAttributes {
            attributes,
            bound_events,
            references,
            variables,
            template_variables,
            element_has_inline_template,
            parsed_properties,
            template_parsed_properties,
            i18n_attrs_meta,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn parse_attribute(
        &mut self,
        is_template_element: bool,
        attribute: &html::Attribute,
        matchable_attributes: &mut Vec<MatchableAttr>,
        parsed_properties: &mut Vec<ParsedProperty>,
        bound_events: &mut Vec<BoundEvent>,
        variables: &mut Vec<Variable>,
        references: &mut Vec<Reference>,
        binding_parser: &mut BindingParser<'_>,
    ) -> bool {
        let name = &attribute.name;
        let value = &attribute.value;
        let src_span = &attribute.source_span;
        let absolute_offset = attribute
            .value_span
            .as_ref()
            .map_or(src_span.full_start.offset, |vs| vs.full_start.offset);

        let create_key_span = |src: &ParseSourceSpan, prefix: &str, identifier: &str| {
            let key_span_start = src.start.move_by(prefix.len() as isize);
            let key_span_end = key_span_start.move_by(identifier.len() as isize);
            ParseSourceSpan::with_full_start(
                key_span_start.clone(),
                key_span_end,
                key_span_start,
                Some(identifier.to_string()),
            )
        };

        if let Some((kind, prefix, identifier)) = match_bind_name(name) {
            match kind {
                BindPrefixKind::Bind => {
                    let key_span = create_key_span(src_span, prefix, identifier);
                    binding_parser.parse_property_binding(
                        identifier,
                        value,
                        false,
                        false,
                        src_span,
                        absolute_offset,
                        attribute.value_span.as_ref(),
                        matchable_attributes,
                        parsed_properties,
                        &key_span,
                    );
                }
                BindPrefixKind::Let => {
                    if is_template_element {
                        let key_span = create_key_span(src_span, prefix, identifier);
                        self.parse_variable(
                            identifier,
                            value,
                            src_span,
                            &key_span,
                            attribute.value_span.as_ref(),
                            variables,
                        );
                    } else {
                        self.report_error(
                            "\"let-\" is only supported on ng-template elements.",
                            src_span,
                            ParseErrorLevel::Error,
                        );
                    }
                }
                BindPrefixKind::Ref => {
                    let key_span = create_key_span(src_span, prefix, identifier);
                    self.parse_reference(
                        identifier,
                        value,
                        src_span,
                        &key_span,
                        attribute.value_span.as_ref(),
                        references,
                    );
                }
                BindPrefixKind::On => {
                    let mut events: Vec<ParsedEvent> = Vec::new();
                    let key_span = create_key_span(src_span, prefix, identifier);
                    binding_parser.parse_event(
                        identifier,
                        value,
                        false,
                        src_span,
                        attribute.value_span.as_ref().unwrap_or(src_span),
                        matchable_attributes,
                        &mut events,
                        &key_span,
                    );
                    add_events(events, bound_events);
                }
                BindPrefixKind::Bindon => {
                    let key_span = create_key_span(src_span, prefix, identifier);
                    binding_parser.parse_property_binding(
                        identifier,
                        value,
                        false,
                        true,
                        src_span,
                        absolute_offset,
                        attribute.value_span.as_ref(),
                        matchable_attributes,
                        parsed_properties,
                        &key_span,
                    );
                    self.parse_assignment_event(
                        identifier,
                        value,
                        src_span,
                        attribute.value_span.as_ref(),
                        matchable_attributes,
                        bound_events,
                        &key_span,
                        binding_parser,
                    );
                }
                BindPrefixKind::At => {
                    let key_span = create_key_span(src_span, "", name);
                    binding_parser.parse_literal_attr(
                        name,
                        Some(value.as_str()),
                        src_span,
                        absolute_offset,
                        attribute.value_span.as_ref(),
                        matchable_attributes,
                        parsed_properties,
                        &key_span,
                    );
                }
            }
            return true;
        }

        let delims: Option<(&str, &str)> = if name.starts_with("[(") {
            Some(("[(", ")]"))
        } else if name.starts_with('[') {
            Some(("[", "]"))
        } else if name.starts_with('(') {
            Some(("(", ")"))
        } else {
            None
        };

        if let Some((delim_start, delim_end)) = delims
            && name.ends_with(delim_end)
            && name.len() > delim_start.len() + delim_end.len()
        {
            let identifier = &name[delim_start.len()..name.len() - delim_end.len()];
            let key_span = create_key_span(src_span, delim_start, identifier);
            if delim_start == "[(" {
                binding_parser.parse_property_binding(
                    identifier,
                    value,
                    false,
                    true,
                    src_span,
                    absolute_offset,
                    attribute.value_span.as_ref(),
                    matchable_attributes,
                    parsed_properties,
                    &key_span,
                );
                self.parse_assignment_event(
                    identifier,
                    value,
                    src_span,
                    attribute.value_span.as_ref(),
                    matchable_attributes,
                    bound_events,
                    &key_span,
                    binding_parser,
                );
            } else if delim_start == "[" {
                binding_parser.parse_property_binding(
                    identifier,
                    value,
                    false,
                    false,
                    src_span,
                    absolute_offset,
                    attribute.value_span.as_ref(),
                    matchable_attributes,
                    parsed_properties,
                    &key_span,
                );
            } else {
                let mut events: Vec<ParsedEvent> = Vec::new();
                binding_parser.parse_event(
                    identifier,
                    value,
                    false,
                    src_span,
                    attribute.value_span.as_ref().unwrap_or(src_span),
                    matchable_attributes,
                    &mut events,
                    &key_span,
                );
                add_events(events, bound_events);
            }
            return true;
        }

        if !value.contains("{{")
            && attribute
                .value_tokens
                .as_deref()
                .is_none_or(|toks| {
                    !toks.iter().any(|t| {
                        t.token_type == crate::ml_parser::tokens::TokenType::AttrValueInterpolation
                    })
                })
        {
            return false;
        }
        let key_span = create_key_span(src_span, "", name);
        binding_parser.parse_property_interpolation(
            name,
            value,
            src_span,
            attribute.value_span.as_ref(),
            matchable_attributes,
            parsed_properties,
            &key_span,
            attribute.value_tokens.as_deref(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn wrap_in_template(
        &mut self,
        node: ParsedElementNode,
        template_properties: &[ParsedProperty],
        template_variables: Vec<Variable>,
        i18n_attrs_meta: Option<&HashMap<String, I18nMeta>>,
        is_template_element: bool,
        is_i18n_root_element: bool,
        binding_parser: &mut BindingParser<'_>,
    ) -> Template {
        let (bound, literal) = self.categorize_property_attributes(
            Some("ng-template"),
            template_properties,
            i18n_attrs_meta,
            binding_parser,
        );
        let mut template_attrs: Vec<TemplateAttr> =
            Vec::with_capacity(literal.len() + bound.len());
        template_attrs.extend(literal.into_iter().map(TemplateAttr::Text));
        template_attrs.extend(bound.into_iter().map(TemplateAttr::Bound));

        let mut hoisted_attributes: Vec<TextAttribute> = Vec::new();
        let mut hoisted_inputs: Vec<BoundAttribute> = Vec::new();
        let mut hoisted_outputs: Vec<BoundEvent> = Vec::new();

        if let ParsedElementNode::Element(el) = &node {
            hoisted_attributes.extend(
                el.attributes
                    .iter()
                    .filter(|a| !a.name.starts_with("animate."))
                    .cloned(),
            );
            hoisted_inputs.extend(
                el.inputs
                    .iter()
                    .filter(|a| a.r#type != BindingType::Animation)
                    .cloned(),
            );
            hoisted_outputs.extend(el.outputs.iter().cloned());
        }

        let i18n = if is_template_element && is_i18n_root_element {
            None
        } else {
            node.i18n()
        };
        let name = node.tag_name_for_wrapper();
        let source_span = node.source_span().clone();
        let start_source_span = node.start_source_span().clone();
        let end_source_span = node.end_source_span();

        Template::new(
            name,
            hoisted_attributes,
            hoisted_inputs,
            hoisted_outputs,
            template_attrs,
            vec![node.into_node()],
            Vec::new(),
            template_variables,
            false,
            source_span,
            start_source_span,
            end_source_span,
            i18n,
        )
    }

    fn visit_text_with_interpolation(
        &mut self,
        value: &str,
        source_span: &ParseSourceSpan,
        interpolated_tokens: Option<&[MlToken]>,
        i18n: Option<I18nMeta>,
        binding_parser: &mut BindingParser<'_>,
    ) -> IcuPlaceholderValue {
        let value_no_ngsp = replace_ngsp(value);
        match binding_parser.parse_interpolation(&value_no_ngsp, source_span, interpolated_tokens) {
            Some(expr) => IcuPlaceholderValue::BoundText(BoundText::new(
                expr,
                source_span.clone(),
                i18n,
            )),
            None => IcuPlaceholderValue::Text(Text::new(value_no_ngsp, source_span.clone())),
        }
    }

    fn parse_variable(
        &mut self,
        identifier: &str,
        value: &str,
        source_span: &ParseSourceSpan,
        key_span: &ParseSourceSpan,
        value_span: Option<&ParseSourceSpan>,
        variables: &mut Vec<Variable>,
    ) {
        if identifier.contains('-') {
            self.report_error(
                "\"-\" is not allowed in variable names",
                source_span,
                ParseErrorLevel::Error,
            );
        } else if identifier.is_empty() {
            self.report_error(
                "Variable does not have a name",
                source_span,
                ParseErrorLevel::Error,
            );
        }

        variables.push(Variable::new(
            identifier,
            value,
            source_span.clone(),
            key_span.clone(),
            value_span.cloned(),
        ));
    }

    fn parse_reference(
        &mut self,
        identifier: &str,
        value: &str,
        source_span: &ParseSourceSpan,
        key_span: &ParseSourceSpan,
        value_span: Option<&ParseSourceSpan>,
        references: &mut Vec<Reference>,
    ) {
        if identifier.contains('-') {
            self.report_error(
                "\"-\" is not allowed in reference names",
                source_span,
                ParseErrorLevel::Error,
            );
        } else if identifier.is_empty() {
            self.report_error(
                "Reference does not have a name",
                source_span,
                ParseErrorLevel::Error,
            );
        } else if references.iter().any(|r| r.name == identifier) {
            self.report_error(
                &format!("Reference \"#{identifier}\" is defined more than once"),
                source_span,
                ParseErrorLevel::Error,
            );
        }

        references.push(Reference::new(
            identifier,
            value,
            source_span.clone(),
            key_span.clone(),
            value_span.cloned(),
        ));
    }

    #[allow(clippy::too_many_arguments)]
    fn parse_assignment_event(
        &mut self,
        name: &str,
        expression: &str,
        source_span: &ParseSourceSpan,
        value_span: Option<&ParseSourceSpan>,
        target_matchable_attrs: &mut Vec<MatchableAttr>,
        bound_events: &mut Vec<BoundEvent>,
        key_span: &ParseSourceSpan,
        binding_parser: &mut BindingParser<'_>,
    ) {
        let mut events: Vec<ParsedEvent> = Vec::new();
        binding_parser.parse_event(
            &format!("{name}Change"),
            expression,
            true,
            source_span,
            value_span.unwrap_or(source_span),
            target_matchable_attrs,
            &mut events,
            key_span,
        );
        add_events(events, bound_events);
    }

    fn report_error(
        &mut self,
        message: &str,
        source_span: &ParseSourceSpan,
        level: ParseErrorLevel,
    ) {
        self.errors
            .push(ParseError::with_level(source_span.clone(), message, level));
    }
}

struct NonBindableVisitor;

impl HtmlToR3Visitor for NonBindableVisitor {
    fn visit_nodes(
        &mut self,
        nodes: &[html::Node],
        binding_parser: &mut BindingParser<'_>,
    ) -> Vec<Node> {
        let mut out = Vec::new();
        for node in nodes {
            match node {
                html::Node::Element(el) => {
                    if let Some(r3_el) = self.visit_element(el, binding_parser) {
                        out.push(Node::Element(r3_el));
                    }
                }
                html::Node::Attribute(attr) => {
                    out.push(Node::TextAttribute(self.visit_attribute(attr)));
                }
                html::Node::Text(text) => {
                    out.push(Node::Text(Text::new(
                        replace_ngsp(&text.value),
                        text.source_span.clone(),
                    )));
                }
                html::Node::Block(block) => {
                    out.push(Node::Text(Text::new(
                        block.start_source_span.to_string(),
                        block.start_source_span.clone(),
                    )));
                    out.extend(self.visit_nodes(&block.children, binding_parser));
                    if let Some(end_span) = &block.end_source_span {
                        out.push(Node::Text(Text::new(
                            end_span.to_string(),
                            end_span.clone(),
                        )));
                    }
                }
                html::Node::LetDeclaration(decl) => {
                    out.push(Node::Text(Text::new(
                        format!("@let {} = {};", decl.name, decl.value),
                        decl.source_span.clone(),
                    )));
                }
                html::Node::Comment(_)
                | html::Node::StartTagComment(_)
                | html::Node::Expansion(_)
                | html::Node::ExpansionCase(_)
                | html::Node::BlockParameter(_) => {}
            }
        }
        out
    }
}

impl NonBindableVisitor {
    fn visit_element(
        &mut self,
        ast: &html::Element,
        binding_parser: &mut BindingParser<'_>,
    ) -> Option<Element> {
        let preparsed = preparse_element(ast);
        if matches!(
            preparsed.element_type,
            PreparsedElementType::Script
                | PreparsedElementType::Style
                | PreparsedElementType::Stylesheet
        ) {
            return None;
        }

        let children = self.visit_nodes(&ast.children, binding_parser);
        let attributes = ast
            .attrs
            .iter()
            .map(|a| self.visit_attribute(a))
            .collect();
        Some(Element::new(
            ast.name.clone(),
            attributes,
            Vec::new(),
            Vec::new(),
            children,
            Vec::new(),
            ast.is_self_closing,
            ast.source_span.clone(),
            ast.start_source_span.clone(),
            ast.end_source_span.clone(),
            ast.is_void,
            None,
        ))
    }

    fn visit_attribute(&self, attribute: &html::Attribute) -> TextAttribute {
        TextAttribute::new(
            attribute.name.clone(),
            attribute.value.clone(),
            attribute.source_span.clone(),
            attribute.key_span.clone(),
            attribute.value_span.clone(),
            attribute.i18n.clone(),
        )
    }
}

fn add_events(events: Vec<ParsedEvent>, bound_events: &mut Vec<BoundEvent>) {
    bound_events.extend(events.into_iter().map(BoundEvent::from_parsed_event));
}

fn text_contents(node: &html::Element) -> Option<String> {
    if node.children.len() == 1
        && let html::Node::Text(text) = &node.children[0]
    {
        Some(text.value.clone())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expression_parser::ast::ParsedEventType;
    use crate::expression_parser::{Lexer, Parser};
    use crate::ml_parser::html_parser::HtmlParser;
    use crate::ml_parser::lexer::TokenizeOptions;
    use crate::render3::r3_ast as t;
    use crate::schema::DomElementSchemaRegistry;

    fn parse_to_r3(template: &str, collect_comment_nodes: bool) -> Render3ParseResult {
        let html_parser = HtmlParser::new();
        let tokenize_opts = TokenizeOptions {
            tokenize_expansion_forms: Some(true),
            tokenize_blocks: Some(true),
            tokenize_let: Some(true),
            ..TokenizeOptions::default()
        };
        let html_res = html_parser.parse(template, "test.html", &tokenize_opts);
        assert!(
            html_res.errors.is_empty(),
            "unexpected HTML parse errors: {:?}",
            html_res.errors
        );

        let expr_parser = Parser::new(Lexer::new());
        let schema = DomElementSchemaRegistry;
        let mut binding_parser = BindingParser::new(&expr_parser, &schema, Vec::new());
        html_ast_to_render3_ast(
            &html_res.root_nodes,
            &mut binding_parser,
            Render3ParseOptions {
                collect_comment_nodes,
            },
        )
    }

    #[test]
    fn transforms_elements_bindings_events_references_and_two_way() {
        let res = parse_to_r3(
            r#"<input id="u1" [value]="name" [attr.aria-label]="label" [class.active]="isActive" [style.width.px]="w" [(ngModel)]="val" (click)="onClick($event)" (window:resize)="onResize()" #inp="ngModel" />"#,
            false,
        );
        assert!(res.errors.is_empty(), "errors: {:?}", res.errors);
        assert_eq!(res.nodes.len(), 1);

        let Node::Element(el) = &res.nodes[0] else {
            panic!("expected Element");
        };
        assert_eq!(el.name, "input");
        assert!(el.is_self_closing);
        assert!(el.is_void);
        assert_eq!(el.attributes.len(), 1);
        assert_eq!(el.attributes[0].name, "id");
        assert_eq!(el.attributes[0].value, "u1");

        assert_eq!(el.inputs.len(), 5);
        assert_eq!(el.inputs[0].name, "value");
        assert_eq!(el.inputs[0].r#type, BindingType::Property);
        assert_eq!(el.inputs[1].name, "aria-label");
        assert_eq!(el.inputs[1].r#type, BindingType::Attribute);
        assert_eq!(el.inputs[2].name, "active");
        assert_eq!(el.inputs[2].r#type, BindingType::Class);
        assert_eq!(el.inputs[3].name, "width");
        assert_eq!(el.inputs[3].r#type, BindingType::Style);
        assert_eq!(el.inputs[3].unit.as_deref(), Some("px"));
        assert_eq!(el.inputs[4].name, "ngModel");
        assert_eq!(el.inputs[4].r#type, BindingType::TwoWay);

        assert_eq!(el.outputs.len(), 3);
        assert_eq!(el.outputs[0].name, "ngModelChange");
        assert_eq!(el.outputs[0].r#type, ParsedEventType::TwoWay);
        assert_eq!(el.outputs[1].name, "click");
        assert_eq!(el.outputs[1].target, None);
        assert_eq!(el.outputs[2].name, "resize");
        assert_eq!(el.outputs[2].target.as_deref(), Some("window"));

        assert_eq!(el.references.len(), 1);
        assert_eq!(el.references[0].name, "inp");
        assert_eq!(el.references[0].value, "ngModel");
    }

    #[test]
    fn transforms_canonical_prefix_bindings_ng_template_and_ng_content() {
        let res = parse_to_r3(
            r#"<ng-template let-item let-idx="index" ref-tpl bind-title="t" on-save="save()" bindon-val="v"><span>{{item}}</span></ng-template><ng-content select=".header"></ng-content><ng-content></ng-content>"#,
            false,
        );
        assert!(res.errors.is_empty(), "errors: {:?}", res.errors);
        assert_eq!(res.nodes.len(), 3);
        assert_eq!(res.ng_content_selectors, vec![".header", "*"]);

        let Node::Template(tpl) = &res.nodes[0] else {
            panic!("expected Template");
        };
        assert_eq!(tpl.tag_name.as_deref(), Some("ng-template"));
        assert_eq!(tpl.variables.len(), 2);
        assert_eq!(tpl.variables[0].name, "item");
        assert_eq!(tpl.variables[0].value, "");
        assert_eq!(tpl.variables[1].name, "idx");
        assert_eq!(tpl.variables[1].value, "index");
        assert_eq!(tpl.references.len(), 1);
        assert_eq!(tpl.references[0].name, "tpl");
        assert_eq!(tpl.inputs.len(), 2);
        assert_eq!(tpl.outputs.len(), 2);

        let Node::Content(content) = &res.nodes[1] else {
            panic!("expected Content");
        };
        assert_eq!(content.selector, ".header");
        assert_eq!(content.name, "ng-content");
    }

    #[test]
    fn transforms_structural_directives_and_hoists_element_attrs() {
        let res = parse_to_r3(
            r#"<div class="card" [title]="cardTitle" (click)="open()" *ngIf="user as u" #elRef>{{u.name}}</div>"#,
            false,
        );
        assert!(res.errors.is_empty(), "errors: {:?}", res.errors);
        assert_eq!(res.nodes.len(), 1);

        let Node::Template(tpl) = &res.nodes[0] else {
            panic!("expected structural wrapper Template");
        };
        assert_eq!(tpl.tag_name.as_deref(), Some("div"));
        assert_eq!(tpl.attributes.len(), 1);
        assert_eq!(tpl.attributes[0].name, "class");
        assert_eq!(tpl.inputs.len(), 1);
        assert_eq!(tpl.inputs[0].name, "title");
        assert_eq!(tpl.outputs.len(), 1);
        assert_eq!(tpl.outputs[0].name, "click");
        assert!(tpl.references.is_empty());
        assert_eq!(tpl.variables.len(), 1);
        assert_eq!(tpl.variables[0].name, "u");
        assert_eq!(tpl.variables[0].value, "ngIf");
        assert_eq!(tpl.template_attrs.len(), 1);
        assert_eq!(tpl.template_attrs[0].name(), "ngIf");

        assert_eq!(tpl.children.len(), 1);
        let Node::Element(inner_div) = &tpl.children[0] else {
            panic!("expected inner div Element");
        };
        assert_eq!(inner_div.references.len(), 1);
        assert_eq!(inner_div.references[0].name, "elRef");
    }

    #[test]
    fn transforms_if_for_switch_and_let_control_flow_blocks() {
        let res = parse_to_r3(
            r"
            @let total = items.length;
            @if (user; as currentUser) {
              <p>{{currentUser.name}}</p>
            } @else if (guest) {
              <p>Guest</p>
            } @else {
              <p>Sign in</p>
            }
            @for (item of items; track item.id; let idx = $index, first = $first) {
              <li>{{idx}}: {{item.label}}</li>
            } @empty {
              <li>Empty</li>
            }
            @switch (mode) {
              @case ('a')
              @case ('b') {
                <span>AB</span>
              }
              @default {
                <span>Other</span>
              }
            }
            ",
            false,
        );
        assert!(res.errors.is_empty(), "errors: {:?}", res.errors);
        let non_ws: Vec<&Node> = res
            .nodes
            .iter()
            .filter(|n| !matches!(n, Node::Text(t) if t.value.trim().is_empty()))
            .collect();
        assert_eq!(non_ws.len(), 4);

        let Node::LetDeclaration(let_decl) = non_ws[0] else {
            panic!("expected LetDeclaration");
        };
        assert_eq!(let_decl.name, "total");

        let Node::IfBlock(if_block) = non_ws[1] else {
            panic!("expected IfBlock");
        };
        assert_eq!(if_block.branches.len(), 3);
        assert_eq!(
            if_block.branches[0]
                .expression_alias
                .as_ref()
                .unwrap()
                .name,
            "currentUser"
        );
        assert!(if_block.branches[1].expression.is_some());
        assert!(if_block.branches[2].expression.is_none());

        let Node::ForLoopBlock(for_block) = non_ws[2] else {
            panic!("expected ForLoopBlock");
        };
        assert_eq!(for_block.item.name, "item");
        assert_eq!(for_block.item.value, "$implicit");
        assert!(for_block.track_by.is_some());
        assert!(for_block.empty.is_some());
        assert!(
            for_block
                .context_variables
                .iter()
                .any(|v| v.name == "idx" && v.value == "$index")
        );
        assert!(
            for_block
                .context_variables
                .iter()
                .any(|v| v.name == "first" && v.value == "$first")
        );

        let Node::SwitchBlock(switch_block) = non_ws[3] else {
            panic!("expected SwitchBlock");
        };
        assert_eq!(switch_block.groups.len(), 2);
        assert_eq!(switch_block.groups[0].cases.len(), 2);
        assert_eq!(switch_block.groups[1].cases.len(), 1);
        assert!(switch_block.groups[1].cases[0].expression.is_none());
    }

    #[test]
    fn transforms_defer_blocks_with_triggers_prefetch_hydrate_and_connected_blocks() {
        let res = parse_to_r3(
            r"
            @defer (when isReady; on timer(1.5s), hover(triggerBtn), viewport({trigger: box, rootMargin: '20px'}); prefetch on idle(200ms); hydrate on immediate; name heroBlock) {
              <hero-comp />
            } @placeholder (minimum 500ms) {
              <div>Placeholder</div>
            } @loading (after 100ms; minimum 1s) {
              <div>Loading...</div>
            } @error {
              <div>Failed</div>
            }
            ",
            false,
        );
        assert!(res.errors.is_empty(), "errors: {:?}", res.errors);
        let defer_node = res
            .nodes
            .iter()
            .find_map(|n| match n {
                Node::DeferredBlock(d) => Some(d),
                _ => None,
            })
            .expect("expected DeferredBlock");

        assert_eq!(defer_node.defined_name.as_deref(), Some("heroBlock"));
        assert!(defer_node.triggers.when.is_some());
        assert_eq!(defer_node.triggers.timer.as_ref().unwrap().delay, 1500.0);
        assert_eq!(
            defer_node.triggers.hover.as_ref().unwrap().reference.as_deref(),
            Some("triggerBtn")
        );
        let vp = defer_node.triggers.viewport.as_ref().unwrap();
        assert_eq!(vp.reference.as_deref(), Some("box"));
        assert_eq!(vp.options.as_ref().unwrap().keys.len(), 1);

        assert_eq!(
            defer_node
                .prefetch_triggers
                .idle
                .as_ref()
                .unwrap()
                .timeout,
            Some(200.0)
        );
        assert!(defer_node.hydrate_triggers.immediate.is_some());

        assert_eq!(
            defer_node.placeholder.as_ref().unwrap().minimum_time,
            Some(500.0)
        );
        let loading = defer_node.loading.as_ref().unwrap();
        assert_eq!(loading.after_time, Some(100.0));
        assert_eq!(loading.minimum_time, Some(1000.0));
        assert!(defer_node.error.is_some());
    }

    #[test]
    fn transforms_styles_scripts_ng_non_bindable_comments_boundary_and_content_blocks() {
        let res = parse_to_r3(
            r#"<!-- top comment --><style>.a { color: red; }</style><link rel="stylesheet" href="theme.css"><script>evil()</script><div ngNonBindable>{{raw}} @if (x) { y } @let z = 1;</div>@boundary { <app-main /> } @error (let err = $error; when err.fatal) { <p>{{err}}</p> } @error { <p>Fallback</p> }@content(header; let item, idx) { <h1>{{item}}</h1> }"#,
            true,
        );
        assert!(res.errors.is_empty(), "errors: {:?}", res.errors);
        assert_eq!(res.styles, vec![".a { color: red; }"]);
        assert_eq!(res.style_urls, vec!["theme.css"]);
        assert_eq!(res.comment_nodes.as_ref().unwrap().len(), 1);
        assert_eq!(res.comment_nodes.as_ref().unwrap()[0].value, "top comment");

        let Node::Element(non_bindable) = &res.nodes[0] else {
            panic!("expected nonBindable div");
        };
        assert!(non_bindable.inputs.is_empty());
        assert!(
            non_bindable
                .children
                .iter()
                .all(|c| matches!(c, Node::Text(_)))
        );

        let Node::BoundaryBlock(boundary) = &res.nodes[1] else {
            panic!("expected BoundaryBlock");
        };
        assert_eq!(boundary.error_blocks.len(), 2);
        assert!(boundary.error_blocks[0].expression.is_some());
        assert!(boundary.error_blocks[1].expression.is_none());

        let Node::ContentBlock(content_block) = &res.nodes[2] else {
            panic!("expected ContentBlock");
        };
        assert_eq!(content_block.name, "header");
        assert_eq!(content_block.variables.len(), 2);
        assert_eq!(content_block.variables[0].name, "item");
        assert_eq!(content_block.variables[1].name, "idx");
    }

    #[test]
    fn reports_validation_errors_for_invalid_templates() {
        let dup_ref = parse_to_r3("<div #a #a></div>", false);
        assert!(
            dup_ref
                .errors
                .iter()
                .any(|e| e.msg.contains("Reference \"#a\" is defined more than once"))
        );

        let let_on_div = parse_to_r3("<div let-x></div>", false);
        assert!(
            let_on_div
                .errors
                .iter()
                .any(|e| e.msg.contains("\"let-\" is only supported on ng-template"))
        );

        let multi_star = parse_to_r3("<div *ngIf=\"a\" *ngFor=\"let b of c\"></div>", false);
        assert!(
            multi_star
                .errors
                .iter()
                .any(|e| e.msg.contains("Can't have multiple template bindings"))
        );

        let pipe_in_track =
            parse_to_r3("@for (item of items; track item | myPipe) { {{item}} }", false);
        assert!(
            pipe_in_track
                .errors
                .iter()
                .any(|e| e.msg.contains("Cannot use pipes in track expressions"))
        );

        let ng_container_attr =
            parse_to_r3("<ng-container [attr.foo]=\"bar\"></ng-container>", false);
        assert!(
            ng_container_attr
                .errors
                .iter()
                .any(|e| e.msg.contains("Attribute bindings are not supported on ng-container"))
        );

        let orphan_else = parse_to_r3("@else { <p>no if</p> }", false);
        assert!(
            orphan_else
                .errors
                .iter()
                .any(|e| e.msg.contains("@else block can only be used after an @if"))
        );

        let visited_count = {
            struct Counter(usize);
            impl t::RecursiveVisitor for Counter {
                fn visit_element(&mut self, el: &t::Element) {
                    self.0 += 1;
                    t::walk_element(self, el);
                }
            }
            let mut c = Counter(0);
            t::walk_nodes(&mut c, &dup_ref.nodes);
            c.0
        };
        assert_eq!(visited_count, 1);
    }

    #[test]
    fn transforms_i18n_elements_icu_localize_and_get_msg_helpers() {
        use crate::constant_pool::ConstantPool;
        use crate::output::JsEmitter;
        use crate::output::output_ast::{ReadVarExpr, literal};
        use crate::render3::view::api::{R3QueryMetadata, R3QueryPredicate};
        use crate::render3::view::i18n::get_msg_utils::create_google_get_msg_statements;
        use crate::render3::view::i18n::localize_utils::create_localize_statements;
        use crate::render3::view::i18n::meta::{I18nMetaVisitor, parse_i18n_meta};
        use crate::render3::view::query_generation::{
            create_content_queries_function, create_view_queries_function,
        };

        let meta = parse_i18n_meta("site header|Welcome message@@welcomeId");
        assert_eq!(meta.meaning.as_deref(), Some("site header"));
        assert_eq!(meta.description.as_deref(), Some("Welcome message"));
        assert_eq!(meta.custom_id.as_deref(), Some("welcomeId"));

        let html_parser = HtmlParser::new();
        let tokenize_opts = TokenizeOptions {
            tokenize_expansion_forms: Some(true),
            tokenize_blocks: Some(true),
            tokenize_let: Some(true),
            ..TokenizeOptions::default()
        };
        let raw = html_parser.parse(
            r#"<div i18n="greeting|Hello desc@@helloId" i18n-title="title desc" title="Hi {{user}}">Hello {{user}}! {count, plural, =0 {none} other {{{count}} items}}</div>"#,
            "i18n.html",
            &tokenize_opts,
        );
        assert!(raw.errors.is_empty());

        let mut i18n_visitor = I18nMetaVisitor::new(false, false, true, None);
        let with_i18n = i18n_visitor.visit_all_with_errors(&raw.root_nodes);
        assert!(i18n_visitor.has_i18n_meta);
        assert!(with_i18n.errors.is_empty());

        let expr_parser = Parser::new(Lexer::new());
        let schema = DomElementSchemaRegistry;
        let mut binding_parser = BindingParser::new(&expr_parser, &schema, Vec::new());
        let r3 = html_ast_to_render3_ast(
            &with_i18n.root_nodes,
            &mut binding_parser,
            Render3ParseOptions::default(),
        );
        assert!(r3.errors.is_empty(), "{:?}", r3.errors);

        let Node::Element(div) = &r3.nodes[0] else {
            panic!("expected div");
        };
        assert!(is_i18n_root_node(div.i18n.as_ref()));
        assert!(div.inputs[0].i18n.is_some());
        assert!(div.children.iter().any(|c| matches!(c, Node::Icu(_))));

        let Some(I18nMeta::Message(ref msg)) = div.i18n else {
            panic!("expected I18nMeta::Message");
        };
        assert_eq!(msg.id, "helloId");

        let mut params = IndexMap::new();
        for ph_name in msg.placeholders.keys().chain(msg.placeholder_to_message.keys()) {
            let formatted =
                crate::render3::view::i18n::util::format_i18n_placeholder_name(ph_name, false);
            params.insert(formatted, literal("val"));
        }
        let mut raw_params = IndexMap::new();
        for ph_name in msg.placeholders.keys().chain(msg.placeholder_to_message.keys()) {
            raw_params.insert(ph_name.clone(), literal("val"));
        }

        let target_var = ReadVarExpr::new("I18N_0");
        let closure_var = ReadVarExpr::new("MSG_TEST");
        let localize_stmts = create_localize_statements(&target_var, msg, &params);
        assert_eq!(localize_stmts.len(), 1);
        let get_msg_stmts =
            create_google_get_msg_statements(&target_var, msg, &closure_var, &raw_params);
        assert_eq!(get_msg_stmts.len(), 2);

        let emitter = JsEmitter::new();
        let emitted_get_msg = emitter.emit_statements(&get_msg_stmts);
        assert!(emitted_get_msg.contains("goog.getMsg"));

        // Exercise view & content query code generation
        let mut pool = ConstantPool::default();
        let queries = vec![
            R3QueryMetadata {
                property_name: "headerRef".to_string(),
                first: true,
                predicate: R3QueryPredicate::Selectors(vec!["header".to_string()]),
                descendants: true,
                emit_distinct_changes_only: true,
                read: None,
                r#static: false,
                is_signal: false,
            },
            R3QueryMetadata {
                property_name: "sigQuery".to_string(),
                first: false,
                predicate: R3QueryPredicate::Selectors(vec!["item".to_string()]),
                descendants: false,
                emit_distinct_changes_only: true,
                read: None,
                r#static: false,
                is_signal: true,
            },
        ];
        let vq = create_view_queries_function(&queries, &mut pool, Some("MyComp"));
        let cq = create_content_queries_function(&queries, &mut pool, Some("MyComp"));
        let vq_js = emitter.emit_statements(&[vq.to_stmt()]);
        let cq_js = emitter.emit_statements(&[cq.to_stmt()]);
        assert!(vq_js.contains("viewQuery"));
        assert!(vq_js.contains("viewQuerySignal"));
        assert!(cq_js.contains("contentQuery"));
        assert!(cq_js.contains("contentQuerySignal"));
    }
}
