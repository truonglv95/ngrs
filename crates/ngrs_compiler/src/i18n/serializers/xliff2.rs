//! Port of `@angular/compiler/src/i18n/serializers/xliff2.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/i18n/serializers/xliff2.ts`

use indexmap::IndexMap;

use crate::i18n::digest::decimal_digest;
use crate::i18n::i18n_ast as i18n;
use crate::i18n::serializers::serializer::{Serializer, SerializerLoadResult};
use crate::i18n::serializers::xml_helper as xml;
use crate::ml_parser::ast as ml;
use crate::ml_parser::lexer::TokenizeOptions;
use crate::ml_parser::xml_parser::XmlParser;
use crate::util::ParseError;

const VERSION: &str = "2.0";
const XMLNS: &str = "urn:oasis:names:tc:xliff:document:2.0";
const DEFAULT_SOURCE_LANG: &str = "en";
const PLACEHOLDER_TAG: &str = "ph";
const PLACEHOLDER_SPANNING_TAG: &str = "pc";
const MARKER_TAG: &str = "mrk";

const XLIFF_TAG: &str = "xliff";
const SOURCE_TAG: &str = "source";
const TARGET_TAG: &str = "target";
const UNIT_TAG: &str = "unit";

/// XLIFF 2.0 translation serializer.
#[derive(Debug, Clone, Copy, Default)]
pub struct Xliff2;

impl Xliff2 {
    pub fn new() -> Self {
        Self
    }
}

impl Serializer for Xliff2 {
    fn write(&self, messages: &[i18n::Message], locale: Option<&str>) -> Result<String, String> {
        let mut visitor = WriteVisitor::new();
        let mut units: Vec<xml::Node> = Vec::new();

        for message in messages {
            let mut unit = xml::Tag::new(UNIT_TAG, [("id", message.id.as_str())], Vec::new());
            let mut notes = xml::Tag::new("notes", std::iter::empty::<(&str, &str)>(), Vec::new());

            if !message.description.is_empty() || !message.meaning.is_empty() {
                if !message.description.is_empty() {
                    notes.children.push(xml::cr(8));
                    notes.children.push(xml::Node::Tag(xml::Tag::new(
                        "note",
                        [("category", "description")],
                        vec![xml::Node::Text(xml::Text::new(&message.description))],
                    )));
                }

                if !message.meaning.is_empty() {
                    notes.children.push(xml::cr(8));
                    notes.children.push(xml::Node::Tag(xml::Tag::new(
                        "note",
                        [("category", "meaning")],
                        vec![xml::Node::Text(xml::Text::new(&message.meaning))],
                    )));
                }
            }

            for source in &message.sources {
                let loc = if source.end_line != source.start_line {
                    format!(
                        "{}:{},{}",
                        source.file_path, source.start_line, source.end_line
                    )
                } else {
                    format!("{}:{}", source.file_path, source.start_line)
                };
                notes.children.push(xml::cr(8));
                notes.children.push(xml::Node::Tag(xml::Tag::new(
                    "note",
                    [("category", "location")],
                    vec![xml::Node::Text(xml::Text::new(&loc))],
                )));
            }

            notes.children.push(xml::cr(6));
            unit.children.push(xml::cr(6));
            unit.children.push(xml::Node::Tag(notes));

            let segment = xml::Tag::new(
                "segment",
                std::iter::empty::<(&str, &str)>(),
                vec![
                    xml::cr(8),
                    xml::Node::Tag(xml::Tag::new(
                        SOURCE_TAG,
                        std::iter::empty::<(&str, &str)>(),
                        visitor.serialize(&message.nodes),
                    )),
                    xml::cr(6),
                ],
            );

            unit.children.push(xml::cr(6));
            unit.children.push(xml::Node::Tag(segment));
            unit.children.push(xml::cr(4));

            units.push(xml::cr(4));
            units.push(xml::Node::Tag(unit));
        }

        units.push(xml::cr(2));
        let file = xml::Tag::new(
            "file",
            [("original", "ng.template"), ("id", "ngi18n")],
            units,
        );

        let src_lang = locale
            .filter(|s| !s.is_empty())
            .unwrap_or(DEFAULT_SOURCE_LANG);
        let xliff = xml::Tag::new(
            XLIFF_TAG,
            [("version", VERSION), ("xmlns", XMLNS), ("srcLang", src_lang)],
            vec![xml::cr(2), xml::Node::Tag(file), xml::cr(0)],
        );

        Ok(xml::serialize(&[
            xml::Node::Declaration(xml::Declaration::new([
                ("version", "1.0"),
                ("encoding", "UTF-8"),
            ])),
            xml::cr(0),
            xml::Node::Tag(xliff),
            xml::cr(0),
        ]))
    }

