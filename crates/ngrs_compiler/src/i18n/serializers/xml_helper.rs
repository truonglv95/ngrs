//! Port of `@angular/compiler/src/i18n/serializers/xml_helper.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/i18n/serializers/xml_helper.ts`

use indexmap::IndexMap;

/// Visitor over lightweight XML builder nodes.
pub trait IVisitor {
    type Result;

    fn visit_tag(&mut self, tag: &Tag) -> Self::Result;
    fn visit_text(&mut self, text: &Text) -> Self::Result;
    fn visit_declaration(&mut self, decl: &Declaration) -> Self::Result;
    fn visit_doctype(&mut self, doctype: &Doctype) -> Self::Result;
}

struct XmlSerializeVisitor;

impl XmlSerializeVisitor {
    fn serialize_attributes(attrs: &IndexMap<String, String>) -> String {
        if attrs.is_empty() {
            return String::new();
        }
        let str_attrs: Vec<String> = attrs.iter().map(|(k, v)| format!("{k}=\"{v}\"")).collect();
        format!(" {}", str_attrs.join(" "))
    }
}

impl IVisitor for XmlSerializeVisitor {
    type Result = String;

    fn visit_tag(&mut self, tag: &Tag) -> String {
        let str_attrs = Self::serialize_attributes(&tag.attrs);
        if tag.children.is_empty() {
            return format!("<{}{str_attrs}/>", tag.name);
        }
        let str_children: String = tag.children.iter().map(|node| node.visit(self)).collect();
        format!("<{}{str_attrs}>{str_children}</{}>", tag.name, tag.name)
    }

    fn visit_text(&mut self, text: &Text) -> String {
        text.value.clone()
    }

    fn visit_declaration(&mut self, decl: &Declaration) -> String {
        format!("<?xml{} ?>", Self::serialize_attributes(&decl.attrs))
    }

    fn visit_doctype(&mut self, doctype: &Doctype) -> String {
        format!("<!DOCTYPE {} [\n{}\n]>", doctype.root_tag, doctype.dtd)
    }
}

/// Serializes XML helper nodes into an XML string.
pub fn serialize(nodes: &[Node]) -> String {
    let mut visitor = XmlSerializeVisitor;
    nodes.iter().map(|node| node.visit(&mut visitor)).collect()
}

/// XML builder AST node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    Declaration(Declaration),
    Doctype(Doctype),
    Tag(Tag),
    Text(Text),
}

impl Node {
    pub fn visit<V: IVisitor>(&self, visitor: &mut V) -> V::Result {
        match self {
            Self::Declaration(d) => visitor.visit_declaration(d),
            Self::Doctype(d) => visitor.visit_doctype(d),
            Self::Tag(t) => visitor.visit_tag(t),
            Self::Text(t) => visitor.visit_text(t),
        }
    }
}

/// XML declaration (`<?xml ... ?>`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declaration {
    pub attrs: IndexMap<String, String>,
}

impl Declaration {
    pub fn new<'a>(unescaped_attrs: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        let attrs = unescaped_attrs
            .into_iter()
            .map(|(k, v)| (k.to_string(), escape_xml(v)))
            .collect();
        Self { attrs }
    }
}

/// XML `<!DOCTYPE ...>` declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Doctype {
    pub root_tag: String,
    pub dtd: String,
}

impl Doctype {
    pub fn new(root_tag: impl Into<String>, dtd: impl Into<String>) -> Self {
        Self {
            root_tag: root_tag.into(),
            dtd: dtd.into(),
        }
    }
}

/// XML element tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tag {
    pub name: String,
    pub attrs: IndexMap<String, String>,
    pub children: Vec<Node>,
}

impl Tag {
    pub fn new<K, V>(
        name: impl Into<String>,
        unescaped_attrs: impl IntoIterator<Item = (K, V)>,
        children: Vec<Node>,
    ) -> Self
    where
        K: Into<String>,
        V: AsRef<str>,
    {
        let attrs = unescaped_attrs
            .into_iter()
            .map(|(k, v)| (k.into(), escape_xml(v.as_ref())))
            .collect();
        Self {
            name: name.into(),
            attrs,
            children,
        }
    }
}

/// Escaped XML text node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    pub value: String,
}

impl Text {
    pub fn new(unescaped_value: &str) -> Self {
        Self {
            value: escape_xml(unescaped_value),
        }
    }
}

/// Creates a newline + indentation [`Node::Text`] (port of `xml.CR`).
pub fn cr(ws: usize) -> Node {
    Node::Text(Text::new(&format!("\n{}", " ".repeat(ws))))
}

/// Escapes `&`, `"`, `'`, `<`, `>` in `text` with XML character entities.
pub fn escape_xml(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}
