//! Port of `@angular/compiler/src/i18n/message_bundle.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/i18n/message_bundle.ts`

use std::collections::HashMap;

use indexmap::IndexMap;

use crate::i18n::extractor_merger::extract_messages;
use crate::i18n::i18n_ast as i18n;
use crate::i18n::serializers::serializer::{PlaceholderMapper, Serializer};
use crate::ml_parser::html_parser::HtmlParser;
use crate::ml_parser::html_whitespaces::{WhitespaceVisitor, visit_all_with_siblings};
use crate::ml_parser::lexer::TokenizeOptions;
use crate::util::ParseError;

/// A container for messages extracted from templates.
pub struct MessageBundle {
    html_parser: HtmlParser,
    implicit_tags: Vec<String>,
    implicit_attrs: HashMap<String, Vec<String>>,
    locale: Option<String>,
    preserve_whitespace: bool,
    messages: Vec<i18n::Message>,
}

impl MessageBundle {
    /// Creates a new [`MessageBundle`].
    pub fn new(
        html_parser: HtmlParser,
        implicit_tags: Vec<String>,
        implicit_attrs: HashMap<String, Vec<String>>,
        locale: Option<String>,
        preserve_whitespace: bool,
    ) -> Self {
        Self {
            html_parser,
            implicit_tags,
            implicit_attrs,
            locale,
            preserve_whitespace,
            messages: Vec::new(),
        }
    }

    /// Parses `source` and appends any extracted translatable messages to this bundle.
    pub fn update_from_template(&mut self, source: &str, url: &str) -> Vec<ParseError> {
        let options = TokenizeOptions {
            tokenize_expansion_forms: Some(true),
            ..Default::default()
        };
        let html_parser_result = self.html_parser.parse(source, url, &options);

        if !html_parser_result.errors.is_empty() {
            return html_parser_result.errors;
        }

        let root_nodes = if self.preserve_whitespace {
            html_parser_result.root_nodes
        } else {
            let mut ws_visitor = WhitespaceVisitor::new(false);
            visit_all_with_siblings(&mut ws_visitor, &html_parser_result.root_nodes)
        };

        let i18n_parser_result = extract_messages(
            &root_nodes,
            &self.implicit_tags,
            &self.implicit_attrs,
            self.preserve_whitespace,
        );

        if !i18n_parser_result.errors.is_empty() {
            return i18n_parser_result.errors;
        }

        self.messages.extend(i18n_parser_result.messages);
        Vec::new()
    }

    /// Returns extracted messages in the internal format.
    pub fn get_messages(&self) -> &[i18n::Message] {
        &self.messages
    }

    /// Deduplicates messages by ID, maps placeholder names if required by `serializer`, and writes
    /// the serialized output.
    pub fn write(
        &self,
        serializer: &dyn Serializer,
        filter_sources: Option<&dyn Fn(&str) -> String>,
    ) -> Result<String, String> {
        let mut messages: IndexMap<String, i18n::Message> = IndexMap::new();
        let mut mapper_visitor = MapPlaceholderNames;

        for message in &self.messages {
            let id = serializer.digest(message);
            if let Some(existing) = messages.get_mut(&id) {
                existing.sources.extend(message.sources.iter().cloned());
            } else {
                messages.insert(id, message.clone());
            }
        }

        let mut msg_list = Vec::with_capacity(messages.len());
        for (id, src) in messages {
            let mapper = serializer.create_name_mapper(&src);
            let nodes = match mapper.as_deref() {
                Some(m) => mapper_visitor.convert(&src.nodes, m),
                None => src.nodes,
            };
            let mut transformed = i18n::Message::new(
                nodes,
                IndexMap::new(),
                IndexMap::new(),
                src.meaning,
                src.description,
                id,
            );
            transformed.sources = src.sources;
            if let Some(filter) = filter_sources {
                for source in &mut transformed.sources {
                    source.file_path = filter(&source.file_path);
                }
            }
            msg_list.push(transformed);
        }

        serializer.write(&msg_list, self.locale.as_deref())
    }
}

struct MapPlaceholderNames;

impl MapPlaceholderNames {
    fn convert(&mut self, nodes: &[i18n::Node], mapper: &dyn PlaceholderMapper) -> Vec<i18n::Node> {
        nodes.iter().map(|n| n.visit(self, mapper)).collect()
    }
}

