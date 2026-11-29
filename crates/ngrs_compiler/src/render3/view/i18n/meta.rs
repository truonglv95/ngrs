//! Port of `@angular/compiler/src/render3/view/i18n/meta.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/view/i18n/meta.ts`

use std::collections::HashMap;

use indexmap::IndexMap;

use crate::i18n::digest::{compute_decimal_digest, compute_digest, decimal_digest};
use crate::i18n::i18n_ast as i18n;
use crate::i18n::i18n_parser::{VisitNodeFn, create_i18n_message_factory};
use crate::ml_parser::ast as html;
use crate::ml_parser::html_whitespaces::{WhitespaceVisitor, visit_all_with_siblings};
use crate::ml_parser::parser::ParseTreeResult;
use crate::output::output_ast::{
    I18nMetaBlock, JSDocComment, JSDocTag, JSDocTagName, js_doc_comment,
};
use crate::render3::view::i18n::util::{
    I18N_ATTR, I18N_ATTR_PREFIX, has_i18n_attrs, icu_from_i18n_message_mut,
};
use crate::schema::is_trusted_types_sink;
use crate::util::{ParseError, ParseSourceSpan};

/// Parsed i18n metadata (`id`, `custom_id`, `legacy_ids`, `description`, `meaning`).
pub type I18nMeta = I18nMetaBlock;

const I18N_MEANING_SEPARATOR: char = '|';
const I18N_ID_SEPARATOR: &str = "@@";

#[derive(Clone, PartialEq, Eq, Hash)]
struct HtmlNodeSpanKey {
    kind: u8,
    span: ParseSourceSpan,
}

impl HtmlNodeSpanKey {
    fn from_node(node: &html::Node) -> Option<Self> {
        let kind = match node {
            html::Node::Element(_) => 1,
            html::Node::Text(_) => 2,
            html::Node::Expansion(_) => 3,
            html::Node::Block(_) => 4,
            html::Node::Attribute(_) => 5,
            _ => return None,
        };
        Some(Self {
            kind,
            span: node.source_span().clone(),
        })
    }
}

fn collect_existing_i18n(nodes: &[html::Node], out: &mut HashMap<HtmlNodeSpanKey, i18n::I18nMeta>) {
    for node in nodes {
        match node {
            html::Node::Element(el) => {
                if let Some(meta) = &el.i18n
                    && let Some(k) = HtmlNodeSpanKey::from_node(node)
                {
                    out.insert(k, meta.clone());
                }
                collect_existing_i18n(&el.children, out);
            }
            html::Node::Text(t) => {
                if let Some(meta) = &t.i18n
                    && let Some(k) = HtmlNodeSpanKey::from_node(node)
                {
                    out.insert(k, meta.clone());
                }
            }
            html::Node::Expansion(exp) => {
                if let Some(meta) = &exp.i18n
                    && let Some(k) = HtmlNodeSpanKey::from_node(node)
                {
                    out.insert(k, meta.clone());
                }
                for case_node in &exp.cases {
                    collect_existing_i18n(&case_node.expression, out);
                }
            }
            html::Node::Block(b) => {
                if let Some(meta) = &b.i18n
                    && let Some(k) = HtmlNodeSpanKey::from_node(node)
                {
                    out.insert(k, meta.clone());
                }
                collect_existing_i18n(&b.children, out);
            }
            _ => {}
        }
    }
}

fn apply_i18n_refs(nodes: &mut [html::Node], refs: &HashMap<HtmlNodeSpanKey, i18n::Node>) {
    for node in nodes {
        let key = HtmlNodeSpanKey::from_node(node);
        match node {
            html::Node::Element(el) => {
                if let Some(k) = key
                    && let Some(i18n_node) = refs.get(&k)
                {
                    el.i18n = Some(i18n::I18nMeta::Node(std::sync::Arc::new(i18n_node.clone())));
                }
                apply_i18n_refs(&mut el.children, refs);
            }
            html::Node::Text(t) => {
                if let Some(k) = key
                    && let Some(i18n_node) = refs.get(&k)
                {
                    t.i18n = Some(i18n::I18nMeta::Node(std::sync::Arc::new(i18n_node.clone())));
                }
            }
            html::Node::Expansion(exp) => {
                if let Some(k) = key
                    && let Some(i18n_node) = refs.get(&k)
                {
                    exp.i18n = Some(i18n::I18nMeta::Node(std::sync::Arc::new(i18n_node.clone())));
                }
                for case_node in &mut exp.cases {
                    apply_i18n_refs(&mut case_node.expression, refs);
                }
            }
            html::Node::Block(b) => {
                if let Some(k) = key
                    && let Some(i18n_node) = refs.get(&k)
                {
                    b.i18n = Some(i18n::I18nMeta::Node(std::sync::Arc::new(i18n_node.clone())));
                }
                apply_i18n_refs(&mut b.children, refs);
            }
            _ => {}
        }
    }
}

