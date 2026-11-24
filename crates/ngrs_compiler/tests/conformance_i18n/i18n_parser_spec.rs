//! Port of `_submodules/angular/packages/compiler/test/i18n/i18n_parser_spec.ts`.

use std::collections::HashMap;

use ngrs_compiler::i18n::{Message, digest, extract_messages, serialize_nodes};
use ngrs_compiler::ml_parser::html_parser::HtmlParser;
use ngrs_compiler::ml_parser::lexer::TokenizeOptions;

pub type HumanizedMessage = (Vec<String>, String, String, String);

fn hmsg(nodes: &[&str], meaning: &str, desc: &str, id: &str) -> HumanizedMessage {
    (
        nodes.iter().map(|s| (*s).to_string()).collect(),
        meaning.to_string(),
        desc.to_string(),
        id.to_string(),
    )
}

pub fn extract_messages_helper(
    html: &str,
    implicit_tags: &[&str],
    implicit_attrs: &[(&str, &[&str])],
    preserve_significant_whitespace: bool,
) -> Vec<Message> {
    let html_parser = HtmlParser::new();
    let options = TokenizeOptions {
        tokenize_expansion_forms: Some(true),
        ..Default::default()
    };
    let parse_result = html_parser.parse(html, "extractor spec", &options);
    assert!(
        parse_result.errors.len() <= 1,
        "unexpected parse errors: {}",
        parse_result
            .errors
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n")
    );

    let tags: Vec<String> = implicit_tags.iter().map(|s| (*s).to_string()).collect();
    let attrs: HashMap<String, Vec<String>> = implicit_attrs
        .iter()
        .map(|(k, v)| {
            (
                (*k).to_string(),
                v.iter().map(|s| (*s).to_string()).collect(),
            )
        })
        .collect();

    extract_messages(
        &parse_result.root_nodes,
        &tags,
        &attrs,
        preserve_significant_whitespace,
    )
    .messages
}

pub fn humanize_messages(html: &str) -> Vec<HumanizedMessage> {
    humanize_messages_with(html, &[], &[], true)
}

pub fn humanize_messages_with(
    html: &str,
    implicit_tags: &[&str],
    implicit_attrs: &[(&str, &[&str])],
    preserve_significant_whitespace: bool,
) -> Vec<HumanizedMessage> {
    extract_messages_helper(
        html,
        implicit_tags,
        implicit_attrs,
        preserve_significant_whitespace,
    )
    .into_iter()
    .map(|message| {
        (
            serialize_nodes(&message.nodes),
            message.meaning,
            message.description,
            message.id,
        )
    })
    .collect()
}

fn humanize_placeholders(html: &str) -> Vec<String> {
    extract_messages_helper(html, &[], &[], true)
        .into_iter()
        .map(|msg| {
            msg.placeholders
                .iter()
                .map(|(name, ph)| format!("{name}={}", ph.text))
                .collect::<Vec<_>>()
                .join(", ")
        })
        .collect()
}

fn humanize_placeholders_to_message(html: &str) -> Vec<String> {
    extract_messages_helper(html, &[], &[], true)
        .into_iter()
        .map(|msg| {
            msg.placeholder_to_message
                .iter()
                .map(|(k, sub_msg)| format!("{k}={}", digest(sub_msg)))
                .collect::<Vec<_>>()
                .join(", ")
        })
        .collect()
}

mod elements {
    use super::*;

