//! Angular HTML element preparser.
//!
//! Reference: `_submodules/angular/packages/compiler/src/template_parser/template_preparser.ts`

use crate::ml_parser::ast::Element;
use crate::ml_parser::tags::{is_ng_content, split_ns_name};

const NG_CONTENT_SELECT_ATTR: &str = "select";
const LINK_ELEMENT: &str = "link";
const LINK_STYLE_REL_ATTR: &str = "rel";
const LINK_STYLE_HREF_ATTR: &str = "href";
const LINK_STYLE_REL_VALUE: &str = "stylesheet";
const STYLE_ELEMENT: &str = "style";
const SCRIPT_ELEMENT: &str = "script";
const NG_NON_BINDABLE_ATTR: &str = "ngNonBindable";
const NG_PROJECT_AS: &str = "ngProjectAs";

/// Classification of an HTML element inspected before full template transformation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum PreparsedElementType {
    NgContent = 0,
    Style = 1,
    Stylesheet = 2,
    Script = 3,
    #[default]
    Other = 4,
}

/// Extracted metadata from preparsing an HTML [`Element`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparsedElement {
    pub element_type: PreparsedElementType,
    pub select_attr: String,
    pub href_attr: Option<String>,
    pub non_bindable: bool,
    pub project_as: String,
}

impl PreparsedElement {
    pub fn new(
        element_type: PreparsedElementType,
        select_attr: impl Into<String>,
        href_attr: Option<String>,
        non_bindable: bool,
        project_as: impl Into<String>,
    ) -> Self {
        Self {
            element_type,
            select_attr: select_attr.into(),
            href_attr,
            non_bindable,
            project_as: project_as.into(),
        }
    }
}