#[derive(Clone, Copy)]
enum MetaInput<'a> {
    Raw(&'a str),
    AstMeta(&'a i18n::I18nMeta),
    Message(&'a i18n::Message),
    Empty,
}

/// Walks an HTML parse tree and converts `i18n` and `i18n-*` attributes into [`i18n::I18nMeta`]
/// attached to elements, attributes, text nodes, blocks, and ICU expansions.
#[derive(Debug, Clone)]
pub struct I18nMetaVisitor {
    pub has_i18n_meta: bool,
    keep_i18n_attrs: bool,
    enable_i18n_legacy_message_id_format: bool,
    preserve_significant_whitespace: bool,
    retain_empty_tokens: bool,
    errors: Vec<ParseError>,
}

impl Default for I18nMetaVisitor {
    fn default() -> Self {
        Self::new(false, false, true, None)
    }
}

impl I18nMetaVisitor {
    pub fn new(
        keep_i18n_attrs: bool,
        enable_i18n_legacy_message_id_format: bool,
        preserve_significant_whitespace: bool,
        retain_empty_tokens: Option<bool>,
    ) -> Self {
        Self {
            has_i18n_meta: false,
            keep_i18n_attrs,
            enable_i18n_legacy_message_id_format,
            preserve_significant_whitespace,
            retain_empty_tokens: retain_empty_tokens.unwrap_or(!preserve_significant_whitespace),
            errors: Vec::new(),
        }
    }

    pub fn errors(&self) -> &[ParseError] {
        &self.errors
    }

    /// Zero-allocation check returning `true` iff any element in `nodes` carries an `i18n` /
    /// `i18n-*` attribute or contains an ICU `Expansion` node. When `false`,
    /// [`Self::visit_all_with_errors`] is a guaranteed no-op.
    pub fn contains_i18n_or_expansion(nodes: &[html::Node]) -> bool {
        for node in nodes {
            match node {
                html::Node::Element(el) => {
                    if has_i18n_attrs(el) || Self::contains_i18n_or_expansion(&el.children) {
                        return true;
                    }
                }
                html::Node::Expansion(_) => return true,
                html::Node::Block(block) => {
                    if Self::contains_i18n_or_expansion(&block.children) {
                        return true;
                    }
                }
                _ => {}
            }
        }
        false
    }

    /// Visits all `nodes` and returns a [`ParseTreeResult`] with populated i18n metadata and any
    /// security/validation errors.
    pub fn visit_all_with_errors(&mut self, nodes: &[html::Node]) -> ParseTreeResult {
        let mut cloned = nodes.to_vec();
        self.visit_nodes_in_place(&mut cloned, None);
        ParseTreeResult::new(cloned, self.errors.clone())
    }

    fn visit_nodes_in_place(
        &mut self,
        nodes: &mut [html::Node],
        mut current_message: Option<&mut i18n::Message>,
    ) {
        for node in nodes {
            match node {
                html::Node::Element(el) => self.visit_element_in_place(el),
                html::Node::Expansion(exp) => {
                    self.visit_expansion_in_place(exp, current_message.as_deref_mut());
                }
                html::Node::Block(block) => {
                    self.visit_nodes_in_place(&mut block.children, current_message.as_deref_mut());
                }
                _ => {}
            }
        }
    }

    fn visit_element_in_place(&mut self, node: &mut html::Element) {
        let mut message: Option<i18n::Message> = None;

        if has_i18n_attrs(node) {
            self.has_i18n_meta = true;
            let mut non_i18n_attrs: Vec<html::Attribute> = Vec::new();
            let mut attrs_meta: IndexMap<String, String> = IndexMap::new();

            for attr in &node.attrs {
                if attr.name == I18N_ATTR {
                    let mut existing_i18n = HashMap::new();
                    collect_existing_i18n(&node.children, &mut existing_i18n);

                    let trimmed_nodes = if self.preserve_significant_whitespace {
                        node.children.clone()
                    } else {
                        let mut ws_visitor = WhitespaceVisitor::new(false);
                        visit_all_with_siblings(&mut ws_visitor, &node.children)
                    };

                    let mut captured_refs: HashMap<HtmlNodeSpanKey, i18n::Node> = HashMap::new();
                    let mut visit_cb = |trimmed_node: &html::Node, mut i18n_node: i18n::Node| {
                        if let Some(key) = HtmlNodeSpanKey::from_node(trimmed_node) {
                            if let i18n::Node::IcuPlaceholder(ref mut icu_ph) = i18n_node
                                && let Some(i18n::I18nMeta::Message(prev_msg)) =
                                    existing_i18n.get(&key)
                            {
                                icu_ph.previous_message = Some(Box::new((**prev_msg).clone()));
                            }
                            captured_refs.insert(key, i18n_node.clone());
                        }
                        i18n_node
                    };

                    let meta_input = match &node.i18n {
                        Some(m) => MetaInput::AstMeta(m),
                        None => MetaInput::Raw(&attr.value),
                    };
                    let generated =
                        self.generate_i18n_message(&trimmed_nodes, meta_input, Some(&mut visit_cb));
                    apply_i18n_refs(&mut node.children, &captured_refs);

                    if !generated.nodes.is_empty() {
                        message = Some(generated);
                    } else {
                        node.i18n = None;
                    }
                } else if let Some(target_attr_name) = attr.name.strip_prefix(I18N_ATTR_PREFIX) {
                    if is_trusted_types_sink(&node.name, target_attr_name)
                        || is_possible_event_handler(target_attr_name)
                    {
                        self.errors.push(ParseError::new(
                            attr.source_span.clone(),
                            format!(
                                "Translating attribute '{target_attr_name}' is disallowed for security reasons."
                            ),
                        ));
                    } else {
                        attrs_meta.insert(target_attr_name.to_string(), attr.value.clone());
                    }
                } else {
                    non_i18n_attrs.push(attr.clone());
                }
            }

            if !attrs_meta.is_empty() {
                let target_attrs = if self.keep_i18n_attrs {
                    &mut node.attrs
                } else {
                    &mut non_i18n_attrs
                };

                for attr in target_attrs.iter_mut() {
                    if let Some(meta_str) = attrs_meta.get(&attr.name)
                        && !attr.value.is_empty()
                    {
                        let attr_node = html::Node::Attribute(attr.clone());
                        let meta_input = match &attr.i18n {
                            Some(m) => MetaInput::AstMeta(m),
                            None => MetaInput::Raw(meta_str),
                        };
                        let attr_msg = self.generate_i18n_message(
                            std::slice::from_ref(&attr_node),
                            meta_input,
                            None,
                        );
                        attr.i18n = Some(i18n::I18nMeta::Message(std::sync::Arc::new(attr_msg)));
                    }
                }
            }

            if !self.keep_i18n_attrs {
                node.attrs = non_i18n_attrs;
            }
        }

        self.visit_nodes_in_place(&mut node.children, message.as_mut());

        if let Some(msg) = message {
            node.i18n = Some(i18n::I18nMeta::Message(std::sync::Arc::new(msg)));
        }
    }

    fn visit_expansion_in_place(
        &mut self,
        expansion: &mut html::Expansion,
        current_message: Option<&mut i18n::Message>,
    ) {
        self.has_i18n_meta = true;
        let existing_meta = expansion.i18n.clone();
        let exp_node = html::Node::Expansion(expansion.clone());

        let message = if let Some(i18n::I18nMeta::Node(ref n)) = existing_meta
            && let i18n::Node::IcuPlaceholder(ref icu_ph) = **n
        {
            let name = icu_ph.name.clone();
            let meta_ref = existing_meta.as_ref().unwrap();
            let mut msg = self.generate_i18n_message(
                std::slice::from_ref(&exp_node),
                MetaInput::AstMeta(meta_ref),
                None,
            );
            if let Some(icu_name) = icu_from_i18n_message_mut(&mut msg) {
                icu_name.clone_from(&name);
            }
            if let Some(parent_msg) = current_message {
                parent_msg.placeholder_to_message.insert(name, msg.clone());
            }
            msg
        } else {
            let meta_input = match (current_message.as_deref(), existing_meta.as_ref()) {
                (Some(parent_msg), _) => MetaInput::Message(parent_msg),
                (None, Some(meta_ref)) => MetaInput::AstMeta(meta_ref),
                (None, None) => MetaInput::Empty,
            };
            self.generate_i18n_message(std::slice::from_ref(&exp_node), meta_input, None)
        };

        expansion.i18n = Some(i18n::I18nMeta::Message(std::sync::Arc::new(message)));
    }

    fn generate_i18n_message(
        &self,
        nodes: &[html::Node],
        meta: MetaInput<'_>,
        visit_node_fn: Option<VisitNodeFn<'_>>,
    ) -> i18n::Message {
        let parsed_meta = Self::parse_metadata(&meta);
        let factory = create_i18n_message_factory(
            self.retain_empty_tokens,
            self.preserve_significant_whitespace,
        );
        let mut message = factory.create_message(
            nodes,
            parsed_meta.meaning.as_deref(),
            parsed_meta.description.as_deref(),
            parsed_meta.custom_id.as_deref(),
            visit_node_fn,
        );
        Self::set_message_id(&mut message, &meta);
        self.set_legacy_ids(&mut message, &meta);
        message
    }

    fn parse_metadata(meta: &MetaInput<'_>) -> I18nMeta {
        match meta {
            MetaInput::Raw(s) => parse_i18n_meta(s),
            MetaInput::AstMeta(i18n::I18nMeta::Message(msg)) => I18nMetaBlock::from(&**msg),
            MetaInput::Message(msg) => I18nMetaBlock::from(*msg),
            MetaInput::AstMeta(i18n::I18nMeta::Node(_)) | MetaInput::Empty => {
                I18nMetaBlock::default()
            }
        }
    }

    fn set_message_id(message: &mut i18n::Message, meta: &MetaInput<'_>) {
        if message.id.is_empty() {
            let prev_id = match meta {
                MetaInput::AstMeta(i18n::I18nMeta::Message(m)) if !m.id.is_empty() => {
                    Some(m.id.clone())
                }
                MetaInput::Message(m) if !m.id.is_empty() => Some(m.id.clone()),
                _ => None,
            };
            message.id = prev_id.unwrap_or_else(|| decimal_digest(message));
        }
    }

    fn set_legacy_ids(&self, message: &mut i18n::Message, meta: &MetaInput<'_>) {
        if self.enable_i18n_legacy_message_id_format {
            message.legacy_ids = vec![compute_digest(message), compute_decimal_digest(message)];
        } else if !matches!(meta, MetaInput::Raw(_) | MetaInput::Empty) {
            let prev_msg: Option<&i18n::Message> = match meta {
                MetaInput::AstMeta(i18n::I18nMeta::Message(m)) => Some(m),
                MetaInput::Message(m) => Some(m),
                MetaInput::AstMeta(i18n::I18nMeta::Node(n)) => match &**n {
                    i18n::Node::IcuPlaceholder(ph) => ph.previous_message.as_deref(),
                    _ => None,
                },
                _ => None,
            };
            message.legacy_ids = prev_msg.map_or_else(Vec::new, |m| m.legacy_ids.clone());
        }
    }
}

/// Parses an `i18n` attribute value (`"@@id"`, `"description[@@id]"`, `"meaning|description[@@id]"`).
pub fn parse_i18n_meta(meta: &str) -> I18nMeta {
    let trimmed = meta.trim();
    if trimmed.is_empty() {
        return I18nMeta::default();
    }

    let (meaning_and_desc, custom_id) = match trimmed.find(I18N_ID_SEPARATOR) {
        Some(id_idx) => (&trimmed[..id_idx], &trimmed[id_idx + 2..]),
        None => (trimmed, ""),
    };

    let (meaning, description) = match meaning_and_desc.find(I18N_MEANING_SEPARATOR) {
        Some(desc_idx) => (
            &meaning_and_desc[..desc_idx],
            &meaning_and_desc[desc_idx + 1..],
        ),
        None => ("", meaning_and_desc),
    };

    I18nMeta {
        id: None,
        custom_id: Some(custom_id.to_string()),
        legacy_ids: Vec::new(),
        description: Some(description.to_string()),
        meaning: Some(meaning.to_string()),
    }
}

/// Converts [`I18nMeta`] to a Closure-Compiler [`JSDocComment`].
pub fn i18n_meta_to_js_doc(meta: &I18nMeta) -> JSDocComment {
    let mut tags: Vec<JSDocTag> = Vec::new();
    if let Some(desc) = meta.description.as_deref()
        && !desc.is_empty()
    {
        tags.push(JSDocTag::with_tag(JSDocTagName::Desc, Some(desc)));
    } else {
        tags.push(JSDocTag::with_tag(
            JSDocTagName::Suppress,
            Some("{msgDescriptions}"),
        ));
    }

    if let Some(meaning) = meta.meaning.as_deref()
        && !meaning.is_empty()
    {
        tags.push(JSDocTag::with_tag(JSDocTagName::Meaning, Some(meaning)));
    }

    js_doc_comment(tags)
}

fn is_possible_event_handler(property_name: &str) -> bool {
    let name = property_name.to_lowercase();
    name.len() > 2 && name != "only" && name.starts_with("on")
}