    #[test]
    fn should_extract_from_elements() {
        assert_eq!(
            humanize_messages(r#"<div i18n="m|d">text</div>"#),
            vec![hmsg(&["text"], "m", "d", "")]
        );
    }

    #[test]
    fn should_extract_from_nested_elements() {
        assert_eq!(
            humanize_messages(r#"<div i18n="m|d">text<span><b>nested</b></span></div>"#),
            vec![hmsg(
                &[
                    "text",
                    r#"<ph tag name="START_TAG_SPAN"><ph tag name="START_BOLD_TEXT">nested</ph name="CLOSE_BOLD_TEXT"></ph name="CLOSE_TAG_SPAN">"#,
                ],
                "m",
                "d",
                "",
            )]
        );
    }

    #[test]
    fn should_not_create_a_message_for_empty_elements() {
        assert_eq!(
            humanize_messages(r#"<div i18n="m|d"></div>"#),
            Vec::<HumanizedMessage>::new()
        );
    }

    #[test]
    fn should_not_create_a_message_for_plain_elements() {
        assert_eq!(
            humanize_messages("<div></div>"),
            Vec::<HumanizedMessage>::new()
        );
    }

    #[test]
    fn should_support_void_elements() {
        assert_eq!(
            humanize_messages(r#"<div i18n="m|d"><p><br></p></div>"#),
            vec![hmsg(
                &[r#"<ph tag name="START_PARAGRAPH"><ph tag name="LINE_BREAK"/></ph name="CLOSE_PARAGRAPH">"#],
                "m",
                "d",
                "",
            )]
        );
    }

    #[test]
    fn should_trim_whitespace_from_custom_ids_but_not_meanings() {
        assert_eq!(
            humanize_messages("<div i18n=\"\n   m|d@@id\n   \">text</div>"),
            vec![hmsg(&["text"], "\n   m", "d", "id")]
        );
    }
}

mod attributes {
    use super::*;

    #[test]
    fn should_extract_from_attributes_outside_of_translatable_section() {
        assert_eq!(
            humanize_messages(r#"<div i18n-title="m|d" title="msg"></div>"#),
            vec![hmsg(&["msg"], "m", "d", "")]
        );
    }

    #[test]
    fn should_extract_from_attributes_in_translatable_element() {
        assert_eq!(
            humanize_messages(r#"<div i18n><p><b i18n-title="m|d" title="msg"></b></p></div>"#),
            vec![
                hmsg(
                    &[r#"<ph tag name="START_PARAGRAPH"><ph tag name="START_BOLD_TEXT"></ph name="CLOSE_BOLD_TEXT"></ph name="CLOSE_PARAGRAPH">"#],
                    "",
                    "",
                    "",
                ),
                hmsg(&["msg"], "m", "d", ""),
            ]
        );
    }

    #[test]
    fn should_extract_from_attributes_in_translatable_block() {
        assert_eq!(
            humanize_messages(
                r#"<!-- i18n --><p><b i18n-title="m|d" title="msg"></b></p><!-- /i18n -->"#
            ),
            vec![
                hmsg(&["msg"], "m", "d", ""),
                hmsg(
                    &[r#"<ph tag name="START_PARAGRAPH"><ph tag name="START_BOLD_TEXT"></ph name="CLOSE_BOLD_TEXT"></ph name="CLOSE_PARAGRAPH">"#],
                    "",
                    "",
                    "",
                ),
            ]
        );
    }

    #[test]
    fn should_extract_from_attributes_in_translatable_icu() {
        assert_eq!(
            humanize_messages(
                r#"<!-- i18n -->{count, plural, =0 {<p><b i18n-title="m|d" title="msg"></b></p>}}<!-- /i18n -->"#
            ),
            vec![
                hmsg(&["msg"], "m", "d", ""),
                hmsg(
                    &[r#"{count, plural, =0 {[<ph tag name="START_PARAGRAPH"><ph tag name="START_BOLD_TEXT"></ph name="CLOSE_BOLD_TEXT"></ph name="CLOSE_PARAGRAPH">]}}"#],
                    "",
                    "",
                    "",
                ),
            ]
        );
    }

    #[test]
    fn should_extract_from_attributes_in_non_translatable_icu() {
        assert_eq!(
            humanize_messages(
                r#"{count, plural, =0 {<p><b i18n-title="m|d" title="msg"></b></p>}}"#
            ),
            vec![hmsg(&["msg"], "m", "d", "")]
        );
    }

    #[test]
    fn should_not_create_a_message_for_empty_attributes() {
        assert_eq!(
            humanize_messages(r#"<div i18n-title="m|d" title></div>"#),
            Vec::<HumanizedMessage>::new()
        );
    }
}

mod interpolation {
    use super::*;

    #[test]
    fn should_replace_interpolation_with_placeholder() {
        assert_eq!(
            humanize_messages(r#"<div i18n="m|d">before{{ exp }}after</div>"#),
            vec![hmsg(
                &[r#"[before, <ph name="INTERPOLATION"> exp </ph>, after]"#],
                "m",
                "d",
                ""
            )]
        );
    }

    #[test]
    fn should_support_named_interpolation() {
        assert_eq!(
            humanize_messages(r#"<div i18n="m|d">before{{ exp //i18n(ph="teSt") }}after</div>"#),
            vec![hmsg(
                &[r#"[before, <ph name="TEST"> exp //i18n(ph="teSt") </ph>, after]"#],
                "m",
                "d",
                ""
            )]
        );

        assert_eq!(
            humanize_messages("<div i18n='m|d'>before{{ exp //i18n(ph='teSt') }}after</div>"),
            vec![hmsg(
                &[r#"[before, <ph name="TEST"> exp //i18n(ph='teSt') </ph>, after]"#],
                "m",
                "d",
                ""
            )]
        );
    }
}

mod blocks {
    use super::*;

    #[test]
    fn should_extract_from_blocks() {
        assert_eq!(
            humanize_messages(
                "<!-- i18n: meaning1|desc1 -->message1<!-- /i18n -->\n\
                 <!-- i18n: desc2 -->message2<!-- /i18n -->\n\
                 <!-- i18n -->message3<!-- /i18n -->"
            ),
            vec![
                hmsg(&["message1"], "meaning1", "desc1", ""),
                hmsg(&["message2"], "", "desc2", ""),
                hmsg(&["message3"], "", "", ""),
            ]
        );
    }

    #[test]
    fn should_extract_all_siblings() {
        assert_eq!(
            humanize_messages("<!-- i18n -->text<p>html<b>nested</b></p><!-- /i18n -->"),
            vec![hmsg(
                &[
                    "text",
                    r#"<ph tag name="START_PARAGRAPH">html, <ph tag name="START_BOLD_TEXT">nested</ph name="CLOSE_BOLD_TEXT"></ph name="CLOSE_PARAGRAPH">"#,
                ],
                "",
                "",
                "",
            )]
        );
    }
}

mod icu_messages {
    use super::*;

    #[test]
    fn should_extract_as_icu_when_single_child_of_an_element() {
        assert_eq!(
            humanize_messages(r#"<div i18n="m|d">{count, plural, =0 {zero}}</div>"#),
            vec![hmsg(&["{count, plural, =0 {[zero]}}"], "m", "d", "")]
        );
    }

    #[test]
    fn should_extract_as_icu_plus_ph_when_not_single_child_of_an_element() {
        assert_eq!(
            humanize_messages(r#"<div i18n="m|d">b{count, plural, =0 {zero}}a</div>"#),
            vec![
                hmsg(
                    &[
                        "b",
                        r#"<ph icu name="ICU">{count, plural, =0 {[zero]}}</ph>"#,
                        "a",
                    ],
                    "m",
                    "d",
                    "",
                ),
                hmsg(&["{count, plural, =0 {[zero]}}"], "", "", ""),
            ]
        );
    }

    #[test]
    fn should_extract_as_icu_plus_ph_when_wrapped_in_whitespace_in_an_element() {
        assert_eq!(
            humanize_messages(r#"<div i18n="m|d"> {count, plural, =0 {zero}} </div>"#),
            vec![
                hmsg(
                    &[
                        " ",
                        r#"<ph icu name="ICU">{count, plural, =0 {[zero]}}</ph>"#,
                        " ",
                    ],
                    "m",
                    "d",
                    "",
                ),
                hmsg(&["{count, plural, =0 {[zero]}}"], "", "", ""),
            ]
        );
    }

    #[test]
    fn should_extract_as_icu_when_single_child_of_a_block() {
        assert_eq!(
            humanize_messages("<!-- i18n:m|d -->{count, plural, =0 {zero}}<!-- /i18n -->"),
            vec![hmsg(&["{count, plural, =0 {[zero]}}"], "m", "d", "")]
        );
    }

    #[test]
    fn should_extract_as_icu_plus_ph_when_not_single_child_of_a_block() {
        assert_eq!(
            humanize_messages("<!-- i18n:m|d -->b{count, plural, =0 {zero}}a<!-- /i18n -->"),
            vec![
                hmsg(&["{count, plural, =0 {[zero]}}"], "", "", ""),
                hmsg(
                    &[
                        "b",
                        r#"<ph icu name="ICU">{count, plural, =0 {[zero]}}</ph>"#,
                        "a",
                    ],
                    "m",
                    "d",
                    "",
                ),
            ]
        );
    }

    #[test]
    fn should_not_extract_nested_icu_messages() {
        assert_eq!(
            humanize_messages(
                r#"<div i18n="m|d">b{count, plural, =0 {{sex, select, male {m}}}}a</div>"#
            ),
            vec![
                hmsg(
                    &[
                        "b",
                        r#"<ph icu name="ICU">{count, plural, =0 {[{sex, select, male {[m]}}]}}</ph>"#,
                        "a",
                    ],
                    "m",
                    "d",
                    "",
                ),
                hmsg(
                    &["{count, plural, =0 {[{sex, select, male {[m]}}]}}"],
                    "",
                    "",
                    ""
                ),
            ]
        );
    }

    #[test]
    fn should_preserve_whitespace_when_preserving_significant_whitespace() {
        let html = r#"<div i18n="m|d">{count, plural, =0 {{{   foo   }}}}</div>"#;
        assert_eq!(
            humanize_messages_with(html, &[], &[], true),
            vec![hmsg(
                &[r#"{count, plural, =0 {[[<ph name="INTERPOLATION">   foo   </ph>]]}}"#],
                "m",
                "d",
                ""
            )]
        );
    }

    #[test]
    fn should_normalize_whitespace_when_not_preserving_significant_whitespace() {
        let html = r#"<div i18n="m|d">{count, plural, =0 {{{   foo   }}}}</div>"#;
        assert_eq!(
            humanize_messages_with(html, &[], &[], false),
            vec![hmsg(
                &[r#"{count, plural, =0 {[[, <ph name="INTERPOLATION">foo</ph>, ]]}}"#],
                "m",
                "d",
                ""
            )]
        );
    }
}

mod implicit_elements {
    use super::*;

    #[test]
    fn should_extract_from_implicit_elements() {
        assert_eq!(
            humanize_messages_with("<b>bold</b><i>italic</i>", &["b"], &[], true),
            vec![hmsg(&["bold"], "", "", "")]
        );
    }
}

mod implicit_attributes {
    use super::*;

    #[test]
    fn should_extract_implicit_attributes() {
        assert_eq!(
            humanize_messages_with(
                r#"<b title="bb">bold</b><i title="ii">italic</i>"#,
                &[],
                &[("b", &["title"])],
                true,
            ),
            vec![hmsg(&["bb"], "", "", "")]
        );
    }
}

mod placeholders {
    use super::*;

    #[test]
    fn should_reuse_the_same_placeholder_name_for_tags() {
        let html = r#"<div i18n="m|d"><p>one</p><p>two</p><p other>three</p></div>"#;
        assert_eq!(
            humanize_messages(html),
            vec![hmsg(
                &[
                    r#"<ph tag name="START_PARAGRAPH">one</ph name="CLOSE_PARAGRAPH">"#,
                    r#"<ph tag name="START_PARAGRAPH">two</ph name="CLOSE_PARAGRAPH">"#,
                    r#"<ph tag name="START_PARAGRAPH_1">three</ph name="CLOSE_PARAGRAPH">"#,
                ],
                "m",
                "d",
                "",
            )]
        );

        assert_eq!(
            humanize_placeholders(html),
            vec!["START_PARAGRAPH=<p>, CLOSE_PARAGRAPH=</p>, START_PARAGRAPH_1=<p other>"]
        );
    }

    #[test]
    fn should_reuse_the_same_placeholder_name_for_interpolations() {
        let html = r#"<div i18n="m|d">{{ a }}{{ a }}{{ b }}</div>"#;
        assert_eq!(
            humanize_messages(html),
            vec![hmsg(
                &[
                    r#"[<ph name="INTERPOLATION"> a </ph>, <ph name="INTERPOLATION"> a </ph>, <ph name="INTERPOLATION_1"> b </ph>]"#
                ],
                "m",
                "d",
                "",
            )]
        );

        assert_eq!(
            humanize_placeholders(html),
            vec!["INTERPOLATION={{ a }}, INTERPOLATION_1={{ b }}"]
        );
    }

    #[test]
    fn should_reuse_the_same_placeholder_name_for_icu_messages() {
        let html = r#"<div i18n="m|d">{count, plural, =0 {0}}{count, plural, =0 {0}}{count, plural, =1 {1}}</div>"#;

        assert_eq!(
            humanize_messages(html),
            vec![
                hmsg(
                    &[
                        r#"<ph icu name="ICU">{count, plural, =0 {[0]}}</ph>"#,
                        r#"<ph icu name="ICU">{count, plural, =0 {[0]}}</ph>"#,
                        r#"<ph icu name="ICU_1">{count, plural, =1 {[1]}}</ph>"#,
                    ],
                    "m",
                    "d",
                    "",
                ),
                hmsg(&["{count, plural, =0 {[0]}}"], "", "", ""),
                hmsg(&["{count, plural, =0 {[0]}}"], "", "", ""),
                hmsg(&["{count, plural, =1 {[1]}}"], "", "", ""),
            ]
        );

        assert_eq!(
            humanize_placeholders(html),
            vec![
                "",
                "VAR_PLURAL=count",
                "VAR_PLURAL=count",
                "VAR_PLURAL=count",
            ]
        );

        assert_eq!(
            humanize_placeholders_to_message(html),
            vec![
                "ICU=f0f76923009914f1b05f41042a5c7231b9496504, ICU_1=73693d1f78d0fc882f0bcbce4cb31a0aa1995cfe",
                "",
                "",
                "",
            ]
        );
    }

    #[test]
    fn should_preserve_whitespace_when_preserving_significant_whitespace() {
        let html = r#"<div i18n="m|d">hello {{   foo   }}</div>"#;
        assert_eq!(
            humanize_messages_with(html, &[], &[], true),
            vec![hmsg(
                &[r#"[hello , <ph name="INTERPOLATION">   foo   </ph>]"#],
                "m",
                "d",
                ""
            )]
        );
    }

    #[test]
    fn should_normalize_whitespace_when_not_preserving_significant_whitespace() {
        let html = r#"<div i18n="m|d">hello {{   foo   }}</div>"#;
        assert_eq!(
            humanize_messages_with(html, &[], &[], false),
            vec![hmsg(
                &[r#"[hello , <ph name="INTERPOLATION">foo</ph>, ]"#],
                "m",
                "d",
                ""
            )]
        );
    }
}
