//! Port of `_submodules/angular/packages/compiler/test/i18n/translation_bundle_spec.ts`.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use indexmap::IndexMap;
use ngrs_compiler::core::MissingTranslationStrategy;
use ngrs_compiler::i18n::{self, Console, MessagePlaceholder, TranslationBundle};
use ngrs_compiler::ml_parser::ast as html;
use ngrs_compiler::util::{ParseLocation, ParseSourceFile, ParseSourceSpan};

use super::i18n_parser_spec::extract_messages_helper;
use super::integration_common::serialize_html_nodes;

fn default_span() -> ParseSourceSpan {
    let file = Arc::new(ParseSourceFile::new(
        "content".to_string(),
        "url".to_string(),
    ));
    let start_location = ParseLocation::new(Arc::clone(&file), 0, 0, 0);
    let end_location = ParseLocation::new(file, 0, 0, 7);
    ParseSourceSpan::new(start_location, end_location)
}

fn src_node() -> i18n::Node {
    i18n::Node::Text(i18n::Text::new("src", default_span()))
}

fn create_placeholder(text: &str) -> MessagePlaceholder {
    let file = Arc::new(ParseSourceFile::new(
        text.to_string(),
        "file://test".to_string(),
    ));
    let start = ParseLocation::new(Arc::clone(&file), 0, 0, 0);
    let end = ParseLocation::new(file, text.len(), 0, text.len());
    MessagePlaceholder::new(text, ParseSourceSpan::new(start, end))
}

#[test]
fn should_translate_a_plain_text() {
    let mut msg_map = IndexMap::new();
    msg_map.insert(
        "foo".to_string(),
        vec![i18n::Node::Text(i18n::Text::new("bar", default_span()))],
    );
    let tb = TranslationBundle::new(
        msg_map,
        None,
        |_| "foo".to_string(),
        None,
        MissingTranslationStrategy::Warning,
        None,
    );
    let msg = i18n::Message::new(
        vec![src_node()],
        IndexMap::new(),
        IndexMap::new(),
        "m",
        "d",
        "i",
    );
    assert_eq!(serialize_html_nodes(&tb.get(&msg).unwrap()), vec!["bar"]);
}

#[test]
fn should_translate_html_like_plain_text() {
    let mut msg_map = IndexMap::new();
    msg_map.insert(
        "foo".to_string(),
        vec![i18n::Node::Text(i18n::Text::new(
            "<p>bar</p>",
            default_span(),
        ))],
    );
    let tb = TranslationBundle::new(
        msg_map,
        None,
        |_| "foo".to_string(),
        None,
        MissingTranslationStrategy::Warning,
        None,
    );
    let msg = i18n::Message::new(
        vec![src_node()],
        IndexMap::new(),
        IndexMap::new(),
        "m",
        "d",
        "i",
    );
    let nodes = tb.get(&msg).unwrap();
    assert_eq!(nodes.len(), 1);
    let html::Node::Text(text_node) = &nodes[0] else {
        panic!("expected html::Node::Text, got {:?}", nodes[0]);
    };
    assert_eq!(text_node.value, "<p>bar</p>");
}

#[test]
fn should_translate_a_message_with_placeholder() {
    let mut msg_map = IndexMap::new();
    msg_map.insert(
        "foo".to_string(),
        vec![
            i18n::Node::Text(i18n::Text::new("bar", default_span())),
            i18n::Node::Placeholder(i18n::Placeholder::new("", "ph1", default_span())),
        ],
    );
    let mut ph_map = IndexMap::new();
    ph_map.insert("ph1".to_string(), create_placeholder("*phContent*"));
    let tb = TranslationBundle::new(
        msg_map,
        None,
        |_| "foo".to_string(),
        None,
        MissingTranslationStrategy::Warning,
        None,
    );
    let msg = i18n::Message::new(vec![src_node()], ph_map, IndexMap::new(), "m", "d", "i");
    assert_eq!(
        serialize_html_nodes(&tb.get(&msg).unwrap()),
        vec!["bar*phContent*"]
    );
}