    fn load(&self, content: &str, url: &str) -> Result<SerializerLoadResult, String> {
        let mut xliff2_parser = Xliff2Parser::new();
        let (locale, msg_id_to_html, mut errors) = xliff2_parser.parse(content, url);

        let mut i18n_nodes_by_msg_id: IndexMap<String, Vec<i18n::Node>> = IndexMap::new();
        let mut converter = XmlToI18n::new();

        for (msg_id, html_str) in msg_id_to_html {
            let (i18n_nodes, e) = converter.convert(&html_str, url);
            errors.extend(e);
            i18n_nodes_by_msg_id.insert(msg_id, i18n_nodes);
        }

        if !errors.is_empty() {
            let joined = errors
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n");
            return Err(format!("xliff2 parse errors:\n{joined}"));
        }

        Ok(SerializerLoadResult {
            locale,
            i18n_nodes_by_msg_id: i18n_nodes_by_msg_id.into(),
        })
    }

    fn digest(&self, message: &i18n::Message) -> String {
        decimal_digest(message)
    }
}

struct WriteVisitor {
    next_placeholder_id: usize,
}

impl WriteVisitor {
    fn new() -> Self {
        Self {
            next_placeholder_id: 0,
        }
    }

    fn next_id(&mut self) -> String {
        let id = self.next_placeholder_id;
        self.next_placeholder_id += 1;
        id.to_string()
    }

    fn serialize(&mut self, nodes: &[i18n::Node]) -> Vec<xml::Node> {
        self.next_placeholder_id = 0;
        nodes.iter().flat_map(|node| node.visit(self, ())).collect()
    }
}

impl i18n::Visitor<()> for WriteVisitor {
    type Result = Vec<xml::Node>;

    fn visit_text(&mut self, text: &i18n::Text, _context: ()) -> Vec<xml::Node> {
        vec![xml::Node::Text(xml::Text::new(&text.value))]
    }

    fn visit_container(&mut self, container: &i18n::Container, _context: ()) -> Vec<xml::Node> {
        container
            .children
            .iter()
            .flat_map(|node| node.visit(self, ()))
            .collect()
    }

    fn visit_icu(&mut self, icu: &i18n::Icu, _context: ()) -> Vec<xml::Node> {
        let exp_ph = icu
            .expression_placeholder
            .as_deref()
            .unwrap_or("undefined");
        let mut nodes = vec![xml::Node::Text(xml::Text::new(&format!(
            "{{{exp_ph}, {}, ",
            icu.r#type
        )))];

        for (case_key, case_node) in &icu.cases {
            nodes.push(xml::Node::Text(xml::Text::new(&format!("{case_key} {{"))));
            nodes.extend(case_node.visit(self, ()));
            nodes.push(xml::Node::Text(xml::Text::new("} ")));
        }

        nodes.push(xml::Node::Text(xml::Text::new("}")));
        nodes
    }

