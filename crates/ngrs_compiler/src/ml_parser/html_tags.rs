//! Port of `@angular/compiler/src/ml_parser/html_tags.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/ml_parser/html_tags.ts`

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use crate::ml_parser::tags::{get_ns_prefix, TagContentType, TagDefinition};

/// Content type specification: either a single type for all namespaces
/// or a default + per-namespace overrides.
#[derive(Debug, Clone)]
enum ContentTypeSpec {
    Simple(TagContentType),
    NamespaceOverrides {
        default: TagContentType,
        overrides: HashMap<String, TagContentType>,
    },
}

/// Definition of an HTML tag's behavior.
#[derive(Debug, Clone)]
pub struct HtmlTagDefinition {
    closed_by_children: HashSet<String>,
    content_type: ContentTypeSpec,
    closed_by_parent: bool,
    implicit_namespace_prefix: Option<String>,
    is_void: bool,
    ignore_first_lf: bool,
    can_self_close: bool,
    prevent_namespace_inheritance: bool,
}

/// Builder options for [`HtmlTagDefinition`].
#[derive(Debug, Clone, Default)]
pub struct HtmlTagDefinitionOptions {
    pub closed_by_children: Vec<&'static str>,
    pub closed_by_parent: bool,
    pub implicit_namespace_prefix: Option<&'static str>,
    pub content_type: Option<ContentTypeOption>,
    pub is_void: bool,
    pub ignore_first_lf: bool,
    pub prevent_namespace_inheritance: bool,
    pub can_self_close: Option<bool>,
}

/// Content type specification for the builder.
#[derive(Debug, Clone)]
pub enum ContentTypeOption {
    Simple(TagContentType),
    NamespaceOverrides {
        default: TagContentType,
        overrides: Vec<(&'static str, TagContentType)>,
    },
}

impl HtmlTagDefinition {
    fn new(opts: HtmlTagDefinitionOptions) -> Self {
        let closed_by_children: HashSet<String> = opts
            .closed_by_children
            .iter()
            .map(|s| (*s).to_string())
            .collect();

        let is_void = opts.is_void;
        let closed_by_parent = opts.closed_by_parent || is_void;
        let can_self_close = opts.can_self_close.unwrap_or(is_void);

        let content_type = match opts.content_type {
            Some(ContentTypeOption::Simple(ct)) => ContentTypeSpec::Simple(ct),
            Some(ContentTypeOption::NamespaceOverrides { default, overrides }) => {
                let map = overrides
                    .into_iter()
                    .map(|(k, v)| (k.to_string(), v))
                    .collect();
                ContentTypeSpec::NamespaceOverrides {
                    default,
                    overrides: map,
                }
            }
            None => ContentTypeSpec::Simple(TagContentType::ParsableData),
        };

        Self {
            closed_by_children,
            content_type,
            closed_by_parent,
            implicit_namespace_prefix: opts.implicit_namespace_prefix.map(String::from),
            is_void,
            ignore_first_lf: opts.ignore_first_lf,
            can_self_close,
            prevent_namespace_inheritance: opts.prevent_namespace_inheritance,
        }
    }

    /// Creates a default tag definition (not void, can self-close).
    fn default_definition() -> Self {
        Self::new(HtmlTagDefinitionOptions {
            can_self_close: Some(true),
            ..Default::default()
        })
    }

    /// Creates a known-element definition that cannot self-close.
    fn known_element() -> Self {
        Self::new(HtmlTagDefinitionOptions {
            can_self_close: Some(false),
            ..Default::default()
        })
    }
}

impl TagDefinition for HtmlTagDefinition {
    fn closed_by_parent(&self) -> bool {
        self.closed_by_parent
    }

    fn implicit_namespace_prefix(&self) -> Option<&str> {
        self.implicit_namespace_prefix.as_deref()
    }

    fn is_void(&self) -> bool {
        self.is_void
    }

    fn ignore_first_lf(&self) -> bool {
        self.ignore_first_lf
    }

    fn can_self_close(&self) -> bool {
        self.can_self_close
    }

    fn prevent_namespace_inheritance(&self) -> bool {
        self.prevent_namespace_inheritance
    }

    fn is_closed_by_child(&self, name: &str) -> bool {
        self.is_void || self.closed_by_children.contains(&name.to_ascii_lowercase())
    }

