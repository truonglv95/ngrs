//! Port of `_submodules/angular/packages/compiler/test/i18n/extractor_merger_spec.ts`.

use std::collections::HashMap;
use std::sync::Arc;

use indexmap::IndexMap;
use ngrs_compiler::core::MissingTranslationStrategy;
use ngrs_compiler::i18n::{
    self, TranslationBundle, digest, extract_messages, merge_translations,
    serialize_nodes as serialize_i18n_nodes,
};
use ngrs_compiler::ml_parser::ast as html;
use ngrs_compiler::ml_parser::html_parser::HtmlParser;
use ngrs_compiler::ml_parser::lexer::TokenizeOptions;
use ngrs_compiler::util::{ParseLocation, ParseSourceFile, ParseSourceSpan};

use super::integration_common::serialize_html_nodes;

type ExtractedTuple = (Vec<String>, String, String, String);

fn tup(nodes: &[&str], meaning: &str, desc: &str, id: &str) -> ExtractedTuple {
    (
        nodes.iter().map(|s| (*s).to_string()).collect(),
        meaning.to_string(),
        desc.to_string(),
        id.to_string(),
    )
}

fn parse_html(source: &str) -> Vec<html::Node> {
    let html_parser = HtmlParser::new();
    let options = TokenizeOptions {
        tokenize_expansion_forms: Some(true),
        ..Default::default()
    };
    let parse_result = html_parser.parse(source, "extractor spec", &options);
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
    parse_result.root_nodes
}

fn extract(html_src: &str) -> Vec<ExtractedTuple> {
    extract_with(html_src, &[], &[])
}

fn extract_with(
    html_src: &str,
    implicit_tags: &[&str],
    implicit_attrs: &[(&str, &[&str])],
) -> Vec<ExtractedTuple> {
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
    let result = extract_messages(&parse_html(html_src), &tags, &attrs, true);
    assert!(
        result.errors.is_empty(),
        "unexpected errors: {}",
        result
            .errors
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n")
    );
    result
        .messages
        .into_iter()
        .map(|m| (serialize_i18n_nodes(&m.nodes), m.meaning, m.description, m.id))
        .collect()
}

fn extract_errors(html_src: &str, implicit_tags: &[&str]) -> Vec<(String, String)> {
    let tags: Vec<String> = implicit_tags.iter().map(|s| (*s).to_string()).collect();
    let errors = extract_messages(&parse_html(html_src), &tags, &HashMap::new(), true).errors;
    errors
        .into_iter()
        .map(|e| (e.msg, e.span.to_string()))
        .collect()
}

fn dummy_span(text: &str) -> ParseSourceSpan {
    let file = Arc::new(ParseSourceFile::new(text.to_string(), "url".to_string()));
    let start = ParseLocation::new(Arc::clone(&file), 0, 0, 0);
    let end = ParseLocation::new(file, text.len(), 0, text.len());
    ParseSourceSpan::new(start, end)
}

fn fake_translate(content: &str) -> String {
    let html_nodes = parse_html(content);
    let messages = extract_messages(&html_nodes, &[], &HashMap::new(), true).messages;
    let mut i18n_msg_map: IndexMap<String, Vec<i18n::Node>> = IndexMap::new();
    let span = dummy_span("fake");

    for message in &messages {
        let id = digest(message);
        let text = serialize_i18n_nodes(&message.nodes)
            .join("")
            .replace('<', "[");
        i18n_msg_map.insert(
            id,
            vec![i18n::Node::Text(i18n::Text::new(
                format!("**{text}**"),
                span.clone(),
            ))],
        );
    }

    let translation_bundle = TranslationBundle::new(
        i18n_msg_map,
        None,
        digest,
        None,
        MissingTranslationStrategy::Warning,
        None,
    );
    let output = merge_translations(&html_nodes, &translation_bundle, &[], &HashMap::new());
    assert!(output.errors.is_empty(), "errors: {:?}", output.errors);
    serialize_html_nodes(&output.root_nodes).join("")
}

