//! Port of `_submodules/angular/packages/compiler/test/i18n/message_bundle_spec.ts`.

use std::collections::HashMap;

use ngrs_compiler::i18n::{
    I18nNodesMap, Message, MessageBundle, Serializer, SerializerLoadResult, serialize_nodes,
};
use ngrs_compiler::ml_parser::html_parser::HtmlParser;

struct TestSerializer;

impl Serializer for TestSerializer {
    fn write(&self, messages: &[Message], _locale: Option<&str>) -> Result<String, String> {
        Ok(messages
            .iter()
            .map(|msg| {
                format!(
                    "{} ({}|{})",
                    serialize_nodes(&msg.nodes).join(","),
                    msg.meaning,
                    msg.description
                )
            })
            .collect::<Vec<_>>()
            .join("//"))
    }

    fn load(&self, _content: &str, _url: &str) -> Result<SerializerLoadResult, String> {
        Ok(SerializerLoadResult {
            locale: None,
            i18n_nodes_by_msg_id: I18nNodesMap::new(),
        })
    }

    fn digest(&self, msg: &Message) -> String {
        if msg.id.is_empty() {
            "default".to_string()
        } else {
            msg.id.clone()
        }
    }
}

fn humanize_messages(catalog: &MessageBundle) -> Vec<String> {
    catalog
        .write(&TestSerializer, None)
        .unwrap()
        .split("//")
        .map(ToString::to_string)
        .collect()
}

mod messages {
    use super::*;

    #[test]
    fn should_extract_the_message_to_the_catalog() {
        let mut messages =
            MessageBundle::new(HtmlParser::new(), Vec::new(), HashMap::new(), None, true);
        messages.update_from_template(r#"<p i18n="m|d">Translate Me</p>"#, "url");
        assert_eq!(humanize_messages(&messages), vec!["Translate Me (m|d)"]);
    }

    #[test]
    fn should_extract_and_dedup_messages() {
        let mut messages =
            MessageBundle::new(HtmlParser::new(), Vec::new(), HashMap::new(), None, true);
        messages.update_from_template(
            r#"<p i18n="m|d@@1">Translate Me</p><p i18n="@@2">Translate Me</p><p i18n="@@2">Translate Me</p>"#,
            "url",
        );
        assert_eq!(
            humanize_messages(&messages),
            vec!["Translate Me (m|d)", "Translate Me (|)"]
        );
    }
}
