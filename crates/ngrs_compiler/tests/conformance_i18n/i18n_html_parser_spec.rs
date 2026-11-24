//! Port of `_submodules/angular/packages/compiler/test/i18n/i18n_html_parser_spec.ts`.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use ngrs_compiler::core::MissingTranslationStrategy;
use ngrs_compiler::i18n::{
    I18NHtmlParser, I18nNodesMap, Message, Serializer, SerializerLoadResult,
};
use ngrs_compiler::ml_parser::html_parser::HtmlParser;
use ngrs_compiler::ml_parser::lexer::TokenizeOptions;
use pretty_assertions::assert_eq;

struct CountingSerializer {
    load_calls: Arc<AtomicUsize>,
}

impl Serializer for CountingSerializer {
    fn write(&self, _messages: &[Message], _locale: Option<&str>) -> Result<String, String> {
        Ok(String::new())
    }

    fn load(&self, _content: &str, _url: &str) -> Result<SerializerLoadResult, String> {
        self.load_calls.fetch_add(1, Ordering::SeqCst);
        Ok(SerializerLoadResult {
            locale: None,
            i18n_nodes_by_msg_id: I18nNodesMap::new(),
        })
    }

    fn digest(&self, _message: &Message) -> String {
        "id".to_string()
    }
}

// https://github.com/angular/angular/issues/14322
#[test]
fn should_parse_the_translations_only_once() {
    let load_calls = Arc::new(AtomicUsize::new(0));
    let serializer: Arc<dyn Serializer> = Arc::new(CountingSerializer {
        load_calls: Arc::clone(&load_calls),
    });
    let html_parser = HtmlParser::new();
    let i18n_html_parser = I18NHtmlParser::with_serializer(
        html_parser,
        Some("translations"),
        &serializer,
        MissingTranslationStrategy::Warning,
        None,
    )
    .unwrap();

    assert_eq!(load_calls.load(Ordering::SeqCst), 1);

    let options = TokenizeOptions::default();
    i18n_html_parser.parse("source", "url", &options);
    i18n_html_parser.parse("source", "url", &options);
    assert_eq!(load_calls.load(Ordering::SeqCst), 1);
}
