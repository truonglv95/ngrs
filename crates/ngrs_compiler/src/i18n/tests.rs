//! Comprehensive unit tests for `crates/ngrs_compiler/src/i18n/`.
//!
//! Ported from `_submodules/angular/packages/compiler/test/i18n/`.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::{Arc, Mutex};

use indexmap::IndexMap;
use pretty_assertions::assert_eq;

use crate::core::MissingTranslationStrategy;
use crate::i18n::digest::{
    compute_decimal_digest, compute_digest, compute_msg_id, decimal_digest, digest, fingerprint,
    serialize_nodes, sha1,
};
use crate::i18n::extractor_merger::{extract_messages, merge_translations};
use crate::i18n::i18n_ast::{self as i18n, CloneVisitor, Message, Visitor};
use crate::i18n::i18n_html_parser::I18NHtmlParser;
use crate::i18n::i18n_parser::create_i18n_message_factory;
use crate::i18n::message_bundle::MessageBundle;
use crate::i18n::serializers::placeholder::PlaceholderRegistry;
use crate::i18n::serializers::serializer::Serializer;
use crate::i18n::serializers::xliff::Xliff;
use crate::i18n::serializers::xliff2::Xliff2;
use crate::i18n::serializers::xmb::Xmb;
use crate::i18n::serializers::xml_helper as xml;
use crate::i18n::serializers::xtb::Xtb;
use crate::i18n::translation_bundle::{Console, TranslationBundle};
use crate::ml_parser::ast as html;
use crate::ml_parser::html_parser::HtmlParser;
use crate::ml_parser::lexer::TokenizeOptions;
use crate::util::{ParseLocation, ParseSourceFile, ParseSourceSpan};

// ============================================================================
// Test helpers
// ============================================================================

fn parse_html(source: &str) -> Vec<html::Node> {
    let options = TokenizeOptions {
        tokenize_expansion_forms: Some(true),
        ..Default::default()
    };
    let res = HtmlParser::new().parse(source, "extractor spec", &options);
    assert!(
        res.errors.len() <= 1,
        "unexpected parse errors: {:?}",
        res.errors
    );
    res.root_nodes
}