impl<'a> i18n::Visitor<&'a dyn PlaceholderMapper> for MapPlaceholderNames {
    type Result = i18n::Node;

    fn visit_text(&mut self, text: &i18n::Text, _mapper: &'a dyn PlaceholderMapper) -> i18n::Node {
        i18n::Node::Text(i18n::Text::new(
            text.value.clone(),
            text.source_span.clone(),
        ))
    }

    fn visit_container(
        &mut self,
        container: &i18n::Container,
        mapper: &'a dyn PlaceholderMapper,
    ) -> i18n::Node {
        let children = container
            .children
            .iter()
            .map(|n| n.visit(self, mapper))
            .collect();
        i18n::Node::Container(i18n::Container::new(
            children,
            container.source_span.clone(),
        ))
    }

    fn visit_icu(&mut self, icu: &i18n::Icu, mapper: &'a dyn PlaceholderMapper) -> i18n::Node {
        let mut cases = IndexMap::with_capacity(icu.cases.len());
        for (k, v) in &icu.cases {
            cases.insert(k.clone(), v.visit(self, mapper));
        }
        i18n::Node::Icu(i18n::Icu::new(
            icu.expression.clone(),
            icu.r#type.clone(),
            cases,
            icu.source_span.clone(),
            icu.expression_placeholder.clone(),
        ))
    }

    fn visit_tag_placeholder(
        &mut self,
        ph: &i18n::TagPlaceholder,
        mapper: &'a dyn PlaceholderMapper,
    ) -> i18n::Node {
        let start_name = mapper
            .to_public_name(&ph.start_name)
            .unwrap_or_else(|| ph.start_name.clone());
        let close_name = if ph.close_name.is_empty() {
            String::new()
        } else {
            mapper
                .to_public_name(&ph.close_name)
                .unwrap_or_else(|| ph.close_name.clone())
        };
        let children = ph.children.iter().map(|n| n.visit(self, mapper)).collect();
        i18n::Node::TagPlaceholder(i18n::TagPlaceholder::new(
            ph.tag.clone(),
            ph.attrs.clone(),
            start_name,
            close_name,
            children,
            ph.is_void,
            ph.source_span.clone(),
            ph.start_source_span.clone(),
            ph.end_source_span.clone(),
        ))
    }

    fn visit_placeholder(
        &mut self,
        ph: &i18n::Placeholder,
        mapper: &'a dyn PlaceholderMapper,
    ) -> i18n::Node {
        let name = mapper
            .to_public_name(&ph.name)
            .unwrap_or_else(|| ph.name.clone());
        i18n::Node::Placeholder(i18n::Placeholder::new(
            ph.value.clone(),
            name,
            ph.source_span.clone(),
        ))
    }

    fn visit_icu_placeholder(
        &mut self,
        ph: &i18n::IcuPlaceholder,
        mapper: &'a dyn PlaceholderMapper,
    ) -> i18n::Node {
        let name = mapper
            .to_public_name(&ph.name)
            .unwrap_or_else(|| ph.name.clone());
        i18n::Node::IcuPlaceholder(i18n::IcuPlaceholder::new(
            ph.value.clone(),
            name,
            ph.source_span.clone(),
        ))
    }

    fn visit_block_placeholder(
        &mut self,
        ph: &i18n::BlockPlaceholder,
        mapper: &'a dyn PlaceholderMapper,
    ) -> i18n::Node {
        let start_name = mapper
            .to_public_name(&ph.start_name)
            .unwrap_or_else(|| ph.start_name.clone());
        let close_name = if ph.close_name.is_empty() {
            String::new()
        } else {
            mapper
                .to_public_name(&ph.close_name)
                .unwrap_or_else(|| ph.close_name.clone())
        };
        let children = ph.children.iter().map(|n| n.visit(self, mapper)).collect();
        i18n::Node::BlockPlaceholder(i18n::BlockPlaceholder::new(
            ph.name.clone(),
            ph.parameters.clone(),
            start_name,
            close_name,
            children,
            ph.source_span.clone(),
            ph.start_source_span.clone(),
            ph.end_source_span.clone(),
        ))
    }
}