fn fake_no_translate(content: &str) -> String {
    let html_nodes = parse_html(content);
    let translation_bundle = TranslationBundle::new(
        IndexMap::new(),
        None,
        digest,
        None,
        MissingTranslationStrategy::Ignore,
        None,
    );
    let output = merge_translations(&html_nodes, &translation_bundle, &[], &HashMap::new());
    assert!(output.errors.is_empty(), "errors: {:?}", output.errors);
    serialize_html_nodes(&output.root_nodes).join("")
}

mod extractor {
    use super::*;

    mod elements {
        use super::*;

        #[test]
        fn should_extract_from_elements() {
            assert_eq!(
                extract(r#"<div i18n="m|d|e">text<span>nested</span></div>"#),
                vec![tup(
                    &[
                        "text",
                        r#"<ph tag name="START_TAG_SPAN">nested</ph name="CLOSE_TAG_SPAN">"#
                    ],
                    "m",
                    "d|e",
                    "",
                )]
            );
        }

        #[test]
        fn should_extract_from_attributes() {
            assert_eq!(
                extract(
                    r#"<div i18n="m1|d1"><span i18n-title="m2|d2" title="single child">nested</span></div>"#
                ),
                vec![
                    tup(
                        &[r#"<ph tag name="START_TAG_SPAN">nested</ph name="CLOSE_TAG_SPAN">"#],
                        "m1",
                        "d1",
                        "",
                    ),
                    tup(&["single child"], "m2", "d2", ""),
                ]
            );
        }

        #[test]
        fn should_extract_from_attributes_with_id() {
            assert_eq!(
                extract(
                    r#"<div i18n="m1|d1@@i1"><span i18n-title="m2|d2@@i2" title="single child">nested</span></div>"#
                ),
                vec![
                    tup(
                        &[r#"<ph tag name="START_TAG_SPAN">nested</ph name="CLOSE_TAG_SPAN">"#],
                        "m1",
                        "d1",
                        "i1",
                    ),
                    tup(&["single child"], "m2", "d2", "i2"),
                ]
            );
        }

        #[test]
        fn should_trim_whitespace_from_custom_ids_but_not_meanings() {
            assert_eq!(
                extract("<div i18n=\"\n   m1|d1@@i1\n   \">test</div>"),
                vec![tup(&["test"], "\n   m1", "d1", "i1")]
            );
        }

        #[test]
        fn should_extract_from_attributes_without_meaning_and_with_id() {
            assert_eq!(
                extract(
                    r#"<div i18n="d1@@i1"><span i18n-title="d2@@i2" title="single child">nested</span></div>"#
                ),
                vec![
                    tup(
                        &[r#"<ph tag name="START_TAG_SPAN">nested</ph name="CLOSE_TAG_SPAN">"#],
                        "",
                        "d1",
                        "i1",
                    ),
                    tup(&["single child"], "", "d2", "i2"),
                ]
            );
        }

        #[test]
        fn should_extract_from_attributes_with_id_only() {
            assert_eq!(
                extract(
                    r#"<div i18n="@@i1"><span i18n-title="@@i2" title="single child">nested</span></div>"#
                ),
                vec![
                    tup(
                        &[r#"<ph tag name="START_TAG_SPAN">nested</ph name="CLOSE_TAG_SPAN">"#],
                        "",
                        "",
                        "i1",
                    ),
                    tup(&["single child"], "", "", "i2"),
                ]
            );
        }

        #[test]
        fn should_extract_from_icu_messages() {
            assert_eq!(
                extract(
                    r#"<div i18n="m|d">{count, plural, =0 { <p i18n-title i18n-desc title="title" desc="desc"></p>}}</div>"#
                ),
                vec![
                    tup(
                        &[r#"{count, plural, =0 {[<ph tag name="START_PARAGRAPH"></ph name="CLOSE_PARAGRAPH">]}}"#],
                        "m",
                        "d",
                        "",
                    ),
                    tup(&["title"], "", "", ""),
                    tup(&["desc"], "", "", ""),
                ]
            );
        }

        #[test]
        fn should_not_create_a_message_for_empty_elements() {
            assert_eq!(
                extract(r#"<div i18n="m|d"></div>"#),
                Vec::<ExtractedTuple>::new()
            );
        }

        #[test]
        fn should_not_create_a_message_for_placeholder_only_elements() {
            assert_eq!(
                extract(r#"<div i18n="m|d">{{ foo }}</div>"#),
                Vec::<ExtractedTuple>::new()
            );
        }

        #[test]
        fn should_ignore_implicit_elements_in_translatable_elements() {
            assert_eq!(
                extract_with(r#"<div i18n="m|d"><p></p></div>"#, &["p"], &[]),
                vec![tup(
                    &[r#"<ph tag name="START_PARAGRAPH"></ph name="CLOSE_PARAGRAPH">"#],
                    "m",
                    "d",
                    "",
                )]
            );
        }
    }

    mod blocks {
        use super::*;

        #[test]
        fn should_extract_from_elements_inside_blocks() {
            assert_eq!(
                extract(
                    "@switch (value) {\
                     @case (1) {<div i18n=\"a|b|c\">one <span>nested</span></div>}\
                     @case (2) {<strong i18n=\"d|e|f\">two <span>nested</span></strong>}\
                     @default {<strong i18n=\"g|h|i\">default <span>nested</span></strong>}\
                     }"
                ),
                vec![
                    tup(
                        &[
                            "one ",
                            r#"<ph tag name="START_TAG_SPAN">nested</ph name="CLOSE_TAG_SPAN">"#
                        ],
                        "a",
                        "b|c",
                        "",
                    ),
                    tup(
                        &[
                            "two ",
                            r#"<ph tag name="START_TAG_SPAN">nested</ph name="CLOSE_TAG_SPAN">"#
                        ],
                        "d",
                        "e|f",
                        "",
                    ),
                    tup(
                        &[
                            "default ",
                            r#"<ph tag name="START_TAG_SPAN">nested</ph name="CLOSE_TAG_SPAN">"#
                        ],
                        "g",
                        "h|i",
                        "",
                    ),
                ]
            );
        }

        #[test]
        fn should_extract_from_i18n_comment_blocks_inside_blocks() {
            assert_eq!(
                extract(
                    "@switch (value) {\
                     @case (1) {<!-- i18n: oneMeaning|oneDesc -->one message<!-- /i18n -->}\
                     @case (2) {<!-- i18n: twoMeaning|twoDesc -->two message<!-- /i18n -->}\
                     @default {<!-- i18n: defaultMeaning|defaultDesc -->default message<!-- /i18n -->}\
                     }"
                ),
                vec![
                    tup(&["one message"], "oneMeaning", "oneDesc", ""),
                    tup(&["two message"], "twoMeaning", "twoDesc", ""),
                    tup(&["default message"], "defaultMeaning", "defaultDesc", ""),
                ]
            );
        }

        #[test]
        fn should_extract_icus_from_elements_inside_blocks() {
            assert_eq!(
                extract(
                    "@switch (value) {\
                     @case (1) {<div i18n=\"a|b\">{count, plural, =0 {oneText}}</div>}\
                     @case (2) {<div i18n=\"c|d\">{count, plural, =0 {twoText}}</div>}\
                     @default {<div i18n=\"e|f\">{count, plural, =0 {defaultText}}</div>}\
                     }"
                ),
                vec![
                    tup(&["{count, plural, =0 {[oneText]}}"], "a", "b", ""),
                    tup(&["{count, plural, =0 {[twoText]}}"], "c", "d", ""),
                    tup(&["{count, plural, =0 {[defaultText]}}"], "e", "f", ""),
                ]
            );
        }

        #[test]
        fn should_not_extract_messages_from_icus_directly_inside_blocks() {
            let expression = "{count, plural, =0 {text}}";
            let tpl = format!(
                "@switch (value) {{@case (1) {{{expression}}}@case (2) {{{expression}}}@default {{{expression}}}}}"
            );
            assert_eq!(extract(&tpl), Vec::<ExtractedTuple>::new());
        }

        #[test]
        fn should_handle_blocks_inside_of_translated_elements() {
            assert_eq!(
                extract(
                    r#"<span i18n="a|b|c">@if (cond) {main content} @else {else content}</span>`"#
                ),
                vec![tup(
                    &[
                        r#"<ph block name="START_BLOCK_IF">main content</ph name="CLOSE_BLOCK_IF">"#,
                        " ",
                        r#"<ph block name="START_BLOCK_ELSE">else content</ph name="CLOSE_BLOCK_ELSE">"#,
                    ],
                    "a",
                    "b|c",
                    "",
                )]
            );
        }
    }

    mod i18n_comment_blocks {
        use super::*;

        #[test]
        fn should_extract_from_blocks() {
            assert_eq!(
                extract(
                    "<!-- i18n: meaning1|desc1 -->message1<!-- /i18n -->\n\
                     <!-- i18n: desc2 -->message2<!-- /i18n -->\n\
                     <!-- i18n -->message3<!-- /i18n -->\n\
                     <!-- i18n: meaning4|desc4@@id4 -->message4<!-- /i18n -->\n\
                     <!-- i18n: @@id5 -->message5<!-- /i18n -->"
                ),
                vec![
                    tup(&["message1"], "meaning1", "desc1", ""),
                    tup(&["message2"], "", "desc2", ""),
                    tup(&["message3"], "", "", ""),
                    tup(&["message4"], "meaning4", "desc4", "id4"),
                    tup(&["message5"], "", "", "id5"),
                ]
            );
        }

        #[test]
        fn should_ignore_implicit_elements_in_blocks() {
            assert_eq!(
                extract_with("<!-- i18n:m|d --><p></p><!-- /i18n -->", &["p"], &[]),
                vec![tup(
                    &[r#"<ph tag name="START_PARAGRAPH"></ph name="CLOSE_PARAGRAPH">"#],
                    "m",
                    "d",
                    "",
                )]
            );
        }

        #[test]
        fn should_extract_siblings() {
            assert_eq!(
                extract(
                    "<!-- i18n -->text<p>html<b>nested</b></p>{count, plural, =0 {<span>html</span>}}{{interp}}<!-- /i18n -->"
                ),
                vec![
                    tup(
                        &[r#"{count, plural, =0 {[<ph tag name="START_TAG_SPAN">html</ph name="CLOSE_TAG_SPAN">]}}"#],
                        "",
                        "",
                        "",
                    ),
                    tup(
                        &[
                            "text",
                            r#"<ph tag name="START_PARAGRAPH">html, <ph tag name="START_BOLD_TEXT">nested</ph name="CLOSE_BOLD_TEXT"></ph name="CLOSE_PARAGRAPH">"#,
                            r#"<ph icu name="ICU">{count, plural, =0 {[<ph tag name="START_TAG_SPAN">html</ph name="CLOSE_TAG_SPAN">]}}</ph>"#,
                            r#"[<ph name="INTERPOLATION">interp</ph>]"#,
                        ],
                        "",
                        "",
                        "",
                    ),
                ]
            );
        }

        #[test]
        fn should_ignore_other_comments() {
            assert_eq!(
                extract("<!-- i18n: meaning1|desc1@@id1 --><!-- other -->message1<!-- /i18n -->"),
                vec![tup(&["message1"], "meaning1", "desc1", "id1")]
            );
        }

        #[test]
        fn should_not_create_a_message_for_empty_blocks() {
            assert_eq!(
                extract("<!-- i18n: meaning1|desc1 --><!-- /i18n -->"),
                Vec::<ExtractedTuple>::new()
            );
        }
    }

    mod icu_messages {
        use super::*;

        #[test]
        fn should_extract_icu_messages_from_translatable_elements() {
            assert_eq!(
                extract(r#"<div i18n="m|d">{count, plural, =0 {text}}</div>"#),
                vec![tup(&["{count, plural, =0 {[text]}}"], "m", "d", "")]
            );

            assert_eq!(
                extract_with("<div>{count, plural, =0 {text}}</div>", &["div"], &[]),
                vec![tup(&["{count, plural, =0 {[text]}}"], "", "", "")]
            );

            assert_eq!(
                extract(r#"<div i18n="m|d@@i">before{count, plural, =0 {text}}after</div>"#),
                vec![
                    tup(
                        &[
                            "before",
                            r#"<ph icu name="ICU">{count, plural, =0 {[text]}}</ph>"#,
                            "after"
                        ],
                        "m",
                        "d",
                        "i",
                    ),
                    tup(&["{count, plural, =0 {[text]}}"], "", "", ""),
                ]
            );
        }

        #[test]
        fn should_extract_icu_messages_from_translatable_block() {
            assert_eq!(
                extract("<!-- i18n:m|d -->{count, plural, =0 {text}}<!-- /i18n -->"),
                vec![tup(&["{count, plural, =0 {[text]}}"], "m", "d", "")]
            );

            assert_eq!(
                extract("<!-- i18n:m|d -->before{count, plural, =0 {text}}after<!-- /i18n -->"),
                vec![
                    tup(&["{count, plural, =0 {[text]}}"], "", "", ""),
                    tup(
                        &[
                            "before",
                            r#"<ph icu name="ICU">{count, plural, =0 {[text]}}</ph>"#,
                            "after"
                        ],
                        "m",
                        "d",
                        "",
                    ),
                ]
            );
        }

        #[test]
        fn should_not_extract_icu_messages_outside_of_i18n_sections() {
            assert_eq!(
                extract("{count, plural, =0 {text}}"),
                Vec::<ExtractedTuple>::new()
            );
        }

        #[test]
        fn should_ignore_nested_icu_messages() {
            assert_eq!(
                extract(r#"<div i18n="m|d">{count, plural, =0 { {sex, select, male {m}} }}</div>"#),
                vec![tup(
                    &["{count, plural, =0 {[{sex, select, male {[m]}},  ]}}"],
                    "m",
                    "d",
                    ""
                )]
            );
        }

        #[test]
        fn should_ignore_implicit_elements_in_non_translatable_icu_messages() {
            assert_eq!(
                extract_with(
                    r#"<div i18n="m|d@@i">{count, plural, =0 { {sex, select, male {<p>ignore</p>}} }}</div>"#,
                    &["p"],
                    &[],
                ),
                vec![tup(
                    &[
                        r#"{count, plural, =0 {[{sex, select, male {[<ph tag name="START_PARAGRAPH">ignore</ph name="CLOSE_PARAGRAPH">]}},  ]}}"#
                    ],
                    "m",
                    "d",
                    "i",
                )]
            );
        }

        #[test]
        fn should_ignore_implicit_elements_in_non_translatable_icu_messages_2() {
            assert_eq!(
                extract_with(
                    "{count, plural, =0 { {sex, select, male {<p>ignore</p>}} }}",
                    &["p"],
                    &[],
                ),
                Vec::<ExtractedTuple>::new()
            );
        }
    }

    mod attributes {
        use super::*;

        #[test]
        fn should_extract_from_attributes_outside_of_translatable_sections() {
            assert_eq!(
                extract(r#"<div i18n-title="m|d@@i" title="msg"></div>"#),
                vec![tup(&["msg"], "m", "d", "i")]
            );
        }

        #[test]
        fn should_extract_from_attributes_in_translatable_elements() {
            assert_eq!(
                extract(r#"<div i18n><p><b i18n-title="m|d@@i" title="msg"></b></p></div>"#),
                vec![
                    tup(
                        &[r#"<ph tag name="START_PARAGRAPH"><ph tag name="START_BOLD_TEXT"></ph name="CLOSE_BOLD_TEXT"></ph name="CLOSE_PARAGRAPH">"#],
                        "",
                        "",
                        "",
                    ),
                    tup(&["msg"], "m", "d", "i"),
                ]
            );
        }

        #[test]
        fn should_extract_from_attributes_in_translatable_blocks() {
            assert_eq!(
                extract(
                    r#"<!-- i18n --><p><b i18n-title="m|d" title="msg"></b></p><!-- /i18n -->"#
                ),
                vec![
                    tup(&["msg"], "m", "d", ""),
                    tup(
                        &[r#"<ph tag name="START_PARAGRAPH"><ph tag name="START_BOLD_TEXT"></ph name="CLOSE_BOLD_TEXT"></ph name="CLOSE_PARAGRAPH">"#],
                        "",
                        "",
                        "",
                    ),
                ]
            );
        }

        #[test]
        fn should_extract_from_attributes_in_translatable_icus() {
            assert_eq!(
                extract(
                    "<!-- i18n -->{count, plural, =0 {<p><b i18n-title=\"m|d@@i\"\n\
                     title=\"msg\"></b></p>}}<!-- /i18n -->"
                ),
                vec![
                    tup(&["msg"], "m", "d", "i"),
                    tup(
                        &[r#"{count, plural, =0 {[<ph tag name="START_PARAGRAPH"><ph tag name="START_BOLD_TEXT"></ph name="CLOSE_BOLD_TEXT"></ph name="CLOSE_PARAGRAPH">]}}"#],
                        "",
                        "",
                        "",
                    ),
                ]
            );
        }

        #[test]
        fn should_extract_from_attributes_in_non_translatable_icus() {
            assert_eq!(
                extract(r#"{count, plural, =0 {<p><b i18n-title="m|d" title="msg"></b></p>}}"#),
                vec![tup(&["msg"], "m", "d", "")]
            );
        }

        #[test]
        fn should_not_create_a_message_for_empty_attributes() {
            assert_eq!(
                extract(r#"<div i18n-title="m|d" title></div>"#),
                Vec::<ExtractedTuple>::new()
            );
        }

        #[test]
        fn should_not_create_a_message_for_placeholder_only_attributes() {
            assert_eq!(
                extract(r#"<div i18n-title="m|d" title="{{ foo }}"></div>"#),
                Vec::<ExtractedTuple>::new()
            );
        }
    }

    mod implicit_elements {
        use super::*;

        #[test]
        fn should_extract_from_implicit_elements() {
            assert_eq!(
                extract_with("<b>bold</b><i>italic</i>", &["b"], &[]),
                vec![tup(&["bold"], "", "", "")]
            );
        }

        #[test]
        fn should_allow_nested_implicit_elements() {
            let result = extract_with("<div>outer<div>inner</div></div>", &["div"], &[]);
            assert_eq!(
                result,
                vec![tup(
                    &[
                        "outer",
                        r#"<ph tag name="START_TAG_DIV">inner</ph name="CLOSE_TAG_DIV">"#
                    ],
                    "",
                    "",
                    "",
                )]
            );
        }
    }

    mod implicit_attributes {
        use super::*;

        #[test]
        fn should_extract_implicit_attributes() {
            assert_eq!(
                extract_with(
                    r#"<b title="bb">bold</b><i title="ii">italic</i>"#,
                    &[],
                    &[("b", &["title"])],
                ),
                vec![tup(&["bb"], "", "", "")]
            );
        }
    }

    mod errors {
        use super::*;

        mod elements {
            use super::*;

            #[test]
            fn should_report_nested_translatable_elements() {
                assert_eq!(
                    extract_errors("<p i18n><b i18n></b></p>", &[]),
                    vec![(
                        "Could not mark an element as translatable inside a translatable section"
                            .to_string(),
                        "<b i18n></b>".to_string(),
                    )]
                );
            }

            #[test]
            fn should_report_translatable_elements_in_implicit_elements() {
                assert_eq!(
                    extract_errors("<p><b i18n></b></p>", &["p"]),
                    vec![(
                        "Could not mark an element as translatable inside a translatable section"
                            .to_string(),
                        "<b i18n></b>".to_string(),
                    )]
                );
            }

            #[test]
            fn should_report_translatable_elements_in_translatable_blocks() {
                assert_eq!(
                    extract_errors("<!-- i18n --><b i18n></b><!-- /i18n -->", &[]),
                    vec![(
                        "Could not mark an element as translatable inside a translatable section"
                            .to_string(),
                        "<b i18n></b>".to_string(),
                    )]
                );
            }
        }

        mod blocks {
            use super::*;

            #[test]
            fn should_report_nested_blocks() {
                assert_eq!(
                    extract_errors(
                        "<!-- i18n --><!-- i18n --><!-- /i18n --><!-- /i18n -->",
                        &[]
                    ),
                    vec![
                        (
                            "Could not start a block inside a translatable section".to_string(),
                            "<!-- i18n -->".to_string(),
                        ),
                        (
                            "Trying to close an unopened block".to_string(),
                            "<!-- /i18n -->".to_string(),
                        ),
                    ]
                );
            }

            #[test]
            fn should_report_unclosed_blocks() {
                assert_eq!(
                    extract_errors("<!-- i18n -->", &[]),
                    vec![("Unclosed block".to_string(), "<!-- i18n -->".to_string())]
                );
            }

            #[test]
            fn should_report_translatable_blocks_in_translatable_elements() {
                assert_eq!(
                    extract_errors("<p i18n><!-- i18n --><!-- /i18n --></p>", &[]),
                    vec![
                        (
                            "Could not start a block inside a translatable section".to_string(),
                            "<!-- i18n -->".to_string(),
                        ),
                        (
                            "Trying to close an unopened block".to_string(),
                            "<!-- /i18n -->".to_string(),
                        ),
                    ]
                );
            }

            #[test]
            fn should_report_translatable_blocks_in_implicit_elements() {
                assert_eq!(
                    extract_errors("<p><!-- i18n --><!-- /i18n --></p>", &["p"]),
                    vec![
                        (
                            "Could not start a block inside a translatable section".to_string(),
                            "<!-- i18n -->".to_string(),
                        ),
                        (
                            "Trying to close an unopened block".to_string(),
                            "<!-- /i18n -->".to_string(),
                        ),
                    ]
                );
            }

            #[test]
            fn should_report_when_start_and_end_of_a_block_are_not_at_the_same_level() {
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

                assert_eq!(
                    extract_errors("<p><!-- i18n --></p><!-- /i18n -->", &[]),
                    vec![
                        (
                            "I18N blocks should not cross element boundaries".to_string(),
                            "<!-- /i18n -->".to_string(),
                        ),
                        ("Unclosed block".to_string(), "<!-- /i18n -->".to_string()),
                    ]
                );
            }
        }
    }
}

mod merger {
    use super::*;

    mod elements {
        use super::*;

        #[test]
        fn should_merge_elements() {
            assert_eq!(fake_translate(r#"<p i18n="m|d">foo</p>"#), "<p>**foo**</p>");
        }

        #[test]
        fn should_merge_nested_elements() {
            assert_eq!(
                fake_translate(r#"<div>before<p i18n="m|d">foo</p><!-- comment --></div>"#),
                "<div>before<p>**foo**</p></div>"
            );
        }

        #[test]
        fn should_merge_empty_messages() {
            let html_src = "<div i18n>some element</div>";
            let html_nodes = parse_html(html_src);
            let messages = extract_messages(&html_nodes, &[], &HashMap::new(), true).messages;

            assert_eq!(messages.len(), 1);
            let mut i18n_msg_map: IndexMap<String, Vec<i18n::Node>> = IndexMap::new();
            i18n_msg_map.insert(digest(&messages[0]), Vec::new());
            let translations = TranslationBundle::new(
                i18n_msg_map,
                None,
                digest,
                None,
                MissingTranslationStrategy::Warning,
                None,
            );

            let output = merge_translations(&html_nodes, &translations, &[], &HashMap::new());
            assert!(output.errors.is_empty());
            assert_eq!(serialize_html_nodes(&output.root_nodes).join(""), "<div></div>");
        }
    }

    mod i18n_comment_blocks {
        use super::*;

        #[test]
        fn should_console_warn_if_we_use_i18n_comments() {
            let _ = extract(r#"<!-- i18n --><p><b i18n-title="m|d" title="msg"></b></p><!-- /i18n -->"#);
        }

        #[test]
        fn should_merge_blocks() {
            let html_src =
                "before<!-- i18n --><p>foo</p><span><i>bar</i></span><!-- /i18n -->after";
            assert_eq!(
                fake_translate(html_src),
                r#"before**[ph tag name="START_PARAGRAPH">foo[/ph name="CLOSE_PARAGRAPH">[ph tag name="START_TAG_SPAN">[ph tag name="START_ITALIC_TEXT">bar[/ph name="CLOSE_ITALIC_TEXT">[/ph name="CLOSE_TAG_SPAN">**after"#
            );
        }

        #[test]
        fn should_merge_nested_blocks() {
            let html_src =
                "<div>before<!-- i18n --><p>foo</p><span><i>bar</i></span><!-- /i18n -->after</div>";
            assert_eq!(
                fake_translate(html_src),
                r#"<div>before**[ph tag name="START_PARAGRAPH">foo[/ph name="CLOSE_PARAGRAPH">[ph tag name="START_TAG_SPAN">[ph tag name="START_ITALIC_TEXT">bar[/ph name="CLOSE_ITALIC_TEXT">[/ph name="CLOSE_TAG_SPAN">**after</div>"#
            );
        }
    }

    mod attributes {
        use super::*;

        #[test]
        fn should_merge_attributes() {
            assert_eq!(
                fake_translate(r#"<p i18n-title="m|d" title="foo"></p>"#),
                r#"<p title="**foo**"></p>"#
            );
        }

        #[test]
        fn should_merge_attributes_with_ids() {
            assert_eq!(
                fake_translate(r#"<p i18n-title="@@id" title="foo"></p>"#),
                r#"<p title="**foo**"></p>"#
            );
        }

        #[test]
        fn should_merge_nested_attributes() {
            assert_eq!(
                fake_translate(r#"<div>{count, plural, =0 {<p i18n-title title="foo"></p>}}</div>"#),
                r#"<div>{count, plural, =0 {<p title="**foo**"></p>}}</div>"#
            );
        }

        #[test]
        fn should_merge_attributes_without_values() {
            assert_eq!(
                fake_translate(r#"<p i18n-title="m|d" title=""></p>"#),
                r#"<p title=""></p>"#
            );
        }

        #[test]
        fn should_merge_empty_attributes() {
            let html_src = r#"<div i18n-title title="some attribute">some element</div>"#;
            let html_nodes = parse_html(html_src);
            let messages = extract_messages(&html_nodes, &[], &HashMap::new(), true).messages;

            assert_eq!(messages.len(), 1);
            let mut i18n_msg_map: IndexMap<String, Vec<i18n::Node>> = IndexMap::new();
            i18n_msg_map.insert(digest(&messages[0]), Vec::new());
            let translations = TranslationBundle::new(
                i18n_msg_map,
                None,
                digest,
                None,
                MissingTranslationStrategy::Warning,
                None,
            );

            let output = merge_translations(&html_nodes, &translations, &[], &HashMap::new());
            assert!(output.errors.is_empty());
            assert_eq!(
                serialize_html_nodes(&output.root_nodes).join(""),
                r#"<div title="">some element</div>"#
            );
        }
    }

    mod no_translations {
        use super::*;

        #[test]
        fn should_remove_i18n_attributes() {
            assert_eq!(fake_no_translate(r#"<p i18n="m|d">foo</p>"#), "<p>foo</p>");
        }

        #[test]
        fn should_remove_i18n_dash_attributes() {
            assert_eq!(
                fake_no_translate(r#"<p i18n-title="m|d" title="foo"></p>"#),
                r#"<p title="foo"></p>"#
            );
        }

        #[test]
        fn should_remove_i18n_comment_blocks() {
            assert_eq!(
                fake_no_translate(
                    "before<!-- i18n --><p>foo</p><span><i>bar</i></span><!-- /i18n -->after"
                ),
                "before<p>foo</p><span><i>bar</i></span>after"
            );
        }

        #[test]
        fn should_remove_nested_i18n_markup() {
            assert_eq!(
                fake_no_translate(
                    r#"<!-- i18n --><span someAttr="ok">foo</span><div>{count, plural, =0 {<p i18n-title title="foo"></p>}}</div><!-- /i18n -->"#
                ),
                r#"<span someAttr="ok">foo</span><div>{count, plural, =0 {<p title="foo"></p>}}</div>"#
            );
        }
    }
}
