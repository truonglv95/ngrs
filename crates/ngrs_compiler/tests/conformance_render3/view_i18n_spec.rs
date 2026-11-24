//! 1:1 port of `@angular/compiler/test/render3/view/i18n_spec.ts`.

use pretty_assertions::assert_eq;

use ngrs_compiler::LEADING_TRIVIA_CHARS;
use ngrs_compiler::i18n::i18n_ast as i18n;
use ngrs_compiler::output::output_ast::{
    I18nMetaBlock, JSDocTag, JSDocTagName, LiteralPiece, LocalizedString, PlaceholderPiece,
};
use ngrs_compiler::render3::r3_ast as t;
use ngrs_compiler::render3::view::i18n::{
    I18nMeta, format_i18n_placeholder_name, i18n_meta_to_js_doc, parse_i18n_meta,
    serialize_i18n_message_for_get_msg, serialize_i18n_message_for_localize, serialize_icu_node,
};
use ngrs_compiler::util::ParseSourceSpan;

use super::util::{ParseR3Options, parse_r3 as parse, parse_r3_with_options};

fn meta(custom_id: Option<&str>, meaning: Option<&str>, description: Option<&str>) -> I18nMeta {
    I18nMetaBlock {
        id: None,
        custom_id: custom_id.map(str::to_string),
        legacy_ids: Vec::new(),
        description: description.map(str::to_string),
        meaning: meaning.map(str::to_string),
    }
}

fn literal(text: &str) -> LiteralPiece {
    LiteralPiece::new(text, None)
}

fn humanize_source_span(span: Option<&ParseSourceSpan>) -> String {
    let s = span.expect("expected ParseSourceSpan to be Some");
    format!("\"{s}\" ({}-{})", s.start.offset, s.end.offset)
}

// ============================================================================
// describe('Utils')
// ============================================================================

#[test]
fn format_i18n_placeholder_name_cases() {
    let cases = [
        ("", ""),
        ("ICU", "icu"),
        ("ICU_1", "icu_1"),
        ("ICU_1000", "icu_1000"),
        ("START_TAG_NG-CONTAINER", "startTagNgContainer"),
        ("START_TAG_NG-CONTAINER_1", "startTagNgContainer_1"),
        ("CLOSE_TAG_ITALIC", "closeTagItalic"),
        ("CLOSE_TAG_BOLD_1", "closeTagBold_1"),
    ];
    for (input, output) in cases {
        assert_eq!(format_i18n_placeholder_name(input, true), output);
    }
}

// describe('metadata serialization')
#[test]
fn parse_i18n_meta_cases() {
    assert_eq!(parse_i18n_meta(""), meta(None, None, None));
    assert_eq!(
        parse_i18n_meta("desc"),
        meta(Some(""), Some(""), Some("desc"))
    );
    assert_eq!(
        parse_i18n_meta("desc@@id"),
        meta(Some("id"), Some(""), Some("desc"))
    );
    assert_eq!(
        parse_i18n_meta("meaning|desc"),
        meta(Some(""), Some("meaning"), Some("desc"))
    );
    assert_eq!(
        parse_i18n_meta("meaning|desc@@id"),
        meta(Some("id"), Some("meaning"), Some("desc"))
    );
    assert_eq!(parse_i18n_meta("@@id"), meta(Some("id"), Some(""), Some("")));

    assert_eq!(parse_i18n_meta("\n   "), meta(None, None, None));
    assert_eq!(
        parse_i18n_meta("\n   desc\n   "),
        meta(Some(""), Some(""), Some("desc"))
    );
    assert_eq!(
        parse_i18n_meta("\n   desc@@id\n   "),
        meta(Some("id"), Some(""), Some("desc"))
    );
    assert_eq!(
        parse_i18n_meta("\n   meaning|desc\n   "),
        meta(Some(""), Some("meaning"), Some("desc"))
    );
    assert_eq!(
        parse_i18n_meta("\n   meaning|desc@@id\n   "),
        meta(Some("id"), Some("meaning"), Some("desc"))
    );
    assert_eq!(
        parse_i18n_meta("\n   @@id\n   "),
        meta(Some("id"), Some(""), Some(""))
    );
}