fn serialize_html_nodes(nodes: &[html::Node]) -> String {
    let mut out = String::new();
    for node in nodes {
        match node {
            html::Node::Text(t) => out.push_str(&t.value),
            html::Node::Element(el) => {
                out.push('<');
                out.push_str(&el.name);
                let mut attrs: Vec<&html::Attribute> = el.attrs.iter().collect();
                attrs.sort_by(|a, b| a.name.cmp(&b.name));
                for attr in attrs {
                    out.push(' ');
                    out.push_str(&attr.name);
                    out.push_str("=\"");
                    out.push_str(&attr.value);
                    out.push('"');
                }
                if el.is_void {
                    out.push_str("/>");
                } else {
                    out.push('>');
                    out.push_str(&serialize_html_nodes(&el.children));
                    out.push_str("</");
                    out.push_str(&el.name);
                    out.push('>');
                }
            }
            html::Node::Comment(c) => {
                out.push_str("<!--");
                if let Some(v) = &c.value {
                    out.push_str(v);
                }
                out.push_str("-->");
            }
            html::Node::Expansion(icu) => {
                let cases = icu
                    .cases
                    .iter()
                    .map(|c| format!("{} {{{}}}", c.value, serialize_html_nodes(&c.expression)))
                    .collect::<Vec<_>>()
                    .join(" ");
                let _ = write!(out, "{{{}, {}, {cases}}}", icu.switch_value, icu.r#type);
            }
            html::Node::Block(b) => {
                let params = if b.parameters.is_empty() {
                    String::new()
                } else {
                    let joined = b
                        .parameters
                        .iter()
                        .map(|p| p.expression.as_str())
                        .collect::<Vec<_>>()
                        .join("; ");
                    format!(" ({joined})")
                };
                let _ = write!(
                    out,
                    "@{}{params} {{{}}}",
                    b.name,
                    serialize_html_nodes(&b.children)
                );
            }
            _ => {}
        }
    }
    out
}

fn dummy_span(text: &str) -> ParseSourceSpan {
    let file = Arc::new(ParseSourceFile::new(text.to_string(), "url".to_string()));
    let start = ParseLocation::new(Arc::clone(&file), 0, 0, 0);
    let end = ParseLocation::new(file, text.len(), 0, text.len());
    ParseSourceSpan::new(start, end)
}

fn extract_humanized(
    source: &str,
    implicit_tags: &[&str],
    implicit_attrs: &[(&str, &[&str])],
    preserve_ws: bool,
) -> Vec<(Vec<String>, String, String, String)> {
    let tags: Vec<String> = implicit_tags.iter().map(|s| (*s).to_string()).collect();
    let attrs: HashMap<String, Vec<String>> = implicit_attrs
        .iter()
        .map(|(k, vals)| {
            (
                (*k).to_string(),
                vals.iter().map(|v| (*v).to_string()).collect(),
            )
        })
        .collect();
    let res = extract_messages(&parse_html(source), &tags, &attrs, preserve_ws);
    assert!(res.errors.is_empty(), "unexpected errors: {:?}", res.errors);
    res.messages
        .into_iter()
        .map(|m| (serialize_nodes(&m.nodes), m.meaning, m.description, m.id))
        .collect()
}

fn extract_errors(source: &str, implicit_tags: &[&str]) -> Vec<(String, String)> {
    let tags: Vec<String> = implicit_tags.iter().map(|s| (*s).to_string()).collect();
    let res = extract_messages(&parse_html(source), &tags, &HashMap::new(), true);
    res.errors
        .into_iter()
        .map(|e| (e.msg, e.span.to_string()))
        .collect()
}

fn fake_translate(content: &str) -> String {
    let html_nodes = parse_html(content);
    let messages = extract_messages(&html_nodes, &[], &HashMap::new(), true).messages;
    let mut msg_map: IndexMap<String, Vec<i18n::Node>> = IndexMap::new();
    let span = dummy_span("translated");
    for msg in &messages {
        let id = digest(msg);
        let text = serialize_nodes(&msg.nodes).join("").replace('<', "[");
        msg_map.insert(
            id,
            vec![i18n::Node::Text(i18n::Text::new(
                format!("**{text}**"),
                span.clone(),
            ))],
        );
    }
    let tb = TranslationBundle::new(
        msg_map,
        None,
        digest,
        None,
        MissingTranslationStrategy::Warning,
        None,
    );
    let out = merge_translations(&html_nodes, &tb, &[], &HashMap::new());
    assert!(out.errors.is_empty(), "merge errors: {:?}", out.errors);
    serialize_html_nodes(&out.root_nodes)
}

fn fake_no_translate(content: &str) -> String {
    let html_nodes = parse_html(content);
    let tb = TranslationBundle::new(
        IndexMap::new(),
        None,
        digest,
        None,
        MissingTranslationStrategy::Ignore,
        None,
    );
    let out = merge_translations(&html_nodes, &tb, &[], &HashMap::new());
    assert!(out.errors.is_empty(), "merge errors: {:?}", out.errors);
    serialize_html_nodes(&out.root_nodes)
}

// ============================================================================
// 1. Digest, SHA-1, Fingerprint, and Message ID tests (`digest_spec.ts`)
// ============================================================================

#[test]
fn test_digest_explicit_id() {
    let msg = Message::new(
        Vec::new(),
        IndexMap::new(),
        IndexMap::new(),
        "",
        "",
        "explicit_id",
    );
    assert_eq!(digest(&msg), "explicit_id");
    assert_eq!(decimal_digest(&msg), "explicit_id");
}

#[test]
fn test_sha1_vectors() {
    assert_eq!(sha1(""), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
    assert_eq!(sha1("abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
    assert_eq!(sha1("你好，世界"), "3becb03b015ed48050611c8d7afe4b88f70d5a20");

    let prefix = "你好，世界";
    let prefix_char_len = prefix.chars().count();
    let mut result = sha1(prefix);
    let mut size = prefix_char_len;
    while size < 5000 {
        result = format!("{prefix}{}", sha1(&result));
        while result.chars().count() < size {
            let copy = result.clone();
            result.push_str(&copy);
        }
        let total_chars = result.chars().count();
        let skip = total_chars - size;
        result = result.chars().skip(skip).collect();
        size += 101;
    }
    assert_eq!(sha1(&result), "24c2dae5c1ac6f604dbe670a60290d7ce6320b45");
}

#[test]
fn test_compute_msg_id_known_fixtures() {
    let without_meaning = [
        ("  Spaced  Out  ", "3976450302996657536"),
        ("Last Name", "4407559560004943843"),
        ("First Name", "6028371114637047813"),
        ("View", "2509141182388535183"),
        (
            "START_BOLDNUMEND_BOLD of START_BOLDmillionsEND_BOLD",
            "29997634073898638",
        ),
        (
            "The customer's credit card was authorized for AMOUNT and passed all risk checks.",
            "6836487644149622036",
        ),
        ("Hello world!", "3022994926184248873"),
        ("Jalape\u{00f1}o", "8054366208386598941"),
        ("The set of SET_NAME is {XXX, ...}.", "135956960462609535"),
        ("NAME took a trip to DESTINATION.", "768490705511913603"),
        ("by AUTHOR (YEAR)", "7036633296476174078"),
        ("", "4416290763660062288"),
    ];
    for (msg, expected_id) in without_meaning {
        assert_eq!(compute_msg_id(msg, ""), expected_id, "failed for {msg:?}");
    }

    let with_meaning = [
        ("Last Name", "Gmail UI", "7790835225175622807"),
        ("First Name", "Gmail UI", "1809086297585054940"),
        ("View", "Gmail UI", "3993998469942805487"),
    ];
    for (msg, meaning, expected_id) in with_meaning {
        assert_eq!(compute_msg_id(msg, meaning), expected_id);
    }
}

#[test]
fn test_fingerprint_and_arbitrary_size_msg_id() {
    // Empty string fingerprint should match 4416290763660062288 in lowest 63 bits
    assert_eq!(fingerprint("") & 0x7fff_ffff_ffff_ffff, 4_416_290_763_660_062_288);

    let prefix = "你好，世界";
    let prefix_char_len = prefix.chars().count();
    let mut result = compute_msg_id(prefix, "");
    let mut size = prefix_char_len;
    while size < 5000 {
        result = format!("{prefix}{}", compute_msg_id(&result, ""));
        while result.chars().count() < size {
            let copy = result.clone();
            result.push_str(&copy);
        }
        let total_chars = result.chars().count();
        result = result.chars().skip(total_chars - size).collect();
        size += 101;
    }
    assert_eq!(compute_msg_id(&result, ""), "2122606631351252558");
}

#[test]
fn test_compute_digest_and_decimal_digest_ignore_icu_exp() {
    let msgs1 = extract_messages(
        &parse_html("<div i18n=\"m|d\">{count, plural, =0 {zero}}</div>"),
        &[],
        &HashMap::new(),
        true,
    )
    .messages;
    let msgs2 = extract_messages(
        &parse_html("<div i18n=\"m|d\">{otherCount, plural, =0 {zero}}</div>"),
        &[],
        &HashMap::new(),
        true,
    )
    .messages;
    // SHA-1 legacy digest includes ICU expression; decimal digest ignores ICU expression!
    assert_ne!(compute_digest(&msgs1[0]), compute_digest(&msgs2[0]));
    assert_eq!(
        compute_decimal_digest(&msgs1[0]),
        compute_decimal_digest(&msgs2[0])
    );
}

// ============================================================================
// 2. i18n AST & Message String tests (`i18n_ast_spec.ts`)
// ============================================================================

#[test]
fn test_message_string_serialization() {
    let factory = create_i18n_message_factory(false, true);

    let msg = factory.create_message(&parse_html("abc\ndef"), None, None, None, None);
    assert_eq!(msg.message_string, "abc\ndef");

    let msg = factory.create_message(
        &parse_html("abc {{ 123 }}{{ 456 }} def"),
        None,
        None,
        None,
        None,
    );
    assert_eq!(
        msg.message_string,
        "abc {$INTERPOLATION}{$INTERPOLATION_1} def"
    );

    let msg = factory.create_message(
        &parse_html("abc <span>foo</span><span>bar</span> def"),
        None,
        None,
        None,
        None,
    );
    assert_eq!(
        msg.message_string,
        "abc {$START_TAG_SPAN}foo{$CLOSE_TAG_SPAN}{$START_TAG_SPAN}bar{$CLOSE_TAG_SPAN} def"
    );

    let msg = factory.create_message(
        &parse_html("abc {value, select, case1 {value1} case2 {value2} case3 {value3}} def"),
        None,
        None,
        None,
        None,
    );
    assert_eq!(msg.message_string, "abc {$ICU} def");

    let msg = factory.create_message(
        &parse_html("{value, select, case1 {value1} case2 {value2} case3 {value3}}"),
        None,
        None,
        None,
        None,
    );
    assert_eq!(
        msg.message_string,
        "{VAR_SELECT, select, case1 {value1} case2 {value2} case3 {value3}}"
    );

    let msg = factory.create_message(
        &parse_html(
            "{gender, select, \
             male {male of age: {age, select, 10 {ten} 20 {twenty} 30 {thirty} other {other}}} \
             female {female} \
             other {other}}",
        ),
        None,
        None,
        None,
        None,
    );
    assert_eq!(
        msg.message_string,
        "{VAR_SELECT_1, select, male {male of age: {VAR_SELECT, select, 10 {ten} 20 {twenty} 30 {thirty} other {other}}} female {female} other {other}}"
    );

    let msg = factory.create_message(
        &parse_html("abc @if (foo) {foo} @else if (bar) {bar} @else {baz} def"),
        None,
        None,
        None,
        None,
    );
    assert_eq!(
        msg.message_string,
        "abc {$START_BLOCK_IF}foo{$CLOSE_BLOCK_IF} {$START_BLOCK_ELSE_IF}bar{$CLOSE_BLOCK_ELSE_IF} {$START_BLOCK_ELSE}baz{$CLOSE_BLOCK_ELSE} def"
    );
}

#[test]
fn test_clone_and_recurse_visitors() {
    struct CountingVisitor {
        texts: usize,
        icu_phs: usize,
    }
    impl Visitor<()> for CountingVisitor {
        type Result = ();
        fn visit_text(&mut self, _: &i18n::Text, (): ()) {
            self.texts += 1;
        }
        fn visit_container(&mut self, c: &i18n::Container, (): ()) {
            for ch in &c.children {
                ch.visit(self, ());
            }
        }
        fn visit_icu(&mut self, icu: &i18n::Icu, (): ()) {
            for v in icu.cases.values() {
                v.visit(self, ());
            }
        }
        fn visit_tag_placeholder(&mut self, ph: &i18n::TagPlaceholder, (): ()) {
            for ch in &ph.children {
                ch.visit(self, ());
            }
        }
        fn visit_placeholder(&mut self, _: &i18n::Placeholder, (): ()) {}
        fn visit_icu_placeholder(&mut self, _: &i18n::IcuPlaceholder, (): ()) {
            self.icu_phs += 1;
        }
        fn visit_block_placeholder(&mut self, ph: &i18n::BlockPlaceholder, (): ()) {
            for ch in &ph.children {
                ch.visit(self, ());
            }
        }
    }

    let msgs = extract_messages(
        &parse_html("<div i18n=\"m|d\">b{count, plural, =0 {{sex, select, male {m}}}}a</div>"),
        &[],
        &HashMap::new(),
        true,
    )
    .messages;
    let nodes = &msgs[0].nodes;
    assert_eq!(
        serialize_nodes(nodes).join(""),
        "b<ph icu name=\"ICU\">{count, plural, =0 {[{sex, select, male {[m]}}]}}</ph>a"
    );

    let mut cloner = CloneVisitor::new();
    let cloned: Vec<i18n::Node> = nodes.iter().map(|n| n.visit(&mut cloner, ())).collect();
    assert_eq!(nodes, &cloned);

    let mut counter = CountingVisitor {
        texts: 0,
        icu_phs: 0,
    };
    for n in nodes {
        n.visit(&mut counter, ());
    }
    assert_eq!(counter.texts, 2);
    assert_eq!(counter.icu_phs, 1);
}

// ============================================================================
// 3. PlaceholderRegistry & XML Helper tests
// ============================================================================

#[test]
fn test_placeholder_registry() {
    let mut reg = PlaceholderRegistry::new();
    let empty = IndexMap::new();
    assert_eq!(
        reg.get_start_tag_placeholder_name("p", &empty, false),
        "START_PARAGRAPH"
    );
    assert_eq!(reg.get_close_tag_placeholder_name("p"), "CLOSE_PARAGRAPH");
    assert_eq!(
        reg.get_start_tag_placeholder_name("P", &empty, false),
        "START_PARAGRAPH_1"
    );
    assert_eq!(
        reg.get_start_tag_placeholder_name("my-cmp", &empty, false),
        "START_TAG_MY-CMP"
    );

    let mut attrs1 = IndexMap::new();
    attrs1.insert("foo".to_string(), "a".to_string());
    attrs1.insert("bar".to_string(), "b".to_string());
    let mut attrs2 = IndexMap::new();
    attrs2.insert("bar".to_string(), "b".to_string());
    attrs2.insert("foo".to_string(), "a".to_string());
    assert_eq!(
        reg.get_start_tag_placeholder_name("span", &attrs1, false),
        "START_TAG_SPAN"
    );
    assert_eq!(
        reg.get_start_tag_placeholder_name("span", &attrs2, false),
        "START_TAG_SPAN"
    );

    assert_eq!(reg.get_placeholder_name("name", "c1"), "NAME");
    assert_eq!(reg.get_placeholder_name("name", "c1"), "NAME");
    assert_eq!(reg.get_placeholder_name("name", "c2"), "NAME_1");

    assert_eq!(
        reg.get_start_block_placeholder_name("else if", &[]),
        "START_BLOCK_ELSE_IF"
    );
    assert_eq!(
        reg.get_close_block_placeholder_name("else if"),
        "CLOSE_BLOCK_ELSE_IF"
    );
}

#[test]
fn test_xml_helper() {
    assert_eq!(
        xml::serialize(&[xml::Node::Declaration(xml::Declaration::new([(
            "version", "1.0"
        )]))]),
        "<?xml version=\"1.0\" ?>"
    );
    assert_eq!(
        xml::serialize(&[xml::Node::Text(xml::Text::new("<>'\"&"))]),
        "&lt;&gt;&apos;&quot;&amp;"
    );
    assert_eq!(
        xml::serialize(&[xml::Node::Tag(xml::Tag::new(
            "el",
            [("foo", "<\">")],
            Vec::new()
        ))]),
        "<el foo=\"&lt;&quot;&gt;\"/>"
    );
}

// ============================================================================
// 4. Extractor & Merger tests (`extractor_merger_spec.ts` & `i18n_parser_spec.ts`)
// ============================================================================

#[test]
fn test_extract_elements_attributes_and_metadata() {
    assert_eq!(
        extract_humanized("<div i18n=\"m|d|e\">text<span>nested</span></div>", &[], &[], true),
        vec![(
            vec![
                "text".to_string(),
                "<ph tag name=\"START_TAG_SPAN\">nested</ph name=\"CLOSE_TAG_SPAN\">".to_string()
            ],
            "m".to_string(),
            "d|e".to_string(),
            String::new(),
        )]
    );

    assert_eq!(
        extract_humanized(
            "<div i18n=\"m1|d1@@i1\"><span i18n-title=\"m2|d2@@i2\" title=\"single child\">nested</span></div>",
            &[],
            &[],
            true,
        ),
        vec![
            (
                vec!["<ph tag name=\"START_TAG_SPAN\">nested</ph name=\"CLOSE_TAG_SPAN\">".to_string()],
                "m1".to_string(),
                "d1".to_string(),
                "i1".to_string(),
            ),
            (
                vec!["single child".to_string()],
                "m2".to_string(),
                "d2".to_string(),
                "i2".to_string(),
            ),
        ]
    );

    // Trim whitespace from custom IDs (but not meanings)
    assert_eq!(
        extract_humanized("<div i18n=\"\n   m1|d1@@i1\n   \">test</div>", &[], &[], true),
        vec![(
            vec!["test".to_string()],
            "\n   m1".to_string(),
            "d1".to_string(),
            "i1".to_string(),
        )]
    );

    // Empty and placeholder-only elements/attributes are skipped
    assert!(extract_humanized("<div i18n=\"m|d\"></div>", &[], &[], true).is_empty());
    assert!(extract_humanized("<div i18n=\"m|d\">{{ foo }}</div>", &[], &[], true).is_empty());
    assert!(extract_humanized("<div i18n-title=\"m|d\" title></div>", &[], &[], true).is_empty());
    assert!(
        extract_humanized(
            "<div i18n-title=\"m|d\" title=\"{{ foo }}\"></div>",
            &[],
            &[],
            true
        )
        .is_empty()
    );
}

#[test]
fn test_extract_interpolation_custom_ph_and_whitespace() {
    assert_eq!(
        extract_humanized(
            "<div i18n=\"m|d\">before{{ exp //i18n(ph=\"teSt\") }}after</div>",
            &[],
            &[],
            true,
        ),
        vec![(
            vec!["[before, <ph name=\"TEST\"> exp //i18n(ph=\"teSt\") </ph>, after]".to_string()],
            "m".to_string(),
            "d".to_string(),
            String::new(),
        )]
    );

    assert_eq!(
        extract_humanized("<div i18n=\"m|d\">hello {{   foo   }}</div>", &[], &[], false),
        vec![(
            vec!["[hello , <ph name=\"INTERPOLATION\">foo</ph>, ]".to_string()],
            "m".to_string(),
            "d".to_string(),
            String::new(),
        )]
    );
}

#[test]
fn test_extract_icus_blocks_and_comments() {
    // Single ICU inside element -> single message keeping element meaning/description
    assert_eq!(
        extract_humanized(
            "<div i18n=\"m|d\">{count, plural, =0 {zero}}</div>",
            &[],
            &[],
            true
        ),
        vec![(
            vec!["{count, plural, =0 {[zero]}}".to_string()],
            "m".to_string(),
            "d".to_string(),
            String::new(),
        )]
    );

    // ICU with surrounding text -> outer message with ICU ph + separate ICU message
    assert_eq!(
        extract_humanized(
            "<div i18n=\"m|d@@i\">before{count, plural, =0 {text}}after</div>",
            &[],
            &[],
            true,
        ),
        vec![
            (
                vec![
                    "before".to_string(),
                    "<ph icu name=\"ICU\">{count, plural, =0 {[text]}}</ph>".to_string(),
                    "after".to_string(),
                ],
                "m".to_string(),
                "d".to_string(),
                "i".to_string(),
            ),
            (
                vec!["{count, plural, =0 {[text]}}".to_string()],
                String::new(),
                String::new(),
                String::new(),
            ),
        ]
    );

    // @if / @else blocks inside translated element
    assert_eq!(
        extract_humanized(
            "<span i18n=\"a|b|c\">@if (cond) {main content} @else {else content}</span>",
            &[],
            &[],
            true,
        ),
        vec![(
            vec![
                "<ph block name=\"START_BLOCK_IF\">main content</ph name=\"CLOSE_BLOCK_IF\">"
                    .to_string(),
                " ".to_string(),
                "<ph block name=\"START_BLOCK_ELSE\">else content</ph name=\"CLOSE_BLOCK_ELSE\">"
                    .to_string(),
            ],
            "a".to_string(),
            "b|c".to_string(),
            String::new(),
        )]
    );

    // Elements inside @switch / @case blocks
    assert_eq!(
        extract_humanized(
            "@switch (value) {@case (1) {<div i18n=\"a|b\">one</div>}@default {<div i18n=\"c|d\">def</div>}}",
            &[],
            &[],
            true,
        ),
        vec![
            (
                vec!["one".to_string()],
                "a".to_string(),
                "b".to_string(),
                String::new(),
            ),
            (
                vec!["def".to_string()],
                "c".to_string(),
                "d".to_string(),
                String::new(),
            ),
        ]
    );

    // Implicit tags and attributes
    assert_eq!(
        extract_humanized("<b>bold</b><i>italic</i>", &["b"], &[], true),
        vec![(
            vec!["bold".to_string()],
            String::new(),
            String::new(),
            String::new()
        )]
    );
    assert_eq!(
        extract_humanized(
            "<b title=\"bb\">bold</b><i title=\"ii\">italic</i>",
            &[],
            &[("b", &["title"])],
            true,
        ),
        vec![(
            vec!["bb".to_string()],
            String::new(),
            String::new(),
            String::new()
        )]
    );
}

#[test]
fn test_extract_error_cases() {
    assert_eq!(
        extract_errors("<p i18n><b i18n></b></p>", &[]),
        vec![(
            "Could not mark an element as translatable inside a translatable section".to_string(),
            "<b i18n></b>".to_string(),
        )]
    );
    assert_eq!(
        extract_errors("<!-- i18n -->", &[]),
        vec![("Unclosed block".to_string(), "<!-- i18n -->".to_string())]
    );
    assert_eq!(
        extract_errors("<!-- i18n --><p><!-- /i18n --></p>", &[]),
        vec![
            (
                "I18N blocks should not cross element boundaries".to_string(),
                "<!-- /i18n -->".to_string(),
            ),
            (
                "Unclosed block".to_string(),
                "<p><!-- /i18n --></p>".to_string(),
            ),
        ]
    );
}

#[test]
fn test_merge_translations_elements_attributes_icus_and_blocks() {
    assert_eq!(fake_translate("<p i18n=\"m|d\">foo</p>"), "<p>**foo**</p>");
    assert_eq!(
        fake_translate("<div>before<p i18n=\"m|d\">foo</p><!-- comment --></div>"),
        "<div>before<p>**foo**</p></div>"
    );
    assert_eq!(
        fake_translate("<p i18n-title=\"m|d\" title=\"foo\"></p>"),
        "<p title=\"**foo**\"></p>"
    );
    assert_eq!(
        fake_translate("<p i18n-title=\"@@id\" title=\"foo\"></p>"),
        "<p title=\"**foo**\"></p>"
    );
    assert_eq!(
        fake_translate("<div>{count, plural, =0 {<p i18n-title title=\"foo\"></p>}}</div>"),
        "<div>{count, plural, =0 {<p title=\"**foo**\"></p>}}</div>"
    );
    assert_eq!(
        fake_translate("before<!-- i18n --><p>foo</p><!-- /i18n -->after"),
        "before**[ph tag name=\"START_PARAGRAPH\">foo[/ph name=\"CLOSE_PARAGRAPH\">**after"
    );

    // Strip i18n markup when MissingTranslationStrategy::Ignore
    assert_eq!(fake_no_translate("<p i18n=\"m|d\">foo</p>"), "<p>foo</p>");
    assert_eq!(
        fake_no_translate("<p i18n-title=\"m|d\" title=\"foo\"></p>"),
        "<p title=\"foo\"></p>"
    );
    assert_eq!(
        fake_no_translate("before<!-- i18n --><p>foo</p><span><i>bar</i></span><!-- /i18n -->after"),
        "before<p>foo</p><span><i>bar</i></span>after"
    );

    // Merge with @if blocks both around and inside i18n elements using XLIFF 1.2!
    let tpl = "@if (show) {<p i18n>translatable element @if (foo) {with} @else if (bar) {blocks}</p>}";
    let mut bundle = MessageBundle::new(HtmlParser::new(), Vec::new(), HashMap::new(), None, true);
    assert!(bundle.update_from_template(tpl, "file.ts").is_empty());
    assert_eq!(bundle.get_messages().len(), 1);

    let xliff_trans = r#"<?xml version="1.0" encoding="UTF-8" ?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2">
  <file source-language="en" target-language="fr" datatype="plaintext" original="ng2.template">
    <body>
      <trans-unit id="3e17847a6823c7777ca57c7338167badca0f4d19" datatype="html">
        <source>translatable element <x id="START_BLOCK_IF" ctype="x-if" equiv-text="@if"/>with<x id="CLOSE_BLOCK_IF" ctype="x-if" equiv-text="}"/> <x id="START_BLOCK_ELSE_IF" ctype="x-else-if" equiv-text="@else if"/>blocks<x id="CLOSE_BLOCK_ELSE_IF" ctype="x-else-if" equiv-text="}"/></source>
        <target>élément traduisible <x id="START_BLOCK_IF" ctype="x-if" equiv-text="@if"/>avec<x id="CLOSE_BLOCK_IF" ctype="x-if" equiv-text="}"/> <x id="START_BLOCK_ELSE_IF" ctype="x-else-if" equiv-text="@else if"/>des blocs<x id="CLOSE_BLOCK_ELSE_IF" ctype="x-else-if" equiv-text="}"/></target>
      </trans-unit>
    </body>
  </file>
</xliff>"#;

    let parser = I18NHtmlParser::new(
        HtmlParser::new(),
        Some(xliff_trans),
        Some("xlf"),
        MissingTranslationStrategy::Error,
        None,
    )
    .unwrap();
    let merged = parser.parse(
        tpl,
        "file.ts",
        &TokenizeOptions {
            tokenize_expansion_forms: Some(true),
            ..Default::default()
        },
    );
    assert!(merged.errors.is_empty(), "errors: {:?}", merged.errors);
    assert_eq!(
        serialize_html_nodes(&merged.root_nodes),
        "@if (show) {<p>élément traduisible @if (foo) {avec} @else if (bar) {des blocs}</p>}"
    );
}

// ============================================================================
// 5. TranslationBundle & Whitespace Sensitivity tests
// ============================================================================

#[test]
fn test_translation_bundle_warning_and_error() {
    struct MockConsole(Mutex<Vec<String>>);
    impl Console for MockConsole {
        fn warn(&self, message: &str) {
            self.0.lock().unwrap().push(message.to_string());
        }
    }

    let span = dummy_span("src");
    let src_node = i18n::Node::Text(i18n::Text::new("src", span));
    let msg = Message::new(
        vec![src_node],
        IndexMap::new(),
        IndexMap::new(),
        "m",
        "d",
        "foo",
    );

    let console = Arc::new(MockConsole(Mutex::new(Vec::new())));
    let tb_warn = TranslationBundle::new(
        IndexMap::new(),
        Some("en".to_string()),
        |_| "foo".to_string(),
        None,
        MissingTranslationStrategy::Warning,
        Some(Arc::clone(&console) as Arc<dyn Console>),
    );
    let fallback = tb_warn.get(&msg).unwrap();
    assert_eq!(serialize_html_nodes(&fallback), "src");
    let warnings = console.0.lock().unwrap();
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("Missing translation for message \"foo\" for locale \"en\""));

    let tb_err = TranslationBundle::new(
        IndexMap::new(),
        None,
        |_| "foo".to_string(),
        None,
        MissingTranslationStrategy::Error,
        None,
    );
    assert!(
        tb_err
            .get(&msg)
            .unwrap_err()
            .contains("Missing translation for message \"foo\"")
    );
}

#[test]
fn test_whitespace_insensitive_message_bundle() {
    let one_line = "<div i18n>Hello {{ abc }}</div><div i18n>Before <a href=\"/foo\">First Second</a> After</div>";
    let multi_line = "<div i18n>\n  Hello {{   abc   }}\n</div>\n<div i18n>\n  Before\n  <a\n    href=\"/foo\">\n    First\n    Second\n  </a>\n  After\n</div>";

    let mut b1 = MessageBundle::new(HtmlParser::new(), Vec::new(), HashMap::new(), None, false);
    let mut b2 = MessageBundle::new(HtmlParser::new(), Vec::new(), HashMap::new(), None, false);
    assert!(b1.update_from_template(one_line, "url").is_empty());
    assert!(b2.update_from_template(multi_line, "url").is_empty());

    let xmb = Xmb::new();
    let ids1: Vec<String> = b1.get_messages().iter().map(|m| xmb.digest(m)).collect();
    let ids2: Vec<String> = b2.get_messages().iter().map(|m| xmb.digest(m)).collect();
    assert_eq!(ids1, ids2);
}

// ============================================================================
// 6. XLIFF 1.2 Serializer write & load (`xliff_spec.ts`)
// ============================================================================

#[test]
fn test_xliff_1_2_write_and_load() {
    const HTML: &str = r#"
<p i18n-title title="translatable attribute">not translatable</p>
<p i18n>translatable element <b>with placeholders</b> {{ interpolation}}</p>
<!-- i18n -->{ count, plural, =0 {<p>test</p>}}<!-- /i18n -->
<p i18n="m|d">foo</p>
<p i18n="m|d">foo</p>
<p i18n="m|d@@i">foo</p>
<p i18n="@@bar">foo</p>
<p i18n="ph names"><br><img><div></div></p>
<p i18n="@@baz">{ count, plural, =0 { { sex, select, other {<p>deeply nested</p>}} }}</p>
<p i18n>Test: { count, plural, =0 { { sex, select, other {<p>deeply nested</p>}} } =other {a lot}}</p>
<p i18n>multi
lines</p>
<p i18n>translatable element @if (foo) {with} @else if (bar) {blocks}</p>
"#;

    const EXPECTED_XLIFF: &str = r#"<?xml version="1.0" encoding="UTF-8" ?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2">
  <file source-language="en" datatype="plaintext" original="ng2.template">
    <body>
      <trans-unit id="983775b9a51ce14b036be72d4cfd65d68d64e231" datatype="html">
        <source>translatable attribute</source>
        <context-group purpose="location">
          <context context-type="sourcefile">file.ts</context>
          <context context-type="linenumber">2</context>
        </context-group>
      </trans-unit>
      <trans-unit id="ec1d033f2436133c14ab038286c4f5df4697484a" datatype="html">
        <source>translatable element <x id="START_BOLD_TEXT" ctype="x-b" equiv-text="&lt;b&gt;"/>with placeholders<x id="CLOSE_BOLD_TEXT" ctype="x-b" equiv-text="&lt;/b&gt;"/> <x id="INTERPOLATION" equiv-text="{{ interpolation}}"/></source>
        <context-group purpose="location">
          <context context-type="sourcefile">file.ts</context>
          <context context-type="linenumber">3</context>
        </context-group>
      </trans-unit>
      <trans-unit id="e2ccf3d131b15f54aa1fcf1314b1ca77c14bfcc2" datatype="html">
        <source>{VAR_PLURAL, plural, =0 {<x id="START_PARAGRAPH" ctype="x-p" equiv-text="&lt;p&gt;"/>test<x id="CLOSE_PARAGRAPH" ctype="x-p" equiv-text="&lt;/p&gt;"/>} }</source>
        <context-group purpose="location">
          <context context-type="sourcefile">file.ts</context>
          <context context-type="linenumber">4</context>
        </context-group>
      </trans-unit>
      <trans-unit id="db3e0a6a5a96481f60aec61d98c3eecddef5ac23" datatype="html">
        <source>foo</source>
        <context-group purpose="location">
          <context context-type="sourcefile">file.ts</context>
          <context context-type="linenumber">5</context>
        </context-group>
        <context-group purpose="location">
          <context context-type="sourcefile">file.ts</context>
          <context context-type="linenumber">6</context>
        </context-group>
        <note priority="1" from="description">d</note>
        <note priority="1" from="meaning">m</note>
      </trans-unit>
      <trans-unit id="i" datatype="html">
        <source>foo</source>
        <context-group purpose="location">
          <context context-type="sourcefile">file.ts</context>
          <context context-type="linenumber">7</context>
        </context-group>
        <note priority="1" from="description">d</note>
        <note priority="1" from="meaning">m</note>
      </trans-unit>
      <trans-unit id="bar" datatype="html">
        <source>foo</source>
        <context-group purpose="location">
          <context context-type="sourcefile">file.ts</context>
          <context context-type="linenumber">8</context>
        </context-group>
      </trans-unit>
      <trans-unit id="d7fa2d59aaedcaa5309f13028c59af8c85b8c49d" datatype="html">
        <source><x id="LINE_BREAK" ctype="lb" equiv-text="&lt;br/&gt;"/><x id="TAG_IMG" ctype="image" equiv-text="&lt;img/&gt;"/><x id="START_TAG_DIV" ctype="x-div" equiv-text="&lt;div&gt;"/><x id="CLOSE_TAG_DIV" ctype="x-div" equiv-text="&lt;/div&gt;"/></source>
        <context-group purpose="location">
          <context context-type="sourcefile">file.ts</context>
          <context context-type="linenumber">9</context>
        </context-group>
        <note priority="1" from="description">ph names</note>
      </trans-unit>
      <trans-unit id="baz" datatype="html">
        <source>{VAR_PLURAL, plural, =0 {{VAR_SELECT, select, other {<x id="START_PARAGRAPH" ctype="x-p" equiv-text="&lt;p&gt;"/>deeply nested<x id="CLOSE_PARAGRAPH" ctype="x-p" equiv-text="&lt;/p&gt;"/>} } } }</source>
        <context-group purpose="location">
          <context context-type="sourcefile">file.ts</context>
          <context context-type="linenumber">10</context>
        </context-group>
      </trans-unit>
      <trans-unit id="52ffa620dcd76247a56d5331f34e73f340a43cdb" datatype="html">
        <source>Test: <x id="ICU" equiv-text="{ count, plural, =0 {...} =other {...}}"/></source>
        <context-group purpose="location">
          <context context-type="sourcefile">file.ts</context>
          <context context-type="linenumber">11</context>
        </context-group>
      </trans-unit>
      <trans-unit id="1503afd0ccc20ff01d5e2266a9157b7b342ba494" datatype="html">
        <source>{VAR_PLURAL, plural, =0 {{VAR_SELECT, select, other {<x id="START_PARAGRAPH" ctype="x-p" equiv-text="&lt;p&gt;"/>deeply nested<x id="CLOSE_PARAGRAPH" ctype="x-p" equiv-text="&lt;/p&gt;"/>} } } =other {a lot} }</source>
        <context-group purpose="location">
          <context context-type="sourcefile">file.ts</context>
          <context context-type="linenumber">11</context>
        </context-group>
      </trans-unit>
      <trans-unit id="fcfa109b0e152d4c217dbc02530be0bcb8123ad1" datatype="html">
        <source>multi
lines</source>
        <context-group purpose="location">
          <context context-type="sourcefile">file.ts</context>
          <context context-type="linenumber">12</context>
        </context-group>
      </trans-unit>
      <trans-unit id="3e17847a6823c7777ca57c7338167badca0f4d19" datatype="html">
        <source>translatable element <x id="START_BLOCK_IF" ctype="x-if" equiv-text="@if"/>with<x id="CLOSE_BLOCK_IF" ctype="x-if" equiv-text="}"/> <x id="START_BLOCK_ELSE_IF" ctype="x-else-if" equiv-text="@else if"/>blocks<x id="CLOSE_BLOCK_ELSE_IF" ctype="x-else-if" equiv-text="}"/></source>
        <context-group purpose="location">
          <context context-type="sourcefile">file.ts</context>
          <context context-type="linenumber">14</context>
        </context-group>
      </trans-unit>
    </body>
  </file>
</xliff>
"#;

    let serializer = Xliff::new();
    let mut catalog = MessageBundle::new(HtmlParser::new(), Vec::new(), HashMap::new(), None, true);
    assert!(catalog.update_from_template(HTML, "file.ts").is_empty());
    assert_eq!(catalog.write(&serializer, None).unwrap(), EXPECTED_XLIFF);

    let load_xliff = r#"<?xml version="1.0" encoding="UTF-8" ?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2">
  <file source-language="en" target-language="fr" datatype="plaintext" original="ng2.template">
    <body>
      <trans-unit id="empty target" datatype="html">
        <source><x id="LINE_BREAK" ctype="lb"/></source>
        <target/>
      </trans-unit>
      <trans-unit id="mrk-test">
        <source>First sentence.</source>
        <seg-source><invalid-tag>Should not be parsed</invalid-tag></seg-source>
        <target>Translated <mrk mtype="seg" mid="1">first <x id="PH"/></mrk>.</target>
        <alt-trans><target>Ignored alt</target></alt-trans>
      </trans-unit>
    </body>
  </file>
</xliff>"#;

    let loaded = serializer.load(load_xliff, "url").unwrap();
    assert_eq!(loaded.locale.as_deref(), Some("fr"));
    assert_eq!(
        serialize_nodes(&loaded.i18n_nodes_by_msg_id["empty target"]).join(""),
        ""
    );
    assert_eq!(
        serialize_nodes(&loaded.i18n_nodes_by_msg_id["mrk-test"]).join(""),
        "Translated first <ph name=\"PH\"/>."
    );
}

// ============================================================================
// 7. XLIFF 2.0 Serializer write & load (`xliff2_spec.ts`)
// ============================================================================

#[test]
fn test_xliff_2_0_write_and_load() {
    const HTML: &str = r#"
<p i18n-title title="translatable attribute">not translatable</p>
<p i18n>translatable element <b>with placeholders</b> {{ interpolation}}</p>
<!-- i18n -->{ count, plural, =0 {<p>test</p>}}<!-- /i18n -->
<p i18n="m|d@@i">foo</p>
<p i18n="nested"><b><u>{{interpolation}} Text</u></b></p>
<p i18n="ph names"><br><img src="1.jpg"><img src="2.jpg"></p>
<p i18n="empty element">hello <span></span></p>
<p i18n="@@baz">{ count, plural, =0 { { sex, select, other {<p>deeply nested</p>}} }}</p>
<p i18n>Test: { count, plural, =0 { { sex, select, other {<p>deeply nested</p>}} } =other {a lot}}</p>
<p i18n>multi
lines</p>
<p i18n>translatable element @if (foo) {with} @else if (bar) {blocks}</p>
"#;

    const EXPECTED_XLIFF2: &str = r#"<?xml version="1.0" encoding="UTF-8" ?>
<xliff version="2.0" xmlns="urn:oasis:names:tc:xliff:document:2.0" srcLang="en">
  <file original="ng.template" id="ngi18n">
    <unit id="1933478729560469763">
      <notes>
        <note category="location">file.ts:2</note>
      </notes>
      <segment>
        <source>translatable attribute</source>
      </segment>
    </unit>
    <unit id="7056919470098446707">
      <notes>
        <note category="location">file.ts:3</note>
      </notes>
      <segment>
        <source>translatable element <pc id="0" equivStart="START_BOLD_TEXT" equivEnd="CLOSE_BOLD_TEXT" type="fmt" dispStart="&lt;b&gt;" dispEnd="&lt;/b&gt;">with placeholders</pc> <ph id="1" equiv="INTERPOLATION" disp="{{ interpolation}}"/></source>
      </segment>
    </unit>
    <unit id="2981514368455622387">
      <notes>
        <note category="location">file.ts:4</note>
      </notes>
      <segment>
        <source>{VAR_PLURAL, plural, =0 {<pc id="0" equivStart="START_PARAGRAPH" equivEnd="CLOSE_PARAGRAPH" type="other" dispStart="&lt;p&gt;" dispEnd="&lt;/p&gt;">test</pc>} }</source>
      </segment>
    </unit>
    <unit id="i">
      <notes>
        <note category="description">d</note>
        <note category="meaning">m</note>
        <note category="location">file.ts:5</note>
      </notes>
      <segment>
        <source>foo</source>
      </segment>
    </unit>
    <unit id="6440235004920703622">
      <notes>
        <note category="description">nested</note>
        <note category="location">file.ts:6</note>
      </notes>
      <segment>
        <source><pc id="0" equivStart="START_BOLD_TEXT" equivEnd="CLOSE_BOLD_TEXT" type="fmt" dispStart="&lt;b&gt;" dispEnd="&lt;/b&gt;"><pc id="1" equivStart="START_UNDERLINED_TEXT" equivEnd="CLOSE_UNDERLINED_TEXT" type="fmt" dispStart="&lt;u&gt;" dispEnd="&lt;/u&gt;"><ph id="2" equiv="INTERPOLATION" disp="{{interpolation}}"/> Text</pc></pc></source>
      </segment>
    </unit>
    <unit id="8779402634269838862">
      <notes>
        <note category="description">ph names</note>
        <note category="location">file.ts:7</note>
      </notes>
      <segment>
        <source><ph id="0" equiv="LINE_BREAK" type="fmt" disp="&lt;br/&gt;"/><ph id="1" equiv="TAG_IMG" type="image" disp="&lt;img/&gt;"/><ph id="2" equiv="TAG_IMG_1" type="image" disp="&lt;img/&gt;"/></source>
      </segment>
    </unit>
    <unit id="6536355551500405293">
      <notes>
        <note category="description">empty element</note>
        <note category="location">file.ts:8</note>
      </notes>
      <segment>
        <source>hello <pc id="0" equivStart="START_TAG_SPAN" equivEnd="CLOSE_TAG_SPAN" type="other" dispStart="&lt;span&gt;" dispEnd="&lt;/span&gt;"></pc></source>
      </segment>
    </unit>
    <unit id="baz">
      <notes>
        <note category="location">file.ts:9</note>
      </notes>
      <segment>
        <source>{VAR_PLURAL, plural, =0 {{VAR_SELECT, select, other {<pc id="0" equivStart="START_PARAGRAPH" equivEnd="CLOSE_PARAGRAPH" type="other" dispStart="&lt;p&gt;" dispEnd="&lt;/p&gt;">deeply nested</pc>} } } }</source>
      </segment>
    </unit>
    <unit id="6997386649824869937">
      <notes>
        <note category="location">file.ts:10</note>
      </notes>
      <segment>
        <source>Test: <ph id="0" equiv="ICU" disp="{ count, plural, =0 {...} =other {...}}"/></source>
      </segment>
    </unit>
    <unit id="5229984852258993423">
      <notes>
        <note category="location">file.ts:10</note>
      </notes>
      <segment>
        <source>{VAR_PLURAL, plural, =0 {{VAR_SELECT, select, other {<pc id="0" equivStart="START_PARAGRAPH" equivEnd="CLOSE_PARAGRAPH" type="other" dispStart="&lt;p&gt;" dispEnd="&lt;/p&gt;">deeply nested</pc>} } } =other {a lot} }</source>
      </segment>
    </unit>
    <unit id="2340165783990709777">
      <notes>
        <note category="location">file.ts:11,12</note>
      </notes>
      <segment>
        <source>multi
lines</source>
      </segment>
    </unit>
    <unit id="6618832065070552029">
      <notes>
        <note category="location">file.ts:13</note>
      </notes>
      <segment>
        <source>translatable element <pc id="0" equivStart="START_BLOCK_IF" equivEnd="CLOSE_BLOCK_IF" type="other" dispStart="@if" dispEnd="}">with</pc> <pc id="1" equivStart="START_BLOCK_ELSE_IF" equivEnd="CLOSE_BLOCK_ELSE_IF" type="other" dispStart="@else if" dispEnd="}">blocks</pc></source>
      </segment>
    </unit>
  </file>
</xliff>
"#;

    let serializer = Xliff2::new();
    let mut catalog = MessageBundle::new(HtmlParser::new(), Vec::new(), HashMap::new(), None, true);
    assert!(catalog.update_from_template(HTML, "file.ts").is_empty());
    assert_eq!(catalog.write(&serializer, None).unwrap(), EXPECTED_XLIFF2);

    let load_xliff2 = r#"<?xml version="1.0" encoding="UTF-8" ?>
<xliff version="2.0" xmlns="urn:oasis:names:tc:xliff:document:2.0" srcLang="en" trgLang="fr">
  <file original="ng.template" id="ngi18n">
    <unit id="6440235004920703622">
      <segment>
        <source>src</source>
        <target><pc id="0" equivStart="START_BOLD_TEXT" equivEnd="CLOSE_BOLD_TEXT"><pc id="1" equivStart="START_UNDERLINED_TEXT" equivEnd="CLOSE_UNDERLINED_TEXT">txeT <ph id="2" equiv="INTERPOLATION"/></pc></pc></target>
      </segment>
    </unit>
    <unit id="6618832065070552029">
      <segment>
        <target>élément traduisible <pc id="0" equivStart="START_BLOCK_IF" equivEnd="CLOSE_BLOCK_IF">avec</pc></target>
      </segment>
    </unit>
  </file>
</xliff>"#;

    let loaded = serializer.load(load_xliff2, "url").unwrap();
    assert_eq!(loaded.locale.as_deref(), Some("fr"));
    assert_eq!(
        serialize_nodes(&loaded.i18n_nodes_by_msg_id["6440235004920703622"]).join(""),
        "<ph name=\"START_BOLD_TEXT\"/><ph name=\"START_UNDERLINED_TEXT\"/>txeT <ph name=\"INTERPOLATION\"/><ph name=\"CLOSE_UNDERLINED_TEXT\"/><ph name=\"CLOSE_BOLD_TEXT\"/>"
    );
    assert_eq!(
        serialize_nodes(&loaded.i18n_nodes_by_msg_id["6618832065070552029"]).join(""),
        "élément traduisible <ph name=\"START_BLOCK_IF\"/>avec<ph name=\"CLOSE_BLOCK_IF\"/>"
    );

    // Version mismatch error
    assert!(
        serializer
            .load("<xliff version=\"1.2\"></xliff>", "url")
            .unwrap_err()
            .contains("The XLIFF file version 1.2 is not compatible with XLIFF 2.0 serializer")
    );
}

// ============================================================================
// 8. XMB & XTB Serializer write, load & roundtrip (`xmb_spec.ts` & `xtb_spec.ts`)
// ============================================================================

#[test]
fn test_xmb_write_and_xtb_load_and_merge() {
    const HTML: &str = r#"
<p>not translatable</p>
<p i18n>translatable element <b>with placeholders</b> {{ interpolation}}</p>
<!-- i18n -->{ count, plural, =0 {<p>test</p>}}<!-- /i18n -->
<p i18n="m|d">foo</p>
<p i18n="m|d@@i">foo</p>
<p i18n="@@bar">foo</p>
<p i18n="@@baz">{ count, plural, =0 { { sex, select, other {<p>deeply nested</p>}} }}</p>
<p i18n>Test: { count, plural, =0 { { sex, select, other {<p>deeply nested</p>}} } =other {a lot}}</p>
<p i18n>multi
lines</p>
<p i18n>translatable element @if (foo) {with} @else if (bar) {blocks}</p>"#;

    const EXPECTED_XMB: &str = r#"<?xml version="1.0" encoding="UTF-8" ?>
<!DOCTYPE messagebundle [
<!ELEMENT messagebundle (msg)*>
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

<!ELEMENT ex (#PCDATA)>
]>
<messagebundle handler="angular">
  <msg id="7056919470098446707"><source>file.ts:3</source>translatable element <ph name="START_BOLD_TEXT"><ex>&lt;b&gt;</ex>&lt;b&gt;</ph>with placeholders<ph name="CLOSE_BOLD_TEXT"><ex>&lt;/b&gt;</ex>&lt;/b&gt;</ph> <ph name="INTERPOLATION"><ex>{{ interpolation}}</ex>{{ interpolation}}</ph></msg>
  <msg id="2981514368455622387"><source>file.ts:4</source>{VAR_PLURAL, plural, =0 {<ph name="START_PARAGRAPH"><ex>&lt;p&gt;</ex>&lt;p&gt;</ph>test<ph name="CLOSE_PARAGRAPH"><ex>&lt;/p&gt;</ex>&lt;/p&gt;</ph>} }</msg>
  <msg id="7999024498831672133" desc="d" meaning="m"><source>file.ts:5</source>foo</msg>
  <msg id="i" desc="d" meaning="m"><source>file.ts:6</source>foo</msg>
  <msg id="bar"><source>file.ts:7</source>foo</msg>
  <msg id="baz"><source>file.ts:8</source>{VAR_PLURAL, plural, =0 {{VAR_SELECT, select, other {<ph name="START_PARAGRAPH"><ex>&lt;p&gt;</ex>&lt;p&gt;</ph>deeply nested<ph name="CLOSE_PARAGRAPH"><ex>&lt;/p&gt;</ex>&lt;/p&gt;</ph>} } } }</msg>
  <msg id="6997386649824869937"><source>file.ts:9</source>Test: <ph name="ICU"><ex>{ count, plural, =0 {...} =other {...}}</ex>{ count, plural, =0 {...} =other {...}}</ph></msg>
  <msg id="5229984852258993423"><source>file.ts:9</source>{VAR_PLURAL, plural, =0 {{VAR_SELECT, select, other {<ph name="START_PARAGRAPH"><ex>&lt;p&gt;</ex>&lt;p&gt;</ph>deeply nested<ph name="CLOSE_PARAGRAPH"><ex>&lt;/p&gt;</ex>&lt;/p&gt;</ph>} } } =other {a lot} }</msg>
  <msg id="2340165783990709777"><source>file.ts:10,11</source>multi
lines</msg>
  <msg id="6618832065070552029"><source>file.ts:12</source>translatable element <ph name="START_BLOCK_IF"><ex>@if</ex>@if</ph>with<ph name="CLOSE_BLOCK_IF"><ex>}</ex>}</ph> <ph name="START_BLOCK_ELSE_IF"><ex>@else if</ex>@else if</ph>blocks<ph name="CLOSE_BLOCK_ELSE_IF"><ex>}</ex>}</ph></msg>
</messagebundle>
"#;

    let xmb = Xmb::new();
    let mut catalog = MessageBundle::new(HtmlParser::new(), Vec::new(), HashMap::new(), None, true);
    assert!(catalog.update_from_template(HTML, "file.ts").is_empty());
    assert_eq!(catalog.write(&xmb, None).unwrap(), EXPECTED_XMB);
    assert_eq!(xmb.load(EXPECTED_XMB, "url").unwrap_err(), "Unsupported");

    let xtb = Xtb::new();
    assert_eq!(xtb.write(&[], None).unwrap_err(), "Unsupported");

    // XMB placeholder name mapping (`my-cmp` -> `START_TAG_MY_CMP`) + XTB roundtrip merge
    let custom_tag_tpl = "<div i18n><my-cmp>hello</my-cmp></div>";
    let mut custom_catalog =
        MessageBundle::new(HtmlParser::new(), Vec::new(), HashMap::new(), None, true);
    assert!(
        custom_catalog
            .update_from_template(custom_tag_tpl, "file.ts")
            .is_empty()
    );
    let custom_xmb = custom_catalog.write(&xmb, None).unwrap();
    assert!(custom_xmb.contains("name=\"START_TAG_MY_CMP\""));
    let msg_id = xmb.digest(&custom_catalog.get_messages()[0]);

    let xtb_content = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<translationbundle lang="fr">
  <translation id="{msg_id}"><ph name="START_TAG_MY_CMP"/>bonjour<ph name="CLOSE_TAG_MY_CMP"/></translation>
</translationbundle>"#
    );
    let parser = I18NHtmlParser::new(
        HtmlParser::new(),
        Some(&xtb_content),
        Some("xtb"),
        MissingTranslationStrategy::Error,
        None,
    )
    .unwrap();
    let merged = parser.parse(custom_tag_tpl, "file.ts", &TokenizeOptions::default());
    assert!(merged.errors.is_empty());
    assert_eq!(
        serialize_html_nodes(&merged.root_nodes),
        "<div><my-cmp>bonjour</my-cmp></div>"
    );

    // Lazy raw XTB bundle tolerates non-Angular entries
    let mixed_xtb = r#"<?xml version="1.0" encoding="UTF-8" ?>
<translationbundle lang="de">
  <translation id="angular">is great</translation>
  <translation id="non angular">is <invalid>less</invalid></translation>
</translationbundle>"#;
    let raw_bundle = xtb.load_raw(mixed_xtb, "url").unwrap();
    assert_eq!(raw_bundle.locale.as_deref(), Some("de"));
    assert_eq!(raw_bundle.len(), 2);
    assert_eq!(
        serialize_nodes(&raw_bundle.get("angular").unwrap().unwrap()).join(""),
        "is great"
    );
    assert!(
        raw_bundle
            .get("non angular")
            .unwrap()
            .unwrap_err()
            .contains("xtb parse errors")
    );
}