    fn visit_tag_placeholder(&mut self, ph: &i18n::TagPlaceholder, _context: ()) -> Vec<xml::Node> {
        let tag_type = get_type_for_tag(&ph.tag);

        if ph.is_void {
            let id_str = self.next_id();
            let disp = format!("<{}/>", ph.tag);
            let tag_ph = xml::Tag::new(
                PLACEHOLDER_TAG,
                [
                    ("id", id_str.as_str()),
                    ("equiv", ph.start_name.as_str()),
                    ("type", tag_type),
                    ("disp", disp.as_str()),
                ],
                Vec::new(),
            );
            return vec![xml::Node::Tag(tag_ph)];
        }

        let id_str = self.next_id();
        let disp_start = format!("<{}>", ph.tag);
        let disp_end = format!("</{}>", ph.tag);
        let mut tag_pc = xml::Tag::new(
            PLACEHOLDER_SPANNING_TAG,
            [
                ("id", id_str.as_str()),
                ("equivStart", ph.start_name.as_str()),
                ("equivEnd", ph.close_name.as_str()),
                ("type", tag_type),
                ("dispStart", disp_start.as_str()),
                ("dispEnd", disp_end.as_str()),
            ],
            Vec::new(),
        );
        let nodes: Vec<xml::Node> = ph
            .children
            .iter()
            .flat_map(|node| node.visit(self, ()))
            .collect();
        if !nodes.is_empty() {
            tag_pc.children.extend(nodes);
        } else {
            tag_pc.children.push(xml::Node::Text(xml::Text::new("")));
        }

        vec![xml::Node::Tag(tag_pc)]
    }

    fn visit_placeholder(&mut self, ph: &i18n::Placeholder, _context: ()) -> Vec<xml::Node> {
        let id_str = self.next_id();
        let disp = format!("{{{{{}}}}}", ph.value);
        vec![xml::Node::Tag(xml::Tag::new(
            PLACEHOLDER_TAG,
            [
                ("id", id_str.as_str()),
                ("equiv", ph.name.as_str()),
                ("disp", disp.as_str()),
            ],
            Vec::new(),
        ))]
    }

    fn visit_block_placeholder(
        &mut self,
        ph: &i18n::BlockPlaceholder,
        _context: (),
    ) -> Vec<xml::Node> {
        let id_str = self.next_id();
        let disp_start = format!("@{}", ph.name);
        let mut tag_pc = xml::Tag::new(
            PLACEHOLDER_SPANNING_TAG,
            [
                ("id", id_str.as_str()),
                ("equivStart", ph.start_name.as_str()),
                ("equivEnd", ph.close_name.as_str()),
                ("type", "other"),
                ("dispStart", disp_start.as_str()),
                ("dispEnd", "}"),
            ],
            Vec::new(),
        );
        let nodes: Vec<xml::Node> = ph
            .children
            .iter()
            .flat_map(|node| node.visit(self, ()))
            .collect();
        if !nodes.is_empty() {
            tag_pc.children.extend(nodes);
        } else {
            tag_pc.children.push(xml::Node::Text(xml::Text::new("")));
        }

        vec![xml::Node::Tag(tag_pc)]
    }

    fn visit_icu_placeholder(&mut self, ph: &i18n::IcuPlaceholder, _context: ()) -> Vec<xml::Node> {
        let cases = ph
            .value
            .cases
            .keys()
            .map(|v| format!("{v} {{...}}"))
            .collect::<Vec<_>>()
            .join(" ");
        let id_str = self.next_id();
        let disp = format!("{{{}, {}, {cases}}}", ph.value.expression, ph.value.r#type);
        vec![xml::Node::Tag(xml::Tag::new(
            PLACEHOLDER_TAG,
            [
                ("id", id_str.as_str()),
                ("equiv", ph.name.as_str()),
                ("disp", disp.as_str()),
            ],
            Vec::new(),
        ))]
    }
}

struct Xliff2Parser {
    unit_ml_string: Option<String>,
    errors: Vec<ParseError>,
    msg_id_to_html: IndexMap<String, String>,
    locale: Option<String>,
}

impl Xliff2Parser {
    fn new() -> Self {
        Self {
            unit_ml_string: None,
            errors: Vec::new(),
            msg_id_to_html: IndexMap::new(),
            locale: None,
        }
    }

