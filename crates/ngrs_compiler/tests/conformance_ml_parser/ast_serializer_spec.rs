//! 1:1 Port of `@angular/compiler/test/ml_parser/ast_serializer_spec.ts`.

mod node_serializer {
    use ngrs_compiler::ml_parser::html_parser::HtmlParser;
    use ngrs_compiler::ml_parser::lexer::TokenizeOptions;

    use crate::conformance_ml_parser::util::serialize_nodes;

    #[test]
    fn should_support_element() {
        let parser = HtmlParser::new();
        let html = "<p></p>";
        let ast = parser.parse(html, "url", &TokenizeOptions::default());
        assert_eq!(serialize_nodes(&ast.root_nodes), vec![html]);
    }

    #[test]
    fn should_support_attributes() {
        let parser = HtmlParser::new();
        let html = "<p k=\"value\"></p>";
        let ast = parser.parse(html, "url", &TokenizeOptions::default());
        assert_eq!(serialize_nodes(&ast.root_nodes), vec![html]);
    }

    #[test]
    fn should_support_text() {
        let parser = HtmlParser::new();
        let html = "some text";
        let ast = parser.parse(html, "url", &TokenizeOptions::default());
        assert_eq!(serialize_nodes(&ast.root_nodes), vec![html]);
    }

    #[test]
    fn should_support_expansion() {
        let parser = HtmlParser::new();
        let html = "{number, plural, =0 {none} =1 {one} other {many}}";
        let ast = parser.parse(
            html,
            "url",
            &TokenizeOptions {
                tokenize_expansion_forms: Some(true),
                ..Default::default()
            },
        );
        assert_eq!(serialize_nodes(&ast.root_nodes), vec![html]);
    }

    #[test]
    fn should_support_comment() {
        let parser = HtmlParser::new();
        let html = "<!--comment-->";
        let ast = parser.parse(
            html,
            "url",
            &TokenizeOptions {
                tokenize_expansion_forms: Some(true),
                ..Default::default()
            },
        );
        assert_eq!(serialize_nodes(&ast.root_nodes), vec![html]);
    }

    #[test]
    fn should_support_nesting() {
        let parser = HtmlParser::new();
        let html = "<div i18n=\"meaning|desc\">\n        <span>{{ interpolation }}</span>\n        <!--comment-->\n        <p expansion=\"true\">\n          {number, plural, =0 {{sex, select, other {<b>?</b>}}}}\n        </p>\n      </div>";
        let ast = parser.parse(
            html,
            "url",
            &TokenizeOptions {
                tokenize_expansion_forms: Some(true),
                ..Default::default()
            },
        );
        assert_eq!(serialize_nodes(&ast.root_nodes), vec![html]);
    }
}