#[test]
fn should_translate_a_message_with_placeholder_referencing_messages() {
    let mut msg_map = IndexMap::new();
    msg_map.insert(
        "foo".to_string(),
        vec![
            i18n::Node::Text(i18n::Text::new("--", default_span())),
            i18n::Node::Placeholder(i18n::Placeholder::new("", "ph1", default_span())),
            i18n::Node::Text(i18n::Text::new("++", default_span())),
        ],
    );
    msg_map.insert(
        "ref".to_string(),
        vec![i18n::Node::Text(i18n::Text::new(
            "*refMsg*",
            default_span(),
        ))],
    );
    let ref_msg = i18n::Message::new(
        vec![src_node()],
        IndexMap::new(),
        IndexMap::new(),
        "m",
        "d",
        "i",
    );
    let mut ph_to_msg = IndexMap::new();
    ph_to_msg.insert("ph1".to_string(), ref_msg);
    let msg = i18n::Message::new(vec![src_node()], IndexMap::new(), ph_to_msg, "m", "d", "i");

    let count = AtomicUsize::new(0);
    let digest_fn = move |_: &i18n::Message| {
        if count.fetch_add(1, Ordering::SeqCst) > 0 {
            "ref".to_string()
        } else {
            "foo".to_string()
        }
    };
    let tb = TranslationBundle::new(
        msg_map,
        None,
        digest_fn,
        None,
        MissingTranslationStrategy::Warning,
        None,
    );

    assert_eq!(
        serialize_html_nodes(&tb.get(&msg).unwrap()),
        vec!["--*refMsg*++"]
    );
}

#[test]
fn should_use_the_original_message_or_throw_when_a_translation_is_not_found() {
    let src = "<some-tag>some text{{ some_expression }}</some-tag>{count, plural, =0 {no} few {a <b>few</b>}}";
    let messages = extract_messages_helper(&format!("<div i18n>{src}</div>"), &[], &[], true);

    let tb_ignore = TranslationBundle::new(
        IndexMap::new(),
        None,
        |_| "no matching id".to_string(),
        None,
        MissingTranslationStrategy::Ignore,
        None,
    );
    assert_eq!(
        serialize_html_nodes(&tb_ignore.get(&messages[0]).unwrap()).join(""),
        src
    );

    let tb_warn = TranslationBundle::new(
        IndexMap::new(),
        None,
        |_| "no matching id".to_string(),
        None,
        MissingTranslationStrategy::Warning,
        None,
    );
    assert_eq!(
        serialize_html_nodes(&tb_warn.get(&messages[0]).unwrap()).join(""),
        src
    );

    let tb_err = TranslationBundle::new(
        IndexMap::new(),
        None,
        |_| "no matching id".to_string(),
        None,
        MissingTranslationStrategy::Error,
        None,
    );
    assert!(tb_err.get(&messages[0]).is_err());
}

mod errors_reporting {
    use super::*;

    struct LogConsole {
        log: Mutex<Vec<String>>,
    }

    impl Console for LogConsole {
        fn warn(&self, message: &str) {
            self.log.lock().unwrap().push(message.to_string());
        }
    }

    #[test]
    fn should_report_unknown_placeholders() {
        let mut msg_map = IndexMap::new();
        msg_map.insert(
            "foo".to_string(),
            vec![
                i18n::Node::Text(i18n::Text::new("bar", default_span())),
                i18n::Node::Placeholder(i18n::Placeholder::new("", "ph1", default_span())),
            ],
        );
        let tb = TranslationBundle::new(
            msg_map,
            None,
            |_| "foo".to_string(),
            None,
            MissingTranslationStrategy::Warning,
            None,
        );
        let msg = i18n::Message::new(
            vec![src_node()],
            IndexMap::new(),
            IndexMap::new(),
            "m",
            "d",
            "i",
        );
        let err = tb.get(&msg).unwrap_err();
        assert!(err.contains("Unknown placeholder"), "got: {err}");
    }

