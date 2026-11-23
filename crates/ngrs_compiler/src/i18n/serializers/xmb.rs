//! Port of `@angular/compiler/src/i18n/serializers/xmb.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/i18n/serializers/xmb.ts`

use indexmap::IndexMap;

use crate::i18n::digest::decimal_digest;
use crate::i18n::i18n_ast as i18n;
use crate::i18n::serializers::serializer::{
    PlaceholderMapper, Serializer, SerializerLoadResult, SimplePlaceholderMapper,
};
use crate::i18n::serializers::xml_helper as xml;

const XMB_HANDLER: &str = "angular";
const MESSAGES_TAG: &str = "messagebundle";
const MESSAGE_TAG: &str = "msg";
const PLACEHOLDER_TAG: &str = "ph";
const EXAMPLE_TAG: &str = "ex";
const SOURCE_TAG: &str = "source";

const DOCTYPE: &str = r#"<!ELEMENT messagebundle (msg)*>
<!ATTLIST messagebundle class CDATA #IMPLIED>

<!ELEMENT msg (#PCDATA|ph|source)*>
<!ATTLIST msg id CDATA #IMPLIED>
<!ATTLIST msg seq CDATA #IMPLIED>
<!ATTLIST msg name CDATA #IMPLIED>
<!ATTLIST msg desc CDATA #IMPLIED>
<!ATTLIST msg meaning CDATA #IMPLIED>
<!ATTLIST msg obsolete (obsolete) #IMPLIED>
<!ATTLIST msg xml:space (default|preserve) "default">
<!ATTLIST msg is_hidden CDATA #IMPLIED>

<!ELEMENT source (#PCDATA)>

<!ELEMENT ph (#PCDATA|ex)*>
<!ATTLIST ph name CDATA #REQUIRED>

<!ELEMENT ex (#PCDATA)>"#;

/// XMB (XML Message Bundle) translation serializer.
#[derive(Debug, Clone, Copy, Default)]
pub struct Xmb;

impl Xmb {
    pub fn new() -> Self {
        Self
    }
}

impl Serializer for Xmb {
    fn write(&self, messages: &[i18n::Message], _locale: Option<&str>) -> Result<String, String> {
        let mut visitor = WriteVisitor;
        let mut root_node = xml::Tag::new(
            MESSAGES_TAG,
            [("handler", XMB_HANDLER)],
            Vec::new(),
        );

        for message in messages {
            let mut attrs: IndexMap<&str, &str> = IndexMap::new();
            attrs.insert("id", message.id.as_str());

            if !message.description.is_empty() {
                attrs.insert("desc", message.description.as_str());
            }

            if !message.meaning.is_empty() {
                attrs.insert("meaning", message.meaning.as_str());
            }

            let mut msg_children: Vec<xml::Node> = Vec::new();
            for source in &message.sources {
                let loc = if source.end_line != source.start_line {
                    format!(
                        "{}:{},{}",
                        source.file_path, source.start_line, source.end_line
                    )
                } else {
                    format!("{}:{}", source.file_path, source.start_line)
                };
                msg_children.push(xml::Node::Tag(xml::Tag::new(
                    SOURCE_TAG,
                    std::iter::empty::<(&str, &str)>(),
                    vec![xml::Node::Text(xml::Text::new(&loc))],
                )));
            }
            msg_children.extend(visitor.serialize(&message.nodes));

            root_node.children.push(xml::cr(2));
            root_node
                .children
                .push(xml::Node::Tag(xml::Tag::new(MESSAGE_TAG, attrs, msg_children)));
        }

        root_node.children.push(xml::cr(0));

        let mut root = xml::Node::Tag(root_node);
        add_default_examples(&mut root);

        Ok(xml::serialize(&[
            xml::Node::Declaration(xml::Declaration::new([
                ("version", "1.0"),
                ("encoding", "UTF-8"),
            ])),
            xml::cr(0),
            xml::Node::Doctype(xml::Doctype::new(MESSAGES_TAG, DOCTYPE)),
            xml::cr(0),
            root,
            xml::cr(0),
        ]))
    }

    fn load(&self, _content: &str, _url: &str) -> Result<SerializerLoadResult, String> {
        Err("Unsupported".to_string())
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

struct WriteVisitor;

impl WriteVisitor {
    fn serialize(&mut self, nodes: &[i18n::Node]) -> Vec<xml::Node> {
        nodes.iter().flat_map(|node| node.visit(self, ())).collect()
    }
}

impl i18n::Visitor<()> for WriteVisitor {
    type Result = Vec<xml::Node>;

    fn visit_text(&mut self, text: &i18n::Text, _context: ()) -> Vec<xml::Node> {
        vec![xml::Node::Text(xml::Text::new(&text.value))]
    }

    fn visit_container(&mut self, container: &i18n::Container, _context: ()) -> Vec<xml::Node> {
        self.serialize(&container.children)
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
        let start_tag_as_text = xml::Node::Text(xml::Text::new(&format!("<{}>", ph.tag)));
        let start_ex = xml::Node::Tag(xml::Tag::new(
            EXAMPLE_TAG,
            std::iter::empty::<(&str, &str)>(),
            vec![start_tag_as_text.clone()],
        ));
        let start_tag_ph = xml::Node::Tag(xml::Tag::new(
            PLACEHOLDER_TAG,
            [("name", ph.start_name.as_str())],
            vec![start_ex, start_tag_as_text],
        ));
        if ph.is_void {
            return vec![start_tag_ph];
        }

        let close_tag_as_text = xml::Node::Text(xml::Text::new(&format!("</{}>", ph.tag)));
        let close_ex = xml::Node::Tag(xml::Tag::new(
            EXAMPLE_TAG,
            std::iter::empty::<(&str, &str)>(),
            vec![close_tag_as_text.clone()],
        ));
        let close_tag_ph = xml::Node::Tag(xml::Tag::new(
            PLACEHOLDER_TAG,
            [("name", ph.close_name.as_str())],
            vec![close_ex, close_tag_as_text],
        ));

        let mut out = vec![start_tag_ph];
        out.extend(self.serialize(&ph.children));
        out.push(close_tag_ph);
        out
    }

    fn visit_placeholder(&mut self, ph: &i18n::Placeholder, _context: ()) -> Vec<xml::Node> {
        let interpolation_as_text =
            xml::Node::Text(xml::Text::new(&format!("{{{{{}}}}}", ph.value)));
        let ex_tag = xml::Node::Tag(xml::Tag::new(
            EXAMPLE_TAG,
            std::iter::empty::<(&str, &str)>(),
            vec![interpolation_as_text.clone()],
        ));
        vec![xml::Node::Tag(xml::Tag::new(
            PLACEHOLDER_TAG,
            [("name", ph.name.as_str())],
            vec![ex_tag, interpolation_as_text],
        ))]
    }

    fn visit_block_placeholder(
        &mut self,
        ph: &i18n::BlockPlaceholder,
        _context: (),
    ) -> Vec<xml::Node> {
        let start_as_text = xml::Node::Text(xml::Text::new(&format!("@{}", ph.name)));
        let start_ex = xml::Node::Tag(xml::Tag::new(
            EXAMPLE_TAG,
            std::iter::empty::<(&str, &str)>(),
            vec![start_as_text.clone()],
        ));
        let start_tag_ph = xml::Node::Tag(xml::Tag::new(
            PLACEHOLDER_TAG,
            [("name", ph.start_name.as_str())],
            vec![start_ex, start_as_text],
        ));

        let close_as_text = xml::Node::Text(xml::Text::new("}"));
        let close_ex = xml::Node::Tag(xml::Tag::new(
            EXAMPLE_TAG,
            std::iter::empty::<(&str, &str)>(),
            vec![close_as_text.clone()],
        ));
        let close_tag_ph = xml::Node::Tag(xml::Tag::new(
            PLACEHOLDER_TAG,
            [("name", ph.close_name.as_str())],
            vec![close_ex, close_as_text],
        ));

        let mut out = vec![start_tag_ph];
        out.extend(self.serialize(&ph.children));
        out.push(close_tag_ph);
        out
    }

    fn visit_icu_placeholder(&mut self, ph: &i18n::IcuPlaceholder, _context: ()) -> Vec<xml::Node> {
        let icu_cases = ph
            .value
            .cases
            .keys()
            .map(|v| format!("{v} {{...}}"))
            .collect::<Vec<_>>()
            .join(" ");
        let icu_as_text = xml::Node::Text(xml::Text::new(&format!(
            "{{{}, {}, {icu_cases}}}",
            ph.value.expression, ph.value.r#type
        )));
        let ex_tag = xml::Node::Tag(xml::Tag::new(
            EXAMPLE_TAG,
            std::iter::empty::<(&str, &str)>(),
            vec![icu_as_text.clone()],
        ));
        vec![xml::Node::Tag(xml::Tag::new(
            PLACEHOLDER_TAG,
            [("name", ph.name.as_str())],
            vec![ex_tag, icu_as_text],
        ))]
    }
}

/// Computes the XMB/XTB message digest (64-bit decimal fingerprint).
pub fn digest(message: &i18n::Message) -> String {
    decimal_digest(message)
}

/// TC requires at least one non-empty example on placeholders.
fn add_default_examples(node: &mut xml::Node) {
    if let xml::Node::Tag(tag) = node {
        if tag.name == PLACEHOLDER_TAG {
            if tag.children.is_empty() {
                let name = tag
                    .attrs
                    .get("name")
                    .filter(|s| !s.is_empty())
                    .map_or("...", String::as_str);
                let ex_text = xml::Node::Text(xml::Text::new(name));
                tag.children = vec![xml::Node::Tag(xml::Tag::new(
                    EXAMPLE_TAG,
                    std::iter::empty::<(&str, &str)>(),
                    vec![ex_text],
                ))];
            }
        } else {
            for child in &mut tag.children {
                add_default_examples(child);
            }
        }
    }
}

/// XMB/XTB placeholders can only contain `A-Z`, `0-9`, and `_`.
pub fn to_public_name(internal_name: &str) -> String {
    internal_name
        .to_uppercase()
        .chars()
        .map(|c| {
            if c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}
