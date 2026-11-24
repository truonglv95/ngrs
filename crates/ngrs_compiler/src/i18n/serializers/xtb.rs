//! Port of `@angular/compiler/src/i18n/serializers/xtb.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/i18n/serializers/xtb.ts`

use indexmap::IndexMap;

use crate::i18n::i18n_ast as i18n;
use crate::i18n::serializers::serializer::{
    I18nNodesMap, PlaceholderMapper, Serializer, SerializerLoadResult, SimplePlaceholderMapper,
};
use crate::i18n::serializers::xmb::{digest, to_public_name};
use crate::ml_parser::ast as ml;
use crate::ml_parser::lexer::TokenizeOptions;
use crate::ml_parser::xml_parser::XmlParser;
use crate::util::ParseError;

const TRANSLATIONS_TAG: &str = "translationbundle";
const TRANSLATION_TAG: &str = "translation";
const PLACEHOLDER_TAG: &str = "ph";

/// XTB (XML Translation Bundle) translation serializer.
#[derive(Debug, Clone, Copy, Default)]
pub struct Xtb;

impl Xtb {
    pub fn new() -> Self {
        Self
    }

    /// Loads raw `<translation id="...">...</translation>` bodies without eagerly parsing message
    /// bodies, allowing files containing non-Angular XTB entries to be inspected per message ID.
    pub fn load_raw(&self, content: &str, url: &str) -> Result<RawXtbBundle, String> {
        let mut xtb_parser = XtbParser::new();
        let (locale, msg_id_to_html, errors) = xtb_parser.parse(content, url);

        if !errors.is_empty() {
            let joined = errors
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n");
            return Err(format!("xtb parse errors:\n{joined}"));
        }

        Ok(RawXtbBundle {
            locale,
            url: url.to_string(),
            msg_id_to_html,
        })
    }
}

/// Lazily convertible XTB bundle supporting files that mix Angular and non-Angular messages.
#[derive(Debug, Clone)]
pub struct RawXtbBundle {
    pub locale: Option<String>,
    url: String,
    msg_id_to_html: IndexMap<String, String>,
}

impl RawXtbBundle {
    pub fn len(&self) -> usize {
        self.msg_id_to_html.len()
    }

    pub fn is_empty(&self) -> bool {
        self.msg_id_to_html.is_empty()
    }

    pub fn get(&self, msg_id: &str) -> Option<Result<Vec<i18n::Node>, String>> {
        let raw = self.msg_id_to_html.get(msg_id)?;
        let mut converter = XmlToI18n::new();
        let (nodes, errors) = converter.convert(raw, &self.url);
        if !errors.is_empty() {
            let joined = errors
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n");
            Some(Err(format!("xtb parse errors:\n{joined}")))
        } else {
            Some(Ok(nodes))
        }
    }
}

impl Serializer for Xtb {
    fn write(&self, _messages: &[i18n::Message], _locale: Option<&str>) -> Result<String, String> {
        Err("Unsupported".to_string())
    }

    fn load(&self, content: &str, url: &str) -> Result<SerializerLoadResult, String> {
        let mut xtb_parser = XtbParser::new();
        let (locale, msg_id_to_html, errors) = xtb_parser.parse(content, url);

        if !errors.is_empty() {
            let joined = errors
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n");
            return Err(format!("xtb parse errors:\n{joined}"));
        }

        // Delay conversion of XTB inner XML to i18n nodes so non-Angular messages in shared XTB
        // bundles do not fail `load` unless accessed (mirrors `createLazyProperty` in `xtb.ts`).
        let mut i18n_nodes_by_msg_id = I18nNodesMap::new();
        for (msg_id, html_str) in msg_id_to_html {
            let url_owned = url.to_string();
            i18n_nodes_by_msg_id.insert_lazy(msg_id, move || {
                let mut converter = XmlToI18n::new();
                let (i18n_nodes, e) = converter.convert(&html_str, &url_owned);
                if !e.is_empty() {
                    let joined = e
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join("\n");
                    Err(format!("xtb parse errors:\n{joined}"))
                } else {
                    Ok(i18n_nodes)
                }
            });
        }

        Ok(SerializerLoadResult {
            locale,
            i18n_nodes_by_msg_id,
        })
    }