    fn get_content_type(&self, prefix: Option<&str>) -> TagContentType {
        match &self.content_type {
            ContentTypeSpec::Simple(ct) => *ct,
            ContentTypeSpec::NamespaceOverrides { default, overrides } => {
                prefix
                    .and_then(|p| overrides.get(p))
                    .copied()
                    .unwrap_or(*default)
            }
        }
    }
}

/// Tag table containing all known HTML tag definitions.
struct TagTable {
    definitions: HashMap<String, HtmlTagDefinition>,
    default: HtmlTagDefinition,
}

static TAG_TABLE: OnceLock<TagTable> = OnceLock::new();

fn build_tag_table() -> TagTable {
    let mut defs = HashMap::new();

    // Void elements
    for tag in &[
        "base", "meta", "area", "embed", "link", "img", "input", "param", "hr", "br", "source",
        "track", "wbr", "col",
    ] {
        defs.insert(
            (*tag).to_string(),
            HtmlTagDefinition::new(HtmlTagDefinitionOptions {
                is_void: true,
                ..Default::default()
            }),
        );
    }

    // <p> tag: closed by many block-level elements
    defs.insert(
        "p".to_string(),
        HtmlTagDefinition::new(HtmlTagDefinitionOptions {
            closed_by_children: vec![
                "address", "article", "aside", "blockquote", "div", "dl", "fieldset", "footer",
                "form", "h1", "h2", "h3", "h4", "h5", "h6", "header", "hgroup", "hr", "main",
                "nav", "ol", "p", "pre", "section", "table", "ul",
            ],
            closed_by_parent: true,
            ..Default::default()
        }),
    );

    // Table sections
    defs.insert(
        "thead".to_string(),
        HtmlTagDefinition::new(HtmlTagDefinitionOptions {
            closed_by_children: vec!["tbody", "tfoot"],
            ..Default::default()
        }),
    );
    defs.insert(
        "tbody".to_string(),
        HtmlTagDefinition::new(HtmlTagDefinitionOptions {
            closed_by_children: vec!["tbody", "tfoot"],
            closed_by_parent: true,
            ..Default::default()
        }),
    );
    defs.insert(
        "tfoot".to_string(),
        HtmlTagDefinition::new(HtmlTagDefinitionOptions {
            closed_by_children: vec!["tbody"],
            closed_by_parent: true,
            ..Default::default()
        }),
    );
    defs.insert(
        "tr".to_string(),
        HtmlTagDefinition::new(HtmlTagDefinitionOptions {
            closed_by_children: vec!["tr"],
            closed_by_parent: true,
            ..Default::default()
        }),
    );
    defs.insert(
        "td".to_string(),
        HtmlTagDefinition::new(HtmlTagDefinitionOptions {
            closed_by_children: vec!["td", "th"],
            closed_by_parent: true,
            ..Default::default()
        }),
    );
    defs.insert(
        "th".to_string(),
        HtmlTagDefinition::new(HtmlTagDefinitionOptions {
            closed_by_children: vec!["td", "th"],
            closed_by_parent: true,
            ..Default::default()
        }),
    );

    // SVG and MathML
    defs.insert(
        "svg".to_string(),
        HtmlTagDefinition::new(HtmlTagDefinitionOptions {
            implicit_namespace_prefix: Some("svg"),
            ..Default::default()
        }),
    );
    defs.insert(
        "foreignObject".to_string(),
        HtmlTagDefinition::new(HtmlTagDefinitionOptions {
            implicit_namespace_prefix: Some("svg"),
            prevent_namespace_inheritance: true,
            ..Default::default()
        }),
    );
    defs.insert(
        "math".to_string(),
        HtmlTagDefinition::new(HtmlTagDefinitionOptions {
            implicit_namespace_prefix: Some("math"),
            ..Default::default()
        }),
    );

    // List items and definition list items
    defs.insert(
        "li".to_string(),
        HtmlTagDefinition::new(HtmlTagDefinitionOptions {
            closed_by_children: vec!["li"],
            closed_by_parent: true,
            ..Default::default()
        }),
    );
    defs.insert(
        "dt".to_string(),
        HtmlTagDefinition::new(HtmlTagDefinitionOptions {
            closed_by_children: vec!["dt", "dd"],
            ..Default::default()
        }),
    );
    defs.insert(
        "dd".to_string(),
        HtmlTagDefinition::new(HtmlTagDefinitionOptions {
            closed_by_children: vec!["dt", "dd"],
            closed_by_parent: true,
            ..Default::default()
        }),
    );

    // Ruby elements
    defs.insert(
        "rb".to_string(),
        HtmlTagDefinition::new(HtmlTagDefinitionOptions {
            closed_by_children: vec!["rb", "rt", "rtc", "rp"],
            closed_by_parent: true,
            ..Default::default()
        }),
    );
    defs.insert(
        "rt".to_string(),
        HtmlTagDefinition::new(HtmlTagDefinitionOptions {
            closed_by_children: vec!["rb", "rt", "rtc", "rp"],
            closed_by_parent: true,
            ..Default::default()
        }),
    );
    defs.insert(
        "rtc".to_string(),
        HtmlTagDefinition::new(HtmlTagDefinitionOptions {
            closed_by_children: vec!["rb", "rtc", "rp"],
            closed_by_parent: true,
            ..Default::default()
        }),
    );
    defs.insert(
        "rp".to_string(),
        HtmlTagDefinition::new(HtmlTagDefinitionOptions {
            closed_by_children: vec!["rb", "rt", "rtc", "rp"],
            closed_by_parent: true,
            ..Default::default()
        }),
    );

    // Select elements
    defs.insert(
        "optgroup".to_string(),
        HtmlTagDefinition::new(HtmlTagDefinitionOptions {
            closed_by_children: vec!["optgroup"],
            closed_by_parent: true,
            ..Default::default()
        }),
    );
    defs.insert(
        "option".to_string(),
        HtmlTagDefinition::new(HtmlTagDefinitionOptions {
            closed_by_children: vec!["option", "optgroup"],
            closed_by_parent: true,
            ..Default::default()
        }),
    );

    // Elements with special content handling
    defs.insert(
        "pre".to_string(),
        HtmlTagDefinition::new(HtmlTagDefinitionOptions {
            ignore_first_lf: true,
            ..Default::default()
        }),
    );
    defs.insert(
        "listing".to_string(),
        HtmlTagDefinition::new(HtmlTagDefinitionOptions {
            ignore_first_lf: true,
            ..Default::default()
        }),
    );
    defs.insert(
        "style".to_string(),
        HtmlTagDefinition::new(HtmlTagDefinitionOptions {
            content_type: Some(ContentTypeOption::Simple(TagContentType::RawText)),
            ..Default::default()
        }),
    );
    defs.insert(
        "script".to_string(),
        HtmlTagDefinition::new(HtmlTagDefinitionOptions {
            content_type: Some(ContentTypeOption::Simple(TagContentType::RawText)),
            ..Default::default()
        }),
    );
    defs.insert(
        "title".to_string(),
        HtmlTagDefinition::new(HtmlTagDefinitionOptions {
            content_type: Some(ContentTypeOption::NamespaceOverrides {
                default: TagContentType::EscapableRawText,
                overrides: vec![("svg", TagContentType::ParsableData)],
            }),
            ..Default::default()
        }),
    );
    defs.insert(
        "textarea".to_string(),
        HtmlTagDefinition::new(HtmlTagDefinitionOptions {
            content_type: Some(ContentTypeOption::Simple(TagContentType::EscapableRawText)),
            ignore_first_lf: true,
            ..Default::default()
        }),
    );

    // Add known HTML elements that can't self-close.
    // This is a simplified version — in Angular TS, the DomElementSchemaRegistry
    // provides a full list. We include the most common ones here.
    let known_html_elements = [
        "a", "abbr", "acronym", "address", "applet", "article", "aside", "audio", "b", "bdi",
        "bdo", "big", "blockquote", "body", "button", "canvas", "caption", "center", "cite",
        "code", "colgroup", "content", "data", "datalist", "del", "details", "dfn", "dialog",
        "dir", "div", "dl", "em", "fieldset", "figcaption", "figure", "font", "footer", "form",
        "frame", "frameset", "h1", "h2", "h3", "h4", "h5", "h6", "head", "header", "hgroup",
        "html", "i", "iframe", "ins", "kbd", "label", "legend", "main", "map", "mark", "marquee",
        "menu", "menuitem", "meter", "nav", "nobr", "noframes", "noscript", "object", "ol",
        "output", "picture", "portal", "progress", "q", "ruby", "s", "samp", "search", "section",
        "select", "slot", "small", "span", "strike", "strong", "sub", "summary", "sup", "table",
        "tbody", "template", "tfoot", "thead", "time", "tr", "tt", "u", "ul", "var", "video",
    ];

    for tag in &known_html_elements {
        if !defs.contains_key(*tag) && get_ns_prefix(tag).is_none() {
            defs.insert((*tag).to_string(), HtmlTagDefinition::known_element());
        }
    }

    TagTable {
        definitions: defs,
        default: HtmlTagDefinition::default_definition(),
    }
}

/// Returns the [`HtmlTagDefinition`] for the given tag name.
///
/// Falls back to a default definition (can self-close, not void) for unknown tags.
pub fn get_html_tag_definition(tag_name: &str) -> &'static HtmlTagDefinition {
    let table = TAG_TABLE.get_or_init(build_tag_table);

    // Try exact match first (for case-sensitive SVG tags like foreignObject)
    if let Some(def) = table.definitions.get(tag_name) {
        return def;
    }
    // Then try case-insensitive
    let lower = tag_name.to_ascii_lowercase();
    if let Some(def) = table.definitions.get(&lower) {
        return def;
    }
    &table.default
}