    fn parse(
        &mut self,
        xliff: &str,
        url: &str,
    ) -> (Option<String>, IndexMap<String, String>, Vec<ParseError>) {
        self.unit_ml_string = None;
        self.msg_id_to_html.clear();
        self.locale = None;

        let xml = XmlParser::new().parse(xliff, url, &TokenizeOptions::default());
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

impl ml::Visitor for Xliff2Parser {
    fn visit_element(
        &mut self,
        element: &ml::Element,
        _context: &mut dyn std::any::Any,
    ) -> Option<ml::Node> {
        match element.name.as_str() {
            UNIT_TAG => {
                self.unit_ml_string = None;
                if let Some(id_attr) = element.attrs.iter().find(|attr| attr.name == "id") {
                    let id = id_attr.value.clone();
                    if self.msg_id_to_html.contains_key(&id) {
                        self.add_error(
                            &element.source_span,
                            format!("Duplicated translations for msg {id}"),
                        );
                    } else {
                        ml::visit_all(self, &element.children, &mut ());
                        if let Some(unit_str) = self.unit_ml_string.take() {
                            self.msg_id_to_html.insert(id, unit_str);
                        } else {
                            self.add_error(
                                &element.source_span,
                                format!("Message {id} misses a translation"),
                            );
                        }
                    }
                } else {
                    self.add_error(
                        &element.source_span,
                        format!("<{UNIT_TAG}> misses the \"id\" attribute"),
                    );
                }
            }
            SOURCE_TAG => {}
            TARGET_TAG => {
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
                self.unit_ml_string = Some(inner_text.to_string());
            }
            XLIFF_TAG => {
                if let Some(locale_attr) = element.attrs.iter().find(|attr| attr.name == "trgLang")
                {
                    self.locale = Some(locale_attr.value.clone());
                }
                if let Some(version_attr) = element.attrs.iter().find(|attr| attr.name == "version")
                {
                    let version = &version_attr.value;
                    if version != "2.0" {
                        self.add_error(
                            &element.source_span,
                            format!(
                                "The XLIFF file version {version} is not compatible with XLIFF 2.0 serializer"
                            ),
                        );
                    } else {
                        ml::visit_all(self, &element.children, &mut ());
                    }
                }
            }
            _ => {
                ml::visit_all(self, &element.children, &mut ());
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
                ml::Node::Element(el) => match el.name.as_str() {
                    PLACEHOLDER_TAG => {
                        if let Some(name_attr) = el.attrs.iter().find(|a| a.name == "equiv") {
                            out.push(i18n::Node::Placeholder(i18n::Placeholder::new(
                                "",
                                name_attr.value.clone(),
                                el.source_span.clone(),
                            )));
                        } else {
                            self.errors.push(ParseError::new(
                                el.source_span.clone(),
                                format!("<{PLACEHOLDER_TAG}> misses the \"equiv\" attribute"),
                            ));
                        }
                    }
                    PLACEHOLDER_SPANNING_TAG => {
                        let start_attr = el.attrs.iter().find(|a| a.name == "equivStart");
                        let end_attr = el.attrs.iter().find(|a| a.name == "equivEnd");
                        match (start_attr, end_attr) {
                            (None, _) => {
                                self.errors.push(ParseError::new(
                                    el.source_span.clone(),
                                    format!(
                                        "<{PLACEHOLDER_TAG}> misses the \"equivStart\" attribute"
                                    ),
                                ));
                            }
                            (Some(_), None) => {
                                self.errors.push(ParseError::new(
                                    el.source_span.clone(),
                                    format!(
                                        "<{PLACEHOLDER_TAG}> misses the \"equivEnd\" attribute"
                                    ),
                                ));
                            }
                            (Some(start), Some(end)) => {
                                out.push(i18n::Node::Placeholder(i18n::Placeholder::new(
                                    "",
                                    start.value.clone(),
                                    el.source_span.clone(),
                                )));
                                out.extend(self.visit_nodes(&el.children));
                                out.push(i18n::Node::Placeholder(i18n::Placeholder::new(
                                    "",
                                    end.value.clone(),
                                    el.source_span.clone(),
                                )));
                            }
                        }
                    }
                    MARKER_TAG => {
                        out.extend(self.visit_nodes(&el.children));
                    }
                    _ => {
                        self.errors
                            .push(ParseError::new(el.source_span.clone(), "Unexpected tag"));
                    }
                },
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
                _ => {}
            }
        }
        out
    }
}

fn get_type_for_tag(tag: &str) -> &'static str {
    match tag.to_lowercase().as_str() {
        "br" | "b" | "i" | "u" => "fmt",
        "img" => "image",
        "a" => "link",
        _ => "other",
    }
}
