//! Port of `_submodules/angular/packages/compiler/test/i18n/serializers/xml_helper_spec.ts`.

use ngrs_compiler::i18n::serializers::xml_helper as xml;
use pretty_assertions::assert_eq;

#[test]
fn should_serialize_xml_declaration() {
    assert_eq!(
        xml::serialize(&[xml::Node::Declaration(xml::Declaration::new([(
            "version", "1.0"
        )]))]),
        r#"<?xml version="1.0" ?>"#
    );
}

#[test]
fn should_serialize_text_node() {
    assert_eq!(
        xml::serialize(&[xml::Node::Text(xml::Text::new("foo bar"))]),
        "foo bar"
    );
}

#[test]
fn should_escape_text_nodes() {
    assert_eq!(
        xml::serialize(&[xml::Node::Text(xml::Text::new("<>"))]),
        "&lt;&gt;"
    );
}

#[test]
fn should_serialize_xml_nodes_without_children() {
    assert_eq!(
        xml::serialize(&[xml::Node::Tag(xml::Tag::new(
            "el",
            [("foo", "bar")],
            Vec::new()
        ))]),
        r#"<el foo="bar"/>"#
    );
}

#[test]
fn should_serialize_xml_nodes_with_children() {
    let empty_attrs: [(&str, &str); 0] = [];
    assert_eq!(
        xml::serialize(&[xml::Node::Tag(xml::Tag::new(
            "parent",
            empty_attrs,
            vec![xml::Node::Tag(xml::Tag::new(
                "child",
                empty_attrs,
                vec![xml::Node::Text(xml::Text::new("content"))],
            ))],
        ))]),
        "<parent><child>content</child></parent>"
    );
}

#[test]
fn should_serialize_node_lists() {
    assert_eq!(
        xml::serialize(&[
            xml::Node::Tag(xml::Tag::new("el", [("order", "0")], Vec::new())),
            xml::Node::Tag(xml::Tag::new("el", [("order", "1")], Vec::new())),
        ]),
        r#"<el order="0"/><el order="1"/>"#
    );
}

#[test]
fn should_escape_attribute_values() {
    assert_eq!(
        xml::serialize(&[xml::Node::Tag(xml::Tag::new(
            "el",
            [("foo", "<\">")],
            Vec::new()
        ))]),
        r#"<el foo="&lt;&quot;&gt;"/>"#
    );
}