#[test]
fn serialize_i18n_head_cases() {
    let check_head = |m: I18nMeta, head_text: &str, cooked: &str, raw: &str| {
        let loc = LocalizedString::new(m, vec![literal(head_text)], Vec::new(), Vec::new(), None);
        let res = loc.serialize_i18n_head();
        assert_eq!(res.cooked, cooked);
        assert_eq!(res.raw, raw);
    };

    check_head(meta(None, None, None), "", "", "");
    check_head(
        meta(Some(""), Some(""), Some("desc")),
        "",
        ":desc:",
        ":desc:",
    );
    check_head(
        meta(Some("id"), Some(""), Some("desc")),
        "",
        ":desc@@id:",
        ":desc@@id:",
    );
    check_head(
        meta(Some(""), Some("meaning"), Some("desc")),
        "",
        ":meaning|desc:",
        ":meaning|desc:",
    );
    check_head(
        meta(Some("id"), Some("meaning"), Some("desc")),
        "",
        ":meaning|desc@@id:",
        ":meaning|desc@@id:",
    );
    check_head(meta(Some("id"), Some(""), Some("")), "", ":@@id:", ":@@id:");

    // Escaping colons (block markers)
    check_head(
        meta(Some("id:sub_id"), Some("meaning"), Some("desc")),
        "",
        ":meaning|desc@@id:sub_id:",
        r":meaning|desc@@id\:sub_id:",
    );
    check_head(
        meta(Some("id"), Some("meaning:sub_meaning"), Some("desc")),
        "",
        ":meaning:sub_meaning|desc@@id:",
        r":meaning\:sub_meaning|desc@@id:",
    );
    check_head(
        meta(Some("id"), Some("meaning"), Some("desc:sub_desc")),
        "",
        ":meaning|desc:sub_desc@@id:",
        r":meaning|desc\:sub_desc@@id:",
    );
    check_head(
        meta(Some("id"), Some("meaning"), Some("desc")),
        "message source",
        ":meaning|desc@@id:message source",
        ":meaning|desc@@id:message source",
    );
    check_head(
        meta(Some("id"), Some("meaning"), Some("desc")),
        ":message source",
        ":meaning|desc@@id::message source",
        ":meaning|desc@@id::message source",
    );
    check_head(
        meta(Some(""), Some(""), Some("")),
        "message source",
        "message source",
        "message source",
    );
    check_head(
        meta(Some(""), Some(""), Some("")),
        ":message source",
        ":message source",
        r"\:message source",
    );
}

#[test]
fn serialize_i18n_placeholder_block_cases() {
    let check_part = |part_text: &str, ph_name: &str, cooked: &str, raw: &str| {
        let loc = LocalizedString::new(
            meta(Some(""), Some(""), Some("")),
            vec![literal(""), literal(part_text)],
            vec![PlaceholderPiece::new(ph_name, None, None)],
            Vec::new(),
            None,
        );
        let res = loc.serialize_i18n_template_part(1);
        assert_eq!(res.cooked, cooked);
        assert_eq!(res.raw, raw);
    };

    check_part("", "", "", "");
    check_part("", "abc", ":abc:", ":abc:");
    check_part("message", "", "message", "message");
    check_part("message", "abc", ":abc:message", ":abc:message");
    check_part(":message", "", ":message", r"\:message");
    check_part(":message", "abc", ":abc::message", ":abc::message");
}

// describe('jsdoc generation')
#[test]
fn jsdoc_generates_with_description() {
    let doc_comment = i18n_meta_to_js_doc(&meta(Some(""), Some(""), Some("desc")));
    assert_eq!(
        doc_comment.tags,
        vec![JSDocTag::with_tag(JSDocTagName::Desc, Some("desc"))]
    );
}

#[test]
fn jsdoc_generates_with_no_description_suppressed() {
    let doc_comment = i18n_meta_to_js_doc(&meta(Some(""), Some(""), Some("")));
    assert_eq!(
        doc_comment.tags,
        vec![JSDocTag::with_tag(
            JSDocTagName::Suppress,
            Some("{msgDescriptions}")
        )]
    );
}

#[test]
fn jsdoc_generates_with_description_and_meaning() {
    let doc_comment = i18n_meta_to_js_doc(&meta(Some(""), Some("meaning"), Some("")));
    assert!(
        doc_comment
            .tags
            .contains(&JSDocTag::with_tag(JSDocTagName::Meaning, Some("meaning")))
    );
}

// ============================================================================
// describe('serializeI18nMessageForGetMsg')
// ============================================================================