/// Inspects an HTML [`Element`] AST node to classify special elements (`<ng-content>`, `<style>`,
/// `<link rel="stylesheet">`, `<script>`) and extract `select`, `href`, `ngNonBindable`, and
/// `ngProjectAs` attributes.
pub fn preparse_element(ast: &Element) -> PreparsedElement {
    let mut select_attr: Option<String> = None;
    let mut href_attr: Option<String> = None;
    let mut rel_attr: Option<String> = None;
    let mut non_bindable = false;
    let mut project_as = String::new();

    for attr in &ast.attrs {
        let lc_attr_name = attr.name.to_lowercase();
        if lc_attr_name == NG_CONTENT_SELECT_ATTR {
            select_attr = Some(attr.value.clone());
        } else if lc_attr_name == LINK_STYLE_HREF_ATTR {
            href_attr = Some(attr.value.clone());
        } else if lc_attr_name == LINK_STYLE_REL_ATTR {
            rel_attr = Some(attr.value.clone());
        } else if attr.name == NG_NON_BINDABLE_ATTR {
            non_bindable = true;
        } else if attr.name == NG_PROJECT_AS && !attr.value.is_empty() {
            project_as.clone_from(&attr.value);
        }
    }

    // Normalize selector to '*' if missing or empty (`selectAttr ||= '*'` in Angular).
    let select_attr = match select_attr {
        Some(s) if !s.is_empty() => s,
        _ => "*".to_string(),
    };

    let node_name = ast.name.to_lowercase();
    // Custom namespaces fall back to HTML, where script elements are executable.
    let node_name_without_namespace = split_ns_name(&node_name, false).1;
    let element_type = if is_ng_content(&node_name) {
        PreparsedElementType::NgContent
    } else if node_name == STYLE_ELEMENT {
        PreparsedElementType::Style
    } else if node_name_without_namespace == SCRIPT_ELEMENT {
        PreparsedElementType::Script
    } else if node_name == LINK_ELEMENT && rel_attr.as_deref() == Some(LINK_STYLE_REL_VALUE) {
        PreparsedElementType::Stylesheet
    } else {
        PreparsedElementType::Other
    };

    PreparsedElement::new(
        element_type,
        select_attr,
        href_attr,
        non_bindable,
        project_as,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ml_parser::ast::Node;
    use crate::ml_parser::html_parser::HtmlParser;
    use crate::ml_parser::lexer::TokenizeOptions;
    use crate::ml_parser::parser::ParseTreeResult;

    fn parse_first_element(html: &str) -> Element {
        let parser = HtmlParser::new();
        let ParseTreeResult { root_nodes, errors } =
            parser.parse(html, "test.html", &TokenizeOptions::default());
        assert!(errors.is_empty(), "unexpected parse errors: {errors:?}");
        for node in root_nodes {
            if let Node::Element(el) = node {
                return el;
            }
        }
        panic!("expected at least one Element in {html:?}");
    }

    #[test]
    fn preparses_ng_content_elements() {
        let default_ng_content = preparse_element(&parse_first_element("<ng-content></ng-content>"));
        assert_eq!(default_ng_content.element_type, PreparsedElementType::NgContent);
        assert_eq!(default_ng_content.select_attr, "*");
        assert!(!default_ng_content.non_bindable);
        assert_eq!(default_ng_content.project_as, "");

        let empty_select =
            preparse_element(&parse_first_element(r#"<ng-content select=""></ng-content>"#));
        assert_eq!(empty_select.element_type, PreparsedElementType::NgContent);
        assert_eq!(empty_select.select_attr, "*");

        let custom_select = preparse_element(&parse_first_element(
            r#"<ng-content SELECT=".header, [card-title]"></ng-content>"#,
        ));
        assert_eq!(custom_select.element_type, PreparsedElementType::NgContent);
        assert_eq!(custom_select.select_attr, ".header, [card-title]");
    }

    #[test]
    fn preparses_style_stylesheet_and_script_elements() {
        let style = preparse_element(&parse_first_element("<style>.a { color: red; }</style>"));
        assert_eq!(style.element_type, PreparsedElementType::Style);

        let stylesheet = preparse_element(&parse_first_element(
            r#"<link rel="stylesheet" HREF="theme.css">"#,
        ));
        assert_eq!(stylesheet.element_type, PreparsedElementType::Stylesheet);
        assert_eq!(stylesheet.href_attr.as_deref(), Some("theme.css"));

        let preload_link = preparse_element(&parse_first_element(
            r#"<link rel="preload" href="font.woff2">"#,
        ));
        assert_eq!(preload_link.element_type, PreparsedElementType::Other);
        assert_eq!(preload_link.href_attr.as_deref(), Some("font.woff2"));

        let script = preparse_element(&parse_first_element("<script>alert(1)</script>"));
        assert_eq!(script.element_type, PreparsedElementType::Script);

        let svg_el = parse_first_element("<svg><script></script></svg>");
        let Node::Element(svg_script) = &svg_el.children[0] else {
            panic!("expected nested svg:script element");
        };
        assert_eq!(svg_script.name, ":svg:script");
        let preparsed_svg_script = preparse_element(svg_script);
        assert_eq!(preparsed_svg_script.element_type, PreparsedElementType::Script);
    }

    #[test]
    fn preparses_ng_non_bindable_and_ng_project_as() {
        let non_bindable =
            preparse_element(&parse_first_element("<div ngNonBindable>{{raw}}</div>"));
        assert_eq!(non_bindable.element_type, PreparsedElementType::Other);
        assert!(non_bindable.non_bindable);

        // Case-sensitive check for ngNonBindable and ngProjectAs
        let lowercase = preparse_element(&parse_first_element(
            r#"<div ngnonbindable ngprojectas="[header]"></div>"#,
        ));
        assert!(!lowercase.non_bindable);
        assert_eq!(lowercase.project_as, "");

        let projected = preparse_element(&parse_first_element(
            r#"<div ngProjectAs="[card-body]">content</div>"#,
        ));
        assert_eq!(projected.project_as, "[card-body]");

        let empty_projected =
            preparse_element(&parse_first_element(r#"<div ngProjectAs="">content</div>"#));
        assert_eq!(empty_projected.project_as, "");
    }
}
