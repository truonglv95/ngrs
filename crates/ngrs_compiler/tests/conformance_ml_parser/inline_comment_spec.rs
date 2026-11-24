//! 1:1 Port of `@angular/compiler/test/ml_parser/inline_comment_spec.ts`.

mod inline_comments_in_attributes {
    use ngrs_compiler::ml_parser::ast::{self, Node};
    use ngrs_compiler::ml_parser::lexer::TokenizeOptions;
    use ngrs_compiler::ml_parser::parser::Parser;
    use ngrs_compiler::ml_parser::tags::{TagContentType, TagDefinition};

    struct InlineCommentTestTagDefinition;

    impl TagDefinition for InlineCommentTestTagDefinition {
        fn closed_by_parent(&self) -> bool {
            false
        }
        fn implicit_namespace_prefix(&self) -> Option<&str> {
            None
        }
        fn is_void(&self) -> bool {
            false
        }
        fn ignore_first_lf(&self) -> bool {
            false
        }
        fn can_self_close(&self) -> bool {
            false
        }
        fn prevent_namespace_inheritance(&self) -> bool {
            false
        }
        fn is_closed_by_child(&self, _name: &str) -> bool {
            false
        }
        fn get_content_type(&self, _prefix: Option<&str>) -> TagContentType {
            TagContentType::ParsableData
        }
    }

    static TAG_DEF: InlineCommentTestTagDefinition = InlineCommentTestTagDefinition;

    fn make_parser() -> Parser {
        Parser::new(|_tag_name| &TAG_DEF)
    }

    fn find_element(nodes: &[Node]) -> &ast::Element {
        nodes
            .iter()
            .find_map(|n| match n {
                Node::Element(el) => Some(el),
                _ => None,
            })
            .expect("Expected an html::Element")
    }

    #[test]
    fn should_ignore_single_line_comments_between_attributes() {
        let parser = make_parser();
        let source = "\n      <div \n        // comment 1\n        attr1=\"value1\"\n        // comment 2\n        attr2=\"value2\"\n      ></div>\n    ";
        let result = parser.parse(source, "url", &TokenizeOptions::default());
        assert_eq!(result.errors.len(), 0);
        let element = find_element(&result.root_nodes);
        assert_eq!(element.attrs.len(), 2);
        assert_eq!(element.attrs[0].name, "attr1");
        assert_eq!(element.attrs[1].name, "attr2");
    }

    #[test]
    fn should_ignore_single_line_comments_between_inputs_and_outputs() {
        let parser = make_parser();
        let source = "\n      <div \n        // comment 1\n        [input]=\"value1\"\n        // comment 2\n        (output)=\"handler()\"\n      ></div>\n    ";
        let result = parser.parse(source, "url", &TokenizeOptions::default());
        assert_eq!(result.errors.len(), 0);
        let element = find_element(&result.root_nodes);
        assert_eq!(element.attrs.len(), 2);
        assert_eq!(element.attrs[0].name, "[input]");
        assert_eq!(element.attrs[1].name, "(output)");
    }

    #[test]
    fn should_ignore_single_line_comments_at_the_end_of_tag() {
        let parser = make_parser();
        let source = "<div attr1=\"value1\" // comment \n    ></div>";
        let result = parser.parse(source, "url", &TokenizeOptions::default());
        assert_eq!(result.errors.len(), 0);
        let element = find_element(&result.root_nodes);
        assert_eq!(element.attrs.len(), 1);
        assert_eq!(element.attrs[0].name, "attr1");
    }

    #[test]
    fn should_handle_commented_out_attribute() {
        let parser = make_parser();
        let source = "<div /* attr1=\"value1\" */ attr2=\"value2\"></div>";
        let result = parser.parse(source, "url", &TokenizeOptions::default());
        assert_eq!(result.errors.len(), 0);
        let element = find_element(&result.root_nodes);
        assert_eq!(element.attrs.len(), 1);
        assert_eq!(element.attrs[0].name, "attr2");
    }

    #[test]
    fn should_comment_an_attribute_with_a_double_slash_on_a_new_line() {
        let parser = make_parser();
        let source = "<div\n    // attr1=\"value1\"\n    attr2=\"value2\"></div>";
        let result = parser.parse(source, "url", &TokenizeOptions::default());
        assert_eq!(result.errors.len(), 0);
        let element = find_element(&result.root_nodes);
        assert_eq!(element.attrs.len(), 1);
        assert_eq!(element.attrs[0].name, "attr2");
    }

    #[test]
    fn should_ignore_multi_line_comments_between_attributes() {
        let parser = make_parser();
        let source = "\n      <div \n        /* comment 1 */\n        attr1=\"value1\"\n        /* \n           comment 2 \n           spanning multiple lines\n        */\n        attr2=\"value2\"\n      ></div>\n    ";
        let result = parser.parse(source, "url", &TokenizeOptions::default());
        assert_eq!(result.errors.len(), 0);
        let element = find_element(&result.root_nodes);
        assert_eq!(element.attrs.len(), 2);
        assert_eq!(element.attrs[0].name, "attr1");
        assert_eq!(element.attrs[1].name, "attr2");
    }

    #[test]
    fn should_ignore_multi_line_comments_at_the_end_of_tag() {
        let parser = make_parser();
        let source = "<div attr1=\"value1\" /* comment */ ></div>";
        let result = parser.parse(source, "url", &TokenizeOptions::default());
        assert_eq!(result.errors.len(), 0);
        let element = find_element(&result.root_nodes);
        assert_eq!(element.attrs.len(), 1);
        assert_eq!(element.attrs[0].name, "attr1");
    }

    #[test]
    fn should_handle_star_inside_multi_line_comments() {
        let parser = make_parser();
        let source = "<div attr1=\"value1\" /* comment with * inside */ attr2=\"value2\"></div>";
        let result = parser.parse(source, "url", &TokenizeOptions::default());
        assert_eq!(result.errors.len(), 0);
        let element = find_element(&result.root_nodes);
        assert_eq!(element.attrs.len(), 2);
        assert_eq!(element.attrs[0].name, "attr1");
        assert_eq!(element.attrs[1].name, "attr2");
    }

    #[test]
    fn should_maintain_correct_source_spans_with_comments() {
        let parser = make_parser();
        let source = "<div attr1=\"a\" /* comment */ attr2=\"b\"></div>";
        let result = parser.parse(source, "url", &TokenizeOptions::default());
        assert_eq!(result.errors.len(), 0);
        let element = find_element(&result.root_nodes);
        assert_eq!(element.attrs.len(), 2);

        let attr1 = &element.attrs[0];
        assert_eq!(attr1.name, "attr1");
        assert_eq!(attr1.source_span.start.offset, 5);
        assert_eq!(attr1.source_span.end.offset, 14);

        let attr2 = &element.attrs[1];
        assert_eq!(attr2.name, "attr2");
        assert_eq!(attr2.source_span.start.offset, 29);
        assert_eq!(attr2.source_span.end.offset, 38);
    }
}