    fn digest(&self, message: &i18n::Message) -> String {
        digest(message)
    }

    fn create_name_mapper(&self, message: &i18n::Message) -> Option<Box<dyn PlaceholderMapper>> {
        Some(Box::new(SimplePlaceholderMapper::new(
            message,
            to_public_name,
        )))
    }
}

struct XtbParser {
    bundle_depth: usize,
    errors: Vec<ParseError>,
    msg_id_to_html: IndexMap<String, String>,
    locale: Option<String>,
}

impl XtbParser {
    fn new() -> Self {
        Self {
            bundle_depth: 0,
            errors: Vec::new(),
            msg_id_to_html: IndexMap::new(),
            locale: None,
        }
    }

    fn parse(
        &mut self,
        xtb: &str,
        url: &str,
    ) -> (Option<String>, IndexMap<String, String>, Vec<ParseError>) {
        self.bundle_depth = 0;
        self.msg_id_to_html.clear();
        self.locale = None;

        // Do not parse ICU messages at this point as some messages might not originate from Angular.
        let xml = XmlParser::new().parse(xtb, url, &TokenizeOptions::default());
        self.errors = xml.errors;
        ml::visit_all(self, &xml.root_nodes, &mut ());

        (
            self.locale.take(),
            std::mem::take(&mut self.msg_id_to_html),
            std::mem::take(&mut self.errors),
        )
    }

    fn add_error(&mut self, node_span: &crate::util::ParseSourceSpan, message: impl Into<String>) {
        self.errors
            .push(ParseError::new(node_span.clone(), message));
    }
}

impl ml::Visitor for XtbParser {
    fn visit_element(
        &mut self,
        element: &ml::Element,
        _context: &mut dyn std::any::Any,
    ) -> Option<ml::Node> {
        match element.name.as_str() {
            TRANSLATIONS_TAG => {
                self.bundle_depth += 1;
                if self.bundle_depth > 1 {
                    self.add_error(
                        &element.source_span,
                        format!("<{TRANSLATIONS_TAG}> elements can not be nested"),
                    );
                }
                if let Some(lang_attr) = element.attrs.iter().find(|attr| attr.name == "lang") {
                    self.locale = Some(lang_attr.value.clone());
                }
                ml::visit_all(self, &element.children, &mut ());
                self.bundle_depth -= 1;
            }
            TRANSLATION_TAG => {
                if let Some(id_attr) = element.attrs.iter().find(|attr| attr.name == "id") {
                    let id = id_attr.value.clone();
                    if self.msg_id_to_html.contains_key(&id) {
                        self.add_error(
                            &element.source_span,
                            format!("Duplicated translations for msg {id}"),
                        );
                    } else {
                        let inner_text_start = element.start_source_span.end.offset;
                        let inner_text_end = element
                            .end_source_span
                            .as_ref()
                            .map_or(inner_text_start, |s| s.start.offset);
                        let content = &element.start_source_span.start.file.content;
                        let inner_text = if inner_text_start < inner_text_end {
                            content.get(inner_text_start..inner_text_end).unwrap_or("")
                        } else {
                            ""
                        };
                        self.msg_id_to_html.insert(id, inner_text.to_string());
                    }
                } else {
                    self.add_error(
                        &element.source_span,
                        format!("<{TRANSLATION_TAG}> misses the \"id\" attribute"),
                    );
                }
            }
            _ => {
                self.add_error(&element.source_span, "Unexpected tag");
            }
        }
        None
    }

    fn visit_attribute(
        &mut self,
        _attribute: &ml::Attribute,
        _context: &mut dyn std::any::Any,
    ) -> Option<ml::Node> {
        None
    }