fn serialize_for_get_msg(input: &str) -> String {
    let tree = parse(&format!("<div i18n>{input}</div>"));
    let t::Node::Element(root) = &tree.nodes[0] else {
        panic!("expected Element");
    };
    let Some(i18n::I18nMeta::Message(msg)) = &root.i18n else {
        panic!("expected i18n Message on root element");
    };
    serialize_i18n_message_for_get_msg(msg)
}

#[test]
fn get_msg_should_serialize_plain_text() {
    assert_eq!(serialize_for_get_msg("Some text"), "Some text");
}

#[test]
fn get_msg_should_serialize_text_with_interpolation() {
    assert_eq!(
        serialize_for_get_msg("Some text {{ valueA }} and {{ valueB + valueC }}"),
        "Some text {$interpolation} and {$interpolation_1}"
    );
}

#[test]
fn get_msg_should_serialize_interpolation_with_named_placeholder() {
    assert_eq!(
        serialize_for_get_msg(r#"{{ valueB + valueC // i18n(ph="PLACEHOLDER NAME") }}"#),
        "{$placeholderName}"
    );
}

#[test]
fn get_msg_should_serialize_content_with_html_tags() {
    assert_eq!(
        serialize_for_get_msg("A <span>B<div>C</div></span> D"),
        "A {$startTagSpan}B{$startTagDiv}C{$closeTagDiv}{$closeTagSpan} D"
    );
}

#[test]
fn get_msg_should_serialize_simple_icu() {
    assert_eq!(
        serialize_for_get_msg("{age, plural, 10 {ten} other {other}}"),
        "{VAR_PLURAL, plural, 10 {ten} other {other}}"
    );
}

#[test]
fn get_msg_should_serialize_nested_icus() {
    assert_eq!(
        serialize_for_get_msg(
            "{age, plural, 10 {ten {size, select, 1 {one} 2 {two} other {2+}}} other {other}}"
        ),
        "{VAR_PLURAL, plural, 10 {ten {VAR_SELECT, select, 1 {one} 2 {two} other {2+}}} other {other}}"
    );
}

#[test]
fn get_msg_should_serialize_icu_with_nested_html() {
    assert_eq!(
        serialize_for_get_msg(
            r#"{age, plural, 10 {<b>ten</b>} other {<div class="A">other</div>}}"#
        ),
        "{VAR_PLURAL, plural, 10 {{START_BOLD_TEXT}ten{CLOSE_BOLD_TEXT}} other {{START_TAG_DIV}other{CLOSE_TAG_DIV}}}"
    );
}

#[test]
fn get_msg_should_serialize_icu_with_nested_html_containing_further_icus() {
    assert_eq!(
        serialize_for_get_msg(
            "{gender, select, male {male} female {female} other {other}}<div>{gender, select, male {male} female {female} other {other}}</div>"
        ),
        "{$icu}{$startTagDiv}{$icu}{$closeTagDiv}"
    );
}

// ============================================================================
// describe('serializeI18nMessageForLocalize')
// ============================================================================

fn serialize_for_localize(
    input: &str,
) -> ngrs_compiler::render3::view::i18n::SerializedLocalizeMessage {
    let tree = parse_r3_with_options(
        &format!("<div i18n>{input}</div>"),
        ParseR3Options {
            leading_trivia_chars: Some(LEADING_TRIVIA_CHARS.to_vec()),
            ..ParseR3Options::default()
        },
    );
    let t::Node::Element(root) = &tree.nodes[0] else {
        panic!("expected Element");
    };
    let Some(i18n::I18nMeta::Message(msg)) = &root.i18n else {
        panic!("expected i18n Message on root element");
    };
    serialize_i18n_message_for_localize(msg)
}

fn assert_localize_texts(
    res: &ngrs_compiler::render3::view::i18n::SerializedLocalizeMessage,
    expected_parts: &[&str],
    expected_phs: &[&str],
) {
    let actual_parts: Vec<&str> = res.message_parts.iter().map(|p| p.text.as_str()).collect();
    let actual_phs: Vec<&str> = res.place_holders.iter().map(|p| p.text.as_str()).collect();
    assert_eq!(actual_parts, expected_parts);
    assert_eq!(actual_phs, expected_phs);
    for p in &res.message_parts {
        assert!(p.source_span.is_some());
    }
    for p in &res.place_holders {
        assert!(p.source_span.is_some());
    }
}

#[test]
fn localize_should_serialize_plain_text() {
    let res = serialize_for_localize("Some text");
    assert_localize_texts(&res, &["Some text"], &[]);
}

#[test]
fn localize_should_serialize_text_with_interpolation() {
    let res = serialize_for_localize("Some text {{ valueA }} and {{ valueB + valueC }} done");
    assert_localize_texts(
        &res,
        &["Some text ", " and ", " done"],
        &["INTERPOLATION", "INTERPOLATION_1"],
    );
}

#[test]
fn localize_should_compute_source_spans_when_serializing_text_with_interpolation() {
    let res = serialize_for_localize("Some text {{ valueA }} and {{ valueB + valueC }} done");

    assert_eq!(res.message_parts[0].text, "Some text ");
    assert_eq!(
        res.message_parts[0].source_span.as_ref().unwrap().to_string(),
        "Some text "
    );
    assert_eq!(res.message_parts[1].text, " and ");
    assert_eq!(
        res.message_parts[1].source_span.as_ref().unwrap().to_string(),
        " and "
    );
    assert_eq!(res.message_parts[2].text, " done");
    assert_eq!(
        res.message_parts[2].source_span.as_ref().unwrap().to_string(),
        " done"
    );

    assert_eq!(res.place_holders[0].text, "INTERPOLATION");
    assert_eq!(
        res.place_holders[0].source_span.as_ref().unwrap().to_string(),
        "{{ valueA }}"
    );
    assert_eq!(res.place_holders[1].text, "INTERPOLATION_1");
    assert_eq!(
        res.place_holders[1].source_span.as_ref().unwrap().to_string(),
        "{{ valueB + valueC }}"
    );
}

#[test]
fn localize_should_serialize_text_with_interpolation_at_start() {
    let res = serialize_for_localize("{{ valueA }} and {{ valueB + valueC }} done");
    assert_localize_texts(
        &res,
        &["", " and ", " done"],
        &["INTERPOLATION", "INTERPOLATION_1"],
    );
}

#[test]
fn localize_should_serialize_text_with_interpolation_at_end() {
    let res = serialize_for_localize("Some text {{ valueA }} and {{ valueB + valueC }}");
    assert_localize_texts(
        &res,
        &["Some text ", " and ", ""],
        &["INTERPOLATION", "INTERPOLATION_1"],
    );
}

#[test]
fn localize_should_serialize_only_interpolation() {
    let res = serialize_for_localize("{{ valueB + valueC }}");
    assert_localize_texts(&res, &["", ""], &["INTERPOLATION"]);
}

#[test]
fn localize_should_serialize_interpolation_with_named_placeholder() {
    let res = serialize_for_localize(r#"{{ valueB + valueC // i18n(ph="PLACEHOLDER NAME") }}"#);
    assert_localize_texts(&res, &["", ""], &["PLACEHOLDER_NAME"]);
}

#[test]
fn localize_should_serialize_content_with_html_tags() {
    let res = serialize_for_localize("A <span>B<div>C</div></span> D");
    assert_localize_texts(
        &res,
        &["A ", "B", "C", "", " D"],
        &[
            "START_TAG_SPAN",
            "START_TAG_DIV",
            "CLOSE_TAG_DIV",
            "CLOSE_TAG_SPAN",
        ],
    );
}

#[test]
fn localize_should_compute_source_spans_when_serializing_content_with_html_tags() {
    let res = serialize_for_localize("A <span>B<div>C</div></span> D");

    assert_eq!(res.message_parts[0].text, "A ");
    assert_eq!(
        res.message_parts[0].source_span.as_ref().unwrap().to_string(),
        "A "
    );
    assert_eq!(res.message_parts[1].text, "B");
    assert_eq!(
        res.message_parts[1].source_span.as_ref().unwrap().to_string(),
        "B"
    );
    assert_eq!(res.message_parts[2].text, "C");
    assert_eq!(
        res.message_parts[2].source_span.as_ref().unwrap().to_string(),
        "C"
    );
    assert_eq!(res.message_parts[3].text, "");
    assert_eq!(
        res.message_parts[3].source_span.as_ref().unwrap().to_string(),
        ""
    );
    assert_eq!(res.message_parts[4].text, " D");
    assert_eq!(
        res.message_parts[4].source_span.as_ref().unwrap().to_string(),
        " D"
    );

    assert_eq!(res.place_holders[0].text, "START_TAG_SPAN");
    assert_eq!(
        res.place_holders[0].source_span.as_ref().unwrap().to_string(),
        "<span>"
    );
    assert_eq!(res.place_holders[1].text, "START_TAG_DIV");
    assert_eq!(
        res.place_holders[1].source_span.as_ref().unwrap().to_string(),
        "<div>"
    );
    assert_eq!(res.place_holders[2].text, "CLOSE_TAG_DIV");
    assert_eq!(
        res.place_holders[2].source_span.as_ref().unwrap().to_string(),
        "</div>"
    );
    assert_eq!(res.place_holders[3].text, "CLOSE_TAG_SPAN");
    assert_eq!(
        res.place_holders[3].source_span.as_ref().unwrap().to_string(),
        "</span>"
    );
}

#[test]
fn localize_should_create_the_correct_source_spans_when_there_are_two_placeholders_next_to_each_other()
{
    let res = serialize_for_localize("<b>{{value}}</b>");
    assert_eq!(res.message_parts[0].text, "");
    assert_eq!(
        humanize_source_span(res.message_parts[0].source_span.as_ref()),
        "\"\" (10-10)"
    );
    assert_eq!(res.message_parts[1].text, "");
    assert_eq!(
        humanize_source_span(res.message_parts[1].source_span.as_ref()),
        "\"\" (13-13)"
    );
    assert_eq!(res.message_parts[2].text, "");
    assert_eq!(
        humanize_source_span(res.message_parts[2].source_span.as_ref()),
        "\"\" (22-22)"
    );
    assert_eq!(res.message_parts[3].text, "");
    assert_eq!(
        humanize_source_span(res.message_parts[3].source_span.as_ref()),
        "\"\" (26-26)"
    );

    assert_eq!(res.place_holders[0].text, "START_BOLD_TEXT");
    assert_eq!(
        humanize_source_span(res.place_holders[0].source_span.as_ref()),
        "\"<b>\" (10-13)"
    );
    assert_eq!(res.place_holders[1].text, "INTERPOLATION");
    assert_eq!(
        humanize_source_span(res.place_holders[1].source_span.as_ref()),
        "\"{{value}}\" (13-22)"
    );
    assert_eq!(res.place_holders[2].text, "CLOSE_BOLD_TEXT");
    assert_eq!(
        humanize_source_span(res.place_holders[2].source_span.as_ref()),
        "\"</b>\" (22-26)"
    );
}

#[test]
fn localize_should_create_the_correct_placeholder_source_spans_when_there_is_skipped_leading_whitespace()
{
    let res = serialize_for_localize("<b>   {{value}}</b>");
    assert_eq!(res.message_parts[0].text, "");
    assert_eq!(
        humanize_source_span(res.message_parts[0].source_span.as_ref()),
        "\"\" (10-10)"
    );
    assert_eq!(res.message_parts[1].text, "   ");
    assert_eq!(
        humanize_source_span(res.message_parts[1].source_span.as_ref()),
        "\"   \" (13-16)"
    );
    assert_eq!(res.message_parts[2].text, "");
    assert_eq!(
        humanize_source_span(res.message_parts[2].source_span.as_ref()),
        "\"\" (25-25)"
    );
    assert_eq!(res.message_parts[3].text, "");
    assert_eq!(
        humanize_source_span(res.message_parts[3].source_span.as_ref()),
        "\"\" (29-29)"
    );

    assert_eq!(res.place_holders[0].text, "START_BOLD_TEXT");
    assert_eq!(
        humanize_source_span(res.place_holders[0].source_span.as_ref()),
        "\"<b>\" (10-13)"
    );
    assert_eq!(res.place_holders[1].text, "INTERPOLATION");
    assert_eq!(
        humanize_source_span(res.place_holders[1].source_span.as_ref()),
        "\"{{value}}\" (16-25)"
    );
    assert_eq!(res.place_holders[2].text, "CLOSE_BOLD_TEXT");
    assert_eq!(
        humanize_source_span(res.place_holders[2].source_span.as_ref()),
        "\"</b>\" (25-29)"
    );
}

#[test]
fn localize_should_serialize_simple_icu() {
    let res = serialize_for_localize("{age, plural, 10 {ten} other {other}}");
    assert_localize_texts(
        &res,
        &["{VAR_PLURAL, plural, 10 {ten} other {other}}"],
        &[],
    );
}

#[test]
fn localize_should_serialize_nested_icus() {
    let res = serialize_for_localize(
        "{age, plural, 10 {ten {size, select, 1 {one} 2 {two} other {2+}}} other {other}}",
    );
    assert_localize_texts(
        &res,
        &["{VAR_PLURAL, plural, 10 {ten {VAR_SELECT, select, 1 {one} 2 {two} other {2+}}} other {other}}"],
        &[],
    );
}

#[test]
fn localize_should_serialize_icu_with_embedded_html() {
    let res = serialize_for_localize(
        r#"{age, plural, 10 {<b>ten</b>} other {<div class="A">other</div>}}"#,
    );
    assert_localize_texts(
        &res,
        &["{VAR_PLURAL, plural, 10 {{START_BOLD_TEXT}ten{CLOSE_BOLD_TEXT}} other {{START_TAG_DIV}other{CLOSE_TAG_DIV}}}"],
        &[],
    );
}

#[test]
fn localize_should_serialize_icu_with_embedded_interpolation() {
    let res =
        serialize_for_localize("{age, plural, 10 {<b>ten</b>} other {{{age}} years old}}");
    assert_localize_texts(
        &res,
        &["{VAR_PLURAL, plural, 10 {{START_BOLD_TEXT}ten{CLOSE_BOLD_TEXT}} other {{INTERPOLATION} years old}}"],
        &[],
    );
}

#[test]
fn localize_should_serialize_icu_with_nested_html_containing_further_icus() {
    let res = serialize_for_localize(
        "{gender, select, male {male} female {female} other {other}}<div>{gender, select, male {male} female {female} other {other}}</div>",
    );
    assert_localize_texts(
        &res,
        &["", "", "", "", ""],
        &["ICU", "START_TAG_DIV", "ICU", "CLOSE_TAG_DIV"],
    );
    assert!(res.place_holders[0].associated_message.is_some());
    assert!(res.place_holders[1].associated_message.is_none());
    assert!(res.place_holders[2].associated_message.is_some());
    assert!(res.place_holders[3].associated_message.is_none());
}

#[test]
fn localize_should_serialize_nested_icus_with_embedded_interpolation() {
    let res = serialize_for_localize(
        "{age, plural, 10 {ten {size, select, 1 {{{ varOne }}} 2 {{{ varTwo }}} other {2+}}} other {other}}",
    );
    assert_localize_texts(
        &res,
        &["{VAR_PLURAL, plural, 10 {ten {VAR_SELECT, select, 1 {{INTERPOLATION}} 2 {{INTERPOLATION_1}} other {2+}}} other {other}}"],
        &[],
    );
}

// ============================================================================
// describe('serializeIcuNode')
// ============================================================================

fn serialize_icu(input: &str) -> String {
    let tree = parse(&format!("<div i18n>{input}</div>"));
    let t::Node::Element(root) = &tree.nodes[0] else {
        panic!("expected Element");
    };
    let Some(i18n::I18nMeta::Message(root_i18n)) = &root.i18n else {
        panic!("expected Message");
    };
    let i18n::Node::Icu(icu) = &root_i18n.nodes[0] else {
        panic!("expected Icu node");
    };
    serialize_icu_node(icu)
}

#[test]
fn serialize_icu_node_should_serialize_a_simple_icu() {
    assert_eq!(
        serialize_icu("{age, plural, 10 {ten} other {other}}"),
        "{VAR_PLURAL, plural, 10 {ten} other {other}}"
    );
}

#[test]
fn serialize_icu_node_should_serialize_a_nested_icu() {
    assert_eq!(
        serialize_icu(
            "{age, plural, 10 {ten {size, select, 1 {one} 2 {two} other {2+}}} other {other}}"
        ),
        "{VAR_PLURAL, plural, 10 {ten {VAR_SELECT, select, 1 {one} 2 {two} other {2+}}} other {other}}"
    );
}

#[test]
fn serialize_icu_node_should_serialize_icu_with_nested_html() {
    assert_eq!(
        serialize_icu(r#"{age, plural, 10 {<b>ten</b>} other {<div class="A">other</div>}}"#),
        "{VAR_PLURAL, plural, 10 {{START_BOLD_TEXT}ten{CLOSE_BOLD_TEXT}} other {{START_TAG_DIV}other{CLOSE_TAG_DIV}}}"
    );
}

#[test]
fn serialize_icu_node_should_serialize_an_icu_with_embedded_interpolations() {
    assert_eq!(
        serialize_icu("{age, select, 10 {ten} other {{{age}} years old}}"),
        "{VAR_SELECT, select, 10 {ten} other {{INTERPOLATION} years old}}"
    );
}
