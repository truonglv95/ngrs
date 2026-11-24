//! Port of `_submodules/angular/packages/compiler/test/i18n/i18n_ast_spec.ts`.

use ngrs_compiler::i18n::create_i18n_message_factory;
use ngrs_compiler::ml_parser::ast::Node;
use ngrs_compiler::ml_parser::html_parser::HtmlParser;
use ngrs_compiler::ml_parser::lexer::TokenizeOptions;

pub fn parse_html(html: &str) -> Vec<Node> {
    let html_parser = HtmlParser::new();
    let options = TokenizeOptions {
        tokenize_expansion_forms: Some(true),
        ..Default::default()
    };
    let parse_result = html_parser.parse(html, "i18n_ast spec", &options);
    assert!(
        parse_result.errors.is_empty(),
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

mod message_text {
    use super::*;

    #[test]
    fn should_serialize_simple_text() {
        let factory = create_i18n_message_factory(false, true);
        let message =
            factory.create_message(&parse_html("abc\ndef"), Some(""), Some(""), Some(""), None);
        assert_eq!(message.message_string, "abc\ndef");
    }

    #[test]
    fn should_serialize_text_with_interpolations() {
        let factory = create_i18n_message_factory(false, true);
        let message = factory.create_message(
            &parse_html("abc {{ 123 }}{{ 456 }} def"),
            Some(""),
            Some(""),
            Some(""),
            None,
        );
        assert_eq!(
            message.message_string,
            "abc {$INTERPOLATION}{$INTERPOLATION_1} def"
        );
    }

    #[test]
    fn should_serialize_html_elements() {
        let factory = create_i18n_message_factory(false, true);
        let message = factory.create_message(
            &parse_html("abc <span>foo</span><span>bar</span> def"),
            Some(""),
            Some(""),
            Some(""),
            None,
        );
        assert_eq!(
            message.message_string,
            "abc {$START_TAG_SPAN}foo{$CLOSE_TAG_SPAN}{$START_TAG_SPAN}bar{$CLOSE_TAG_SPAN} def"
        );
    }

    #[test]
    fn should_serialize_icu_placeholders() {
        let factory = create_i18n_message_factory(false, true);
        let message = factory.create_message(
            &parse_html("abc {value, select, case1 {value1} case2 {value2} case3 {value3}} def"),
            Some(""),
            Some(""),
            Some(""),
            None,
        );
        assert_eq!(message.message_string, "abc {$ICU} def");
    }

    #[test]
    fn should_serialize_icu_expressions() {
        let factory = create_i18n_message_factory(false, true);
        let message = factory.create_message(
            &parse_html("{value, select, case1 {value1} case2 {value2} case3 {value3}}"),
            Some(""),
            Some(""),
            Some(""),
            None,
        );
        assert_eq!(
            message.message_string,
            "{VAR_SELECT, select, case1 {value1} case2 {value2} case3 {value3}}"
        );
    }

    #[test]
    fn should_serialize_nested_icu_expressions() {
        let factory = create_i18n_message_factory(false, true);
        let message = factory.create_message(
            &parse_html(
                "{gender, select,\n\
                    male {male of age: {age, select, 10 {ten} 20 {twenty} 30 {thirty} other {other}}}\n\
                    female {female}\n\
                    other {other}\n\
                  }",
            ),
            Some(""),
            Some(""),
            Some(""),
            None,
        );
        assert_eq!(
            message.message_string,
            "{VAR_SELECT_1, select, male {male of age: {VAR_SELECT, select, 10 {ten} 20 {twenty} 30 {thirty} other {other}}} female {female} other {other}}"
        );
    }

    #[test]
    fn should_serialize_blocks() {
        let factory = create_i18n_message_factory(false, true);
        let message = factory.create_message(
            &parse_html("abc @if (foo) {foo} @else if (bar) {bar} @else {baz} def"),
            Some(""),
            Some(""),
            Some(""),
            None,
        );
        assert_eq!(
            message.message_string,
            "abc {$START_BLOCK_IF}foo{$CLOSE_BLOCK_IF} {$START_BLOCK_ELSE_IF}bar{$CLOSE_BLOCK_ELSE_IF} {$START_BLOCK_ELSE}baz{$CLOSE_BLOCK_ELSE} def"
        );
    }
}