    fn visit_text(
        &mut self,
        _text: &ml::Text,
        _context: &mut dyn std::any::Any,
    ) -> Option<ml::Node> {
        None
    }

    fn visit_comment(
        &mut self,
        _comment: &ml::Comment,
        _context: &mut dyn std::any::Any,
    ) -> Option<ml::Node> {
        None
    }

    fn visit_expansion(
        &mut self,
        _expansion: &ml::Expansion,
        _context: &mut dyn std::any::Any,
    ) -> Option<ml::Node> {
        None
    }

    fn visit_expansion_case(
        &mut self,
        _expansion_case: &ml::ExpansionCase,
        _context: &mut dyn std::any::Any,
    ) -> Option<ml::Node> {
        None
    }

    fn visit_block(
        &mut self,
        _block: &ml::Block,
        _context: &mut dyn std::any::Any,
    ) -> Option<ml::Node> {
        None
    }

    fn visit_block_parameter(
        &mut self,
        _parameter: &ml::BlockParameter,
        _context: &mut dyn std::any::Any,
    ) -> Option<ml::Node> {
        None
    }

    fn visit_let_declaration(
        &mut self,
        _decl: &ml::LetDeclaration,
        _context: &mut dyn std::any::Any,
    ) -> Option<ml::Node> {
        None
    }
}

struct XmlToI18n {
    errors: Vec<ParseError>,
}

impl XmlToI18n {
    fn new() -> Self {
        Self { errors: Vec::new() }
    }

    fn convert(&mut self, message: &str, url: &str) -> (Vec<i18n::Node>, Vec<ParseError>) {
        let options = TokenizeOptions {
            tokenize_expansion_forms: Some(true),
            ..Default::default()
        };
        let xml_icu = XmlParser::new().parse(message, url, &options);
        self.errors = xml_icu.errors;

        let i18n_nodes = if !self.errors.is_empty() || xml_icu.root_nodes.is_empty() {
            Vec::new()
        } else {
            self.visit_nodes(&xml_icu.root_nodes)
        };

        (i18n_nodes, std::mem::take(&mut self.errors))
    }

    fn visit_nodes(&mut self, nodes: &[ml::Node]) -> Vec<i18n::Node> {
        let mut out = Vec::new();
        for node in nodes {
            match node {
                ml::Node::Text(text) => {
                    out.push(i18n::Node::Text(i18n::Text::new(
                        text.value.clone(),
                        text.source_span.clone(),
                    )));
                }
                ml::Node::Expansion(icu) => {
                    let mut case_map = IndexMap::new();
                    for icu_case in &icu.cases {
                        let case_nodes = self.visit_nodes(&icu_case.expression);
                        case_map.insert(
                            icu_case.value.clone(),
                            i18n::Node::Container(i18n::Container::new(
                                case_nodes,
                                icu.source_span.clone(),
                            )),
                        );
                    }
                    out.push(i18n::Node::Icu(i18n::Icu::new(
                        icu.switch_value.clone(),
                        icu.r#type.clone(),
                        case_map,
                        icu.source_span.clone(),
                        None,
                    )));
                }
                ml::Node::Element(el) => {
                    if el.name == PLACEHOLDER_TAG {
                        if let Some(name_attr) = el.attrs.iter().find(|a| a.name == "name") {
                            out.push(i18n::Node::Placeholder(i18n::Placeholder::new(
                                "",
                                name_attr.value.clone(),
                                el.source_span.clone(),
                            )));
                        } else {
                            self.errors.push(ParseError::new(
                                el.source_span.clone(),
                                format!("<{PLACEHOLDER_TAG}> misses the \"name\" attribute"),
                            ));
                        }
                    } else {
                        self.errors
                            .push(ParseError::new(el.source_span.clone(), "Unexpected tag"));
                    }
                }
                _ => {}
            }
        }
        out
    }
}