    #[test]
    fn should_report_missing_translation() {
        let tb = TranslationBundle::new(
            IndexMap::new(),
            None,
            |_| "foo".to_string(),
            None,
            MissingTranslationStrategy::Error,
            None,
        );
        let msg = i18n::Message::new(
            vec![src_node()],
            IndexMap::new(),
            IndexMap::new(),
            "m",
            "d",
            "i",
        );
        let err = tb.get(&msg).unwrap_err();
        assert!(
            err.contains(r#"Missing translation for message "foo""#),
            "got: {err}"
        );
    }

    #[test]
    fn should_report_missing_translation_with_missing_translation_strategy_warning() {
        let console = Arc::new(LogConsole {
            log: Mutex::new(Vec::new()),
        });
        let tb = TranslationBundle::new(
            IndexMap::new(),
            Some("en".to_string()),
            |_| "foo".to_string(),
            None,
            MissingTranslationStrategy::Warning,
            Some(Arc::clone(&console) as Arc<dyn Console>),
        );
        let msg = i18n::Message::new(
            vec![src_node()],
            IndexMap::new(),
            IndexMap::new(),
            "m",
            "d",
            "i",
        );

        assert!(tb.get(&msg).is_ok());
        let log = console.log.lock().unwrap();
        assert_eq!(log.len(), 1);
        assert!(
            log[0].contains(r#"Missing translation for message "foo" for locale "en""#),
            "got: {}",
            log[0]
        );
    }

    #[test]
    fn should_not_report_missing_translation_with_missing_translation_strategy_ignore() {
        let tb = TranslationBundle::new(
            IndexMap::new(),
            None,
            |_| "foo".to_string(),
            None,
            MissingTranslationStrategy::Ignore,
            None,
        );
        let msg = i18n::Message::new(
            vec![src_node()],
            IndexMap::new(),
            IndexMap::new(),
            "m",
            "d",
            "i",
        );
        assert!(tb.get(&msg).is_ok());
    }

    #[test]
    fn should_report_missing_referenced_message() {
        let mut msg_map = IndexMap::new();
        msg_map.insert(
            "foo".to_string(),
            vec![i18n::Node::Placeholder(i18n::Placeholder::new(
                "",
                "ph1",
                default_span(),
            ))],
        );
        let ref_msg = i18n::Message::new(
            vec![src_node()],
            IndexMap::new(),
            IndexMap::new(),
            "m",
            "d",
            "i",
        );
        let mut ph_to_msg = IndexMap::new();
        ph_to_msg.insert("ph1".to_string(), ref_msg);
        let msg = i18n::Message::new(vec![src_node()], IndexMap::new(), ph_to_msg, "m", "d", "i");

        let count = AtomicUsize::new(0);
        let digest_fn = move |_: &i18n::Message| {
            if count.fetch_add(1, Ordering::SeqCst) > 0 {
                "ref".to_string()
            } else {
                "foo".to_string()
            }
        };
        let tb = TranslationBundle::new(
            msg_map,
            None,
            digest_fn,
            None,
            MissingTranslationStrategy::Error,
            None,
        );
        let err = tb.get(&msg).unwrap_err();
        assert!(
            err.contains(r#"Missing translation for message "ref""#),
            "got: {err}"
        );
    }

    #[test]
    fn should_report_invalid_translated_html() {
        let mut msg_map = IndexMap::new();
        msg_map.insert(
            "foo".to_string(),
            vec![
                i18n::Node::Text(i18n::Text::new("text", default_span())),
                i18n::Node::Placeholder(i18n::Placeholder::new("", "ph1", default_span())),
            ],
        );
        let mut ph_map = IndexMap::new();
        ph_map.insert("ph1".to_string(), create_placeholder("</b>"));
        let tb = TranslationBundle::new(
            msg_map,
            None,
            |_| "foo".to_string(),
            None,
            MissingTranslationStrategy::Warning,
            None,
        );
        let msg = i18n::Message::new(vec![src_node()], ph_map, IndexMap::new(), "m", "d", "i");
        let err = tb.get(&msg).unwrap_err();
        assert!(err.contains(r#"Unexpected closing tag "b""#), "got: {err}");
    }
}
