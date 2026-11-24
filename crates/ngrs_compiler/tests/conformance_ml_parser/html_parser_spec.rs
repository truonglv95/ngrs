//! 1:1 Port of `@angular/compiler/test/ml_parser/html_parser_spec.ts` (129 tests).
#![allow(unused_imports)]

use ngrs_compiler::ml_parser::ast::{self, Node};
use ngrs_compiler::ml_parser::html_parser::HtmlParser;
use ngrs_compiler::ml_parser::lexer::TokenizeOptions;
use ngrs_compiler::ml_parser::parser::ParseTreeResult;

use crate::conformance_ml_parser::util::{
    humanize_dom_simple, humanize_dom_source_spans, humanize_errors, humanize_nodes,
    HumanParserError, HumanValue, NodeKind,
};

mod htmlparser {
    use super::*;

    mod parse {
        use super::*;

        mod text_nodes {
            use super::*;

            #[test]
            fn should_parse_root_level_text_nodes() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("a", "TestComp", &TokenizeOptions::default())), vec![h![Text, "a", 0, ["a"]]]);
            }

            #[test]
            fn should_parse_text_nodes_inside_regular_elements() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<div>a</div>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "div", 0], h![Text, "a", 1, ["a"]]]);
            }

            #[test]
            fn should_parse_text_nodes_inside_ltng_templategt_elements() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<ng-template>a</ng-template>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "ng-template", 0], h![Text, "a", 1, ["a"]]]);
            }

            #[test]
            fn should_parse_cdata() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<![CDATA[text]]>", "TestComp", &TokenizeOptions::default())), vec![h![Text, "text", 0, ["text"]]]);
            }

            #[test]
            fn should_parse_text_nodes_with_html_entities_5_hex_digits() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<div>&#x1F6C8;</div>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "div", 0], h![Text, "🛈", 1, [""], ["🛈", "&#x1F6C8;"], [""]]]);
            }

            #[test]
            fn should_parse_text_nodes_with_decimal_html_entities_5_digits() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<div>&#128712;</div>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "div", 0], h![Text, "🛈", 1, [""], ["🛈", "&#128712;"], [""]]]);
            }

            #[test]
            fn should_parse_named_html_entities_containing_digits() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<div>&sup1;</div>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "div", 0], h![Text, "¹", 1, [""], ["¹", "&sup1;"], [""]]]);
                assert_eq!(humanize_dom_simple(&parser.parse("<div>&frac12;</div>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "div", 0], h![Text, "½", 1, [""], ["½", "&frac12;"], [""]]]);
            }

            #[test]
            fn should_normalize_line_endings_within_cdata() {
                let parser = HtmlParser::new();
                let parsed = parser.parse("<![CDATA[ line 1 \r\n line 2 ]]>", "TestComp", &TokenizeOptions::default());
                assert_eq!(humanize_dom_simple(&parsed), vec![h![Text, " line 1 \n line 2 ", 0, [" line 1 \n line 2 "]]]);
                assert_eq!(parsed.errors, vec![]);
            }

        }

        mod elements {
            use super::*;

            #[test]
            fn should_parse_root_level_elements() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<div></div>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "div", 0]]);
            }

            #[test]
            fn should_parse_elements_inside_of_regular_elements() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<div><span></span></div>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "div", 0], h![Element, "span", 1]]);
            }

            #[test]
            fn should_parse_elements_inside_ltng_templategt_elements() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<ng-template><span></span></ng-template>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "ng-template", 0], h![Element, "span", 1]]);
            }

            #[test]
            fn should_support_void_elements() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<link rel=\"author license\" href=\"/about\">", "TestComp", &TokenizeOptions::default())), vec![h![Element, "link", 0], h![Attribute, "rel", "author license", ["author license"]], h![Attribute, "href", "/about", ["/about"]]]);
            }

            #[test]
            fn should_indicate_whether_an_element_is_void() {
                let parser = HtmlParser::new();
                let nodes = parser.parse("<input><div></div>", "TestComp", &TokenizeOptions::default()).root_nodes;
                let el0 = match &nodes[0] { Node::Element(el) => el, other => panic!("Expected Element, got {other:?}") };
                let el1 = match &nodes[1] { Node::Element(el) => el, other => panic!("Expected Element, got {other:?}") };
                assert_eq!(el0.name, "input");
                assert!(el0.is_void);
                assert_eq!(el1.name, "div");
                assert!(!el1.is_void);
            }

            #[test]
            fn should_not_error_on_void_elements_from_html5_spec() {
                let parser = HtmlParser::new();
                for html in [
                    "<map><area></map>",
                    "<div><br></div>",
                    "<colgroup><col></colgroup>",
                    "<div><embed></div>",
                    "<div><hr></div>",
                    "<div><img></div>",
                    "<div><input></div>",
                    "<object><param>/<object>",
                    "<audio><source></audio>",
                    "<audio><track></audio>",
                    "<p><wbr></p>",
                ] {
                    assert_eq!(parser.parse(html, "TestComp", &TokenizeOptions::default()).errors, vec![]);
                }
            }

            #[test]
            fn should_close_void_elements_on_text_nodes() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<p>before<br>after</p>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "p", 0], h![Text, "before", 1, ["before"]], h![Element, "br", 1], h![Text, "after", 1, ["after"]]]);
            }

            #[test]
            fn should_support_optional_end_tags() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<div><p>1<p>2</div>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "div", 0], h![Element, "p", 1], h![Text, "1", 2, ["1"]], h![Element, "p", 1], h![Text, "2", 2, ["2"]]]);
            }

            #[test]
            fn should_support_nested_elements() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<ul><li><ul><li></li></ul></li></ul>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "ul", 0], h![Element, "li", 1], h![Element, "ul", 2], h![Element, "li", 3]]);
            }

            #[test]
            fn should_not_wraps_elements_in_a_required_parent() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<div><tr></tr></div>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "div", 0], h![Element, "tr", 1]]);
            }

            #[test]
            fn should_support_explicit_namespace() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<myns:div></myns:div>", "TestComp", &TokenizeOptions::default())), vec![h![Element, ":myns:div", 0]]);
            }

            #[test]
            fn should_support_implicit_namespace() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<svg></svg>", "TestComp", &TokenizeOptions::default())), vec![h![Element, ":svg:svg", 0]]);
            }

            #[test]
            fn should_propagate_the_namespace() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<myns:div><p></p></myns:div>", "TestComp", &TokenizeOptions::default())), vec![h![Element, ":myns:div", 0], h![Element, ":myns:p", 1]]);
            }

            #[test]
            fn should_match_closing_tags_case_sensitive() {
                let parser = HtmlParser::new();
                let errors = parser.parse("<DiV><P></p></dIv>", "TestComp", &TokenizeOptions::default()).errors;
                assert_eq!(errors.len(), 2);
                assert_eq!(humanize_errors(&errors), vec![HumanParserError::Tree(Some("p".to_string()), "Unexpected closing tag \"p\". It may happen when the tag has already been closed by another tag. For more info see https://www.w3.org/TR/html5/syntax.html#closing-elements-that-have-implied-end-tags".to_string(), "0:8".to_string()), HumanParserError::Tree(Some("dIv".to_string()), "Unexpected closing tag \"dIv\". It may happen when the tag has already been closed by another tag. For more info see https://www.w3.org/TR/html5/syntax.html#closing-elements-that-have-implied-end-tags".to_string(), "0:12".to_string())]);
            }

            #[test]
            fn should_support_self_closing_void_elements() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<input />", "TestComp", &TokenizeOptions::default())), vec![h![Element, "input", 0, "#selfClosing"]]);
            }

            #[test]
            fn should_support_self_closing_foreign_elements() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<math />", "TestComp", &TokenizeOptions::default())), vec![h![Element, ":math:math", 0, "#selfClosing"]]);
            }

            #[test]
            fn should_ignore_lf_immediately_after_textarea_pre_and_listing() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<p>\n</p><textarea>\n</textarea><pre>\n\n</pre><listing>\n\n</listing>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "p", 0], h![Text, "\n", 1, ["\n"]], h![Element, "textarea", 0], h![Element, "pre", 0], h![Text, "\n", 1, ["\n"]], h![Element, "listing", 0], h![Text, "\n", 1, ["\n"]]]);
            }

            #[test]
            fn should_normalize_line_endings_in_text() {
                let parser = HtmlParser::new();
                let mut parsed: ParseTreeResult;
                parsed = parser.parse("<title> line 1 \r\n line 2 </title>", "TestComp", &TokenizeOptions::default());
                assert_eq!(humanize_dom_simple(&parsed), vec![h![Element, "title", 0], h![Text, " line 1 \n line 2 ", 1, [" line 1 \n line 2 "]]]);
                assert_eq!(parsed.errors, vec![]);
                parsed = parser.parse("<script> line 1 \r\n line 2 </script>", "TestComp", &TokenizeOptions::default());
                assert_eq!(humanize_dom_simple(&parsed), vec![h![Element, "script", 0], h![Text, " line 1 \n line 2 ", 1, [" line 1 \n line 2 "]]]);
                assert_eq!(parsed.errors, vec![]);
                parsed = parser.parse("<div> line 1 \r\n line 2 </div>", "TestComp", &TokenizeOptions::default());
                assert_eq!(humanize_dom_simple(&parsed), vec![h![Element, "div", 0], h![Text, " line 1 \n line 2 ", 1, [" line 1 \n line 2 "]]]);
                assert_eq!(parsed.errors, vec![]);
                parsed = parser.parse("<span> line 1 \r\n line 2 </span>", "TestComp", &TokenizeOptions::default());
                assert_eq!(humanize_dom_simple(&parsed), vec![h![Element, "span", 0], h![Text, " line 1 \n line 2 ", 1, [" line 1 \n line 2 "]]]);
                assert_eq!(parsed.errors, vec![]);
            }

            #[test]
            fn should_parse_element_with_javascript_keyword_tag_name() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<constructor></constructor>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "constructor", 0]]);
            }

        }

        mod attributes {
            use super::*;

            #[test]
            fn should_parse_attributes_on_regular_elements_case_sensitive() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<div kEy=\"v\" key2=v2></div>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "div", 0], h![Attribute, "kEy", "v", ["v"]], h![Attribute, "key2", "v2", ["v2"]]]);
            }

            #[test]
            fn should_parse_attributes_containing_interpolation() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<div foo=\"1{{message}}2\"></div>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "div", 0], h![Attribute, "foo", "1{{message}}2", ["1"], ["{{", "message", "}}"], ["2"]]]);
            }

            #[test]
            fn should_parse_attributes_containing_unquoted_interpolation() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<div foo={{message}}></div>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "div", 0], h![Attribute, "foo", "{{message}}", [""], ["{{", "message", "}}"], [""]]]);
            }

            #[test]
            fn should_parse_bound_inputs_with_expressions_containing_newlines() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<app-component\n                        [attr]=\"[\n                        {text: 'some text',url:'//www.google.com'},\n                        {text:'other text',url:'//www.google.com'}]\"></app-component>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "app-component", 0], h![Attribute, "[attr]", "[\n                        {text: 'some text',url:'//www.google.com'},\n                        {text:'other text',url:'//www.google.com'}]", ["[\n                        {text: 'some text',url:'//www.google.com'},\n                        {text:'other text',url:'//www.google.com'}]"]]]);
            }

            #[test]
            fn should_parse_attributes_containing_encoded_entities() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<div foo=\"&amp;\"></div>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "div", 0], h![Attribute, "foo", "&", [""], ["&", "&amp;"], [""]]]);
            }

            #[test]
            fn should_parse_attributes_containing_encoded_entities_5_hex_digits() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<div foo=\"&#x1F6C8;\"></div>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "div", 0], h![Attribute, "foo", "🛈", [""], ["🛈", "&#x1F6C8;"], [""]]]);
            }

            #[test]
            fn should_parse_attributes_containing_encoded_decimal_entities_5_digits() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<div foo=\"&#128712;\"></div>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "div", 0], h![Attribute, "foo", "🛈", [""], ["🛈", "&#128712;"], [""]]]);
            }

            #[test]
            fn should_decode_html_entities_in_interpolated_attributes() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_source_spans(&parser.parse("<div foo=\"{{&amp;}}\"></div>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "div", 0, "<div foo=\"{{&amp;}}\"></div>", "<div foo=\"{{&amp;}}\">", "</div>"], h![Attribute, "foo", "{{&}}", [""], ["{{", "&amp;", "}}"], [""], "foo=\"{{&amp;}}\""]]);
            }

            #[test]
            fn should_avoid_walking_the_prototype_when_looking_up_entity_names() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<p>{{ &constructor; }}</p>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "p", 0], h![Text, "{{ &constructor; }}", 1, [""], ["{{", " &constructor; ", "}}"], [""]]]);
            }

            #[test]
            fn should_normalize_line_endings_within_attribute_values() {
                let parser = HtmlParser::new();
                let result = parser.parse("<div key=\"  \r\n line 1 \r\n   line 2  \"></div>", "TestComp", &TokenizeOptions::default());
                assert_eq!(humanize_dom_simple(&result), vec![h![Element, "div", 0], h![Attribute, "key", "  \n line 1 \n   line 2  ", ["  \n line 1 \n   line 2  "]]]);
                assert_eq!(result.errors, vec![]);
            }

            #[test]
            fn should_parse_attributes_without_values() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<div k></div>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "div", 0], h![Attribute, "k", ""]]);
            }

            #[test]
            fn should_parse_attributes_on_svg_elements_case_sensitive() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<svg viewBox=\"0\"></svg>", "TestComp", &TokenizeOptions::default())), vec![h![Element, ":svg:svg", 0], h![Attribute, "viewBox", "0", ["0"]]]);
            }

            #[test]
            fn should_parse_attributes_on_ltng_templategt_elements() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<ng-template k=\"v\"></ng-template>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "ng-template", 0], h![Attribute, "k", "v", ["v"]]]);
            }

            #[test]
            fn should_support_namespace() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<svg:use xlink:href=\"Port\" />", "TestComp", &TokenizeOptions::default())), vec![h![Element, ":svg:use", 0, "#selfClosing"], h![Attribute, ":xlink:href", "Port", ["Port"]]]);
            }

            #[test]
            fn should_report_an_error_for_attributes_starting_with_a_colon() {
                let parser = HtmlParser::new();
                let parsed_destruct = parser.parse("<div :onclick=\"alert(1)\" :[onclick]=\"alert(1)\" :href=\"javascript:alert(1)\"></div>", "TestComp", &TokenizeOptions::default());
                let errors = parsed_destruct.errors;
                assert_eq!(humanize_errors(&errors), vec![HumanParserError::Tree(Some(":onclick".to_string()), "Invalid attribute name ':onclick'. Attribute names cannot start with a colon.".to_string(), "0:5".to_string()), HumanParserError::Tree(Some(":[onclick]".to_string()), "Invalid attribute name ':[onclick]'. Attribute names cannot start with a colon.".to_string(), "0:25".to_string()), HumanParserError::Tree(Some(":href".to_string()), "Invalid attribute name ':href'. Attribute names cannot start with a colon.".to_string(), "0:47".to_string())]);
            }

            #[test]
            fn should_support_a_prematurely_terminated_interpolation_in_attribute() {
                let parser = HtmlParser::new();
                let parsed_destruct = parser.parse("<div p=\"{{ abc\"><span></span>", "TestComp", &TokenizeOptions::default());
                let errors = parsed_destruct.errors;
                let root_nodes = parsed_destruct.root_nodes;
                assert_eq!(humanize_nodes(&root_nodes, true), vec![h![Element, "div", 0, "<div p=\"{{ abc\">", "<div p=\"{{ abc\">", null], h![Attribute, "p", "{{ abc", [""], ["{{", " abc"], [""], "p=\"{{ abc\""], h![Element, "span", 1, "<span></span>", "<span>", "</span>"]]);
                assert_eq!(humanize_errors(&errors), Vec::<HumanParserError>::new());
            }

            mod animate_instructions {
                use super::*;

                #[test]
                fn should_parse_animate_enter_as_a_static_attribute() {
                    let parser = HtmlParser::new();
                    assert_eq!(humanize_dom_simple(&parser.parse("<div animate.enter=\"foo\"></div>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "div", 0], h![Attribute, "animate.enter", "foo", ["foo"]]]);
                }

                #[test]
                fn should_parse_animate_leave_as_a_static_attribute() {
                    let parser = HtmlParser::new();
                    assert_eq!(humanize_dom_simple(&parser.parse("<div animate.leave=\"bar\"></div>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "div", 0], h![Attribute, "animate.leave", "bar", ["bar"]]]);
                }

                #[test]
                fn should_not_parse_any_other_animate_prefix_binding_as_animate_leave() {
                    let parser = HtmlParser::new();
                    assert_eq!(humanize_dom_simple(&parser.parse("<div animateAbc=\"bar\"></div>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "div", 0], h![Attribute, "animateAbc", "bar", ["bar"]]]);
                }

                #[test]
                fn should_parse_both_animate_enter_and_animate_leave_as_static_attributes() {
                    let parser = HtmlParser::new();
                    assert_eq!(humanize_dom_simple(&parser.parse("<div animate.enter=\"foo\" animate.leave=\"bar\"></div>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "div", 0], h![Attribute, "animate.enter", "foo", ["foo"]], h![Attribute, "animate.leave", "bar", ["bar"]]]);
                }

                #[test]
                fn should_parse_animate_enter_as_a_property_binding() {
                    let parser = HtmlParser::new();
                    assert_eq!(humanize_dom_simple(&parser.parse("<div [animate.enter]=\"'foo'\"></div>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "div", 0], h![Attribute, "[animate.enter]", "'foo'", ["'foo'"]]]);
                }

                #[test]
                fn should_parse_animate_leave_as_a_property_binding_with_a_string_array() {
                    let parser = HtmlParser::new();
                    assert_eq!(humanize_dom_simple(&parser.parse("<div [animate.leave]=\"['bar', 'baz']\"></div>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "div", 0], h![Attribute, "[animate.leave]", "['bar', 'baz']", ["['bar', 'baz']"]]]);
                }

                #[test]
                fn should_parse_animate_enter_as_an_event_binding() {
                    let parser = HtmlParser::new();
                    assert_eq!(humanize_dom_simple(&parser.parse("<div (animate.enter)=\"onAnimation($event)\"></div>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "div", 0], h![Attribute, "(animate.enter)", "onAnimation($event)", ["onAnimation($event)"]]]);
                }

                #[test]
                fn should_parse_animate_leave_as_an_event_binding() {
                    let parser = HtmlParser::new();
                    assert_eq!(humanize_dom_simple(&parser.parse("<div (animate.leave)=\"onAnimation($event)\"></div>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "div", 0], h![Attribute, "(animate.leave)", "onAnimation($event)", ["onAnimation($event)"]]]);
                }

                #[test]
                fn should_not_parse_other_animate_prefixes_as_animate_leave() {
                    let parser = HtmlParser::new();
                    assert_eq!(humanize_dom_simple(&parser.parse("<div (animateXYZ)=\"onAnimation()\"></div>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "div", 0], h![Attribute, "(animateXYZ)", "onAnimation()", ["onAnimation()"]]]);
                }

                #[test]
                fn should_parse_a_combination_of_animate_property_and_event_bindings() {
                    let parser = HtmlParser::new();
                    assert_eq!(humanize_dom_simple(&parser.parse("<div [animate.enter]=\"'foo'\" (animate.leave)=\"onAnimation($event)\"></div>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "div", 0], h![Attribute, "[animate.enter]", "'foo'", ["'foo'"]], h![Attribute, "(animate.leave)", "onAnimation($event)", ["onAnimation($event)"]]]);
                }

            }

            #[test]
            fn should_parse_square_bracketed_attributes_more_permissively() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<foo [class.text-primary/80]=\"expr\" [class.data-active:text-green-300/80]=\"expr2\" [class.data-[size='large']:p-8] = \"expr3\" some-attr/>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "foo", 0, "#selfClosing"], h![Attribute, "[class.text-primary/80]", "expr", ["expr"]], h![Attribute, "[class.data-active:text-green-300/80]", "expr2", ["expr2"]], h![Attribute, "[class.data-[size='large']:p-8]", "expr3", ["expr3"]], h![Attribute, "some-attr", ""]]);
            }

        }

        mod comments {
            use super::*;

            #[test]
            fn should_preserve_comments() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<!-- comment --><div></div>", "TestComp", &TokenizeOptions::default())), vec![h![Comment, "comment", 0], h![Element, "div", 0]]);
            }

            #[test]
            fn should_normalize_line_endings_within_comments() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<!-- line 1 \r\n line 2 -->", "TestComp", &TokenizeOptions::default())), vec![h![Comment, "line 1 \n line 2", 0]]);
            }

        }

        mod expansion_forms {
            use super::*;

            #[test]
            fn should_parse_out_expansion_forms_with_multiple_cases() {
                let parser = HtmlParser::new();
                let parsed = parser.parse("<div>before{messages.length, plural, =0 {You have <b>no</b> messages} =1 {One {{message}}}}after</div>", "TestComp", &TokenizeOptions { tokenize_expansion_forms: Some(true), ..Default::default() });
                assert_eq!(humanize_dom_simple(&parsed), vec![h![Element, "div", 0], h![Text, "before", 1, ["before"]], h![Expansion, "messages.length", "plural", 1], h![ExpansionCase, "=0", 2], h![ExpansionCase, "=1", 2], h![Text, "after", 1, ["after"]]]);
                let cases = match &parsed.root_nodes[0] { Node::Element(el) => match &el.children[1] { Node::Expansion(exp) => &exp.cases, other => panic!("Expected Expansion, got {other:?}") }, other => panic!("Expected Element, got {other:?}") };
                assert_eq!(humanize_dom_simple(&ParseTreeResult::new(cases[0].expression.clone(), vec![])), vec![h![Text, "You have ", 0, ["You have "]], h![Element, "b", 0], h![Text, "no", 1, ["no"]], h![Text, " messages", 0, [" messages"]]]);
                assert_eq!(humanize_dom_simple(&ParseTreeResult::new(cases[1].expression.clone(), vec![])), vec![h![Text, "One {{message}}", 0, ["One "], ["{{", "message", "}}"], [""]]]);
            }

            #[test]
            fn should_normalize_line_endings_in_expansion_forms_in_inline_templates_if_i18nnormalizelineendingsinicus_is_true() {
                let parser = HtmlParser::new();
                let parsed = parser.parse("<div>\r\n  {\r\n    messages.length,\r\n    plural,\r\n    =0 {You have \r\nno\r\n messages}\r\n    =1 {One {{message}}}}\r\n</div>", "TestComp", &TokenizeOptions { tokenize_expansion_forms: Some(true), escaped_string: Some(true), i18n_normalize_line_endings_in_icus: Some(true), ..Default::default() });
                assert_eq!(humanize_dom_simple(&parsed), vec![h![Element, "div", 0], h![Text, "\n  ", 1, ["\n  "]], h![Expansion, "\n    messages.length", "plural", 1], h![ExpansionCase, "=0", 2], h![ExpansionCase, "=1", 2], h![Text, "\n", 1, ["\n"]]]);
                let cases = match &parsed.root_nodes[0] { Node::Element(el) => match &el.children[1] { Node::Expansion(exp) => &exp.cases, other => panic!("Expected Expansion, got {other:?}") }, other => panic!("Expected Element, got {other:?}") };
                assert_eq!(humanize_dom_simple(&ParseTreeResult::new(cases[0].expression.clone(), vec![])), vec![h![Text, "You have \nno\n messages", 0, ["You have \nno\n messages"]]]);
                assert_eq!(humanize_dom_simple(&ParseTreeResult::new(cases[1].expression.clone(), vec![])), vec![h![Text, "One {{message}}", 0, ["One "], ["{{", "message", "}}"], [""]]]);
                assert_eq!(parsed.errors, vec![]);
            }

            #[test]
            fn should_not_normalize_line_endings_in_icu_expressions_in_external_templates_when_i18nnormalizelineendingsinicus_is_not_set() {
                let parser = HtmlParser::new();
                let parsed = parser.parse("<div>\r\n  {\r\n    messages.length,\r\n    plural,\r\n    =0 {You have \r\nno\r\n messages}\r\n    =1 {One {{message}}}}\r\n</div>", "TestComp", &TokenizeOptions { tokenize_expansion_forms: Some(true), escaped_string: Some(true), ..Default::default() });
                assert_eq!(humanize_dom_simple(&parsed), vec![h![Element, "div", 0], h![Text, "\n  ", 1, ["\n  "]], h![Expansion, "\r\n    messages.length", "plural", 1], h![ExpansionCase, "=0", 2], h![ExpansionCase, "=1", 2], h![Text, "\n", 1, ["\n"]]]);
                let cases = match &parsed.root_nodes[0] { Node::Element(el) => match &el.children[1] { Node::Expansion(exp) => &exp.cases, other => panic!("Expected Expansion, got {other:?}") }, other => panic!("Expected Element, got {other:?}") };
                assert_eq!(humanize_dom_simple(&ParseTreeResult::new(cases[0].expression.clone(), vec![])), vec![h![Text, "You have \nno\n messages", 0, ["You have \nno\n messages"]]]);
                assert_eq!(humanize_dom_simple(&ParseTreeResult::new(cases[1].expression.clone(), vec![])), vec![h![Text, "One {{message}}", 0, ["One "], ["{{", "message", "}}"], [""]]]);
                assert_eq!(parsed.errors, vec![]);
            }

            #[test]
            fn should_normalize_line_endings_in_expansion_forms_in_external_templates_if_i18nnormalizelineendingsinicus_is_true() {
                let parser = HtmlParser::new();
                let parsed = parser.parse("<div>\r\n  {\r\n    messages.length,\r\n    plural,\r\n    =0 {You have \r\nno\r\n messages}\r\n    =1 {One {{message}}}}\r\n</div>", "TestComp", &TokenizeOptions { tokenize_expansion_forms: Some(true), escaped_string: Some(false), i18n_normalize_line_endings_in_icus: Some(true), ..Default::default() });
                assert_eq!(humanize_dom_simple(&parsed), vec![h![Element, "div", 0], h![Text, "\n  ", 1, ["\n  "]], h![Expansion, "\n    messages.length", "plural", 1], h![ExpansionCase, "=0", 2], h![ExpansionCase, "=1", 2], h![Text, "\n", 1, ["\n"]]]);
                let cases = match &parsed.root_nodes[0] { Node::Element(el) => match &el.children[1] { Node::Expansion(exp) => &exp.cases, other => panic!("Expected Expansion, got {other:?}") }, other => panic!("Expected Element, got {other:?}") };
                assert_eq!(humanize_dom_simple(&ParseTreeResult::new(cases[0].expression.clone(), vec![])), vec![h![Text, "You have \nno\n messages", 0, ["You have \nno\n messages"]]]);
                assert_eq!(humanize_dom_simple(&ParseTreeResult::new(cases[1].expression.clone(), vec![])), vec![h![Text, "One {{message}}", 0, ["One "], ["{{", "message", "}}"], [""]]]);
                assert_eq!(parsed.errors, vec![]);
            }

            #[test]
            fn should_not_normalize_line_endings_in_icu_expressions_in_external_templates_when_i18nnormalizelineendingsinicus_is_not_set_escapedstring_false() {
                let parser = HtmlParser::new();
                let parsed = parser.parse("<div>\r\n  {\r\n    messages.length,\r\n    plural,\r\n    =0 {You have \r\nno\r\n messages}\r\n    =1 {One {{message}}}}\r\n</div>", "TestComp", &TokenizeOptions { tokenize_expansion_forms: Some(true), escaped_string: Some(false), ..Default::default() });
                assert_eq!(humanize_dom_simple(&parsed), vec![h![Element, "div", 0], h![Text, "\n  ", 1, ["\n  "]], h![Expansion, "\r\n    messages.length", "plural", 1], h![ExpansionCase, "=0", 2], h![ExpansionCase, "=1", 2], h![Text, "\n", 1, ["\n"]]]);
                let cases = match &parsed.root_nodes[0] { Node::Element(el) => match &el.children[1] { Node::Expansion(exp) => &exp.cases, other => panic!("Expected Expansion, got {other:?}") }, other => panic!("Expected Element, got {other:?}") };
                assert_eq!(humanize_dom_simple(&ParseTreeResult::new(cases[0].expression.clone(), vec![])), vec![h![Text, "You have \nno\n messages", 0, ["You have \nno\n messages"]]]);
                assert_eq!(humanize_dom_simple(&ParseTreeResult::new(cases[1].expression.clone(), vec![])), vec![h![Text, "One {{message}}", 0, ["One "], ["{{", "message", "}}"], [""]]]);
                assert_eq!(parsed.errors, vec![]);
            }

            #[test]
            fn should_parse_out_expansion_forms() {
                let parser = HtmlParser::new();
                let parsed = parser.parse("<div><span>{a, plural, =0 {b}}</span></div>", "TestComp", &TokenizeOptions { tokenize_expansion_forms: Some(true), ..Default::default() });
                assert_eq!(humanize_dom_simple(&parsed), vec![h![Element, "div", 0], h![Element, "span", 1], h![Expansion, "a", "plural", 2], h![ExpansionCase, "=0", 3]]);
            }

            #[test]
            fn should_parse_out_nested_expansion_forms() {
                let parser = HtmlParser::new();
                let parsed = parser.parse("{messages.length, plural, =0 { {p.gender, select, male {m}} }}", "TestComp", &TokenizeOptions { tokenize_expansion_forms: Some(true), ..Default::default() });
                assert_eq!(humanize_dom_simple(&parsed), vec![h![Expansion, "messages.length", "plural", 0], h![ExpansionCase, "=0", 1]]);
                let first_case = match &parsed.root_nodes[0] { Node::Expansion(exp) => &exp.cases[0], other => panic!("Expected Expansion, got {other:?}") };
                assert_eq!(humanize_dom_simple(&ParseTreeResult::new(first_case.expression.clone(), vec![])), vec![h![Expansion, "p.gender", "select", 0], h![ExpansionCase, "male", 1], h![Text, " ", 0, [" "]]]);
            }

            #[test]
            fn should_normalize_line_endings_in_nested_expansion_forms_for_inline_templates_when_i18nnormalizelineendingsinicus_is_true() {
                let parser = HtmlParser::new();
                let parsed = parser.parse("{\r\n  messages.length, plural,\r\n  =0 { zero \r\n       {\r\n         p.gender, select,\r\n         male {m}\r\n       }\r\n     }\r\n}", "TestComp", &TokenizeOptions { tokenize_expansion_forms: Some(true), escaped_string: Some(true), i18n_normalize_line_endings_in_icus: Some(true), ..Default::default() });
                assert_eq!(humanize_dom_simple(&parsed), vec![h![Expansion, "\n  messages.length", "plural", 0], h![ExpansionCase, "=0", 1]]);
                let expansion = match &parsed.root_nodes[0] { Node::Expansion(exp) => exp, other => panic!("Expected Expansion, got {other:?}") };
                assert_eq!(humanize_dom_simple(&ParseTreeResult::new(expansion.cases[0].expression.clone(), vec![])), vec![h![Text, "zero \n       ", 0, ["zero \n       "]], h![Expansion, "\n         p.gender", "select", 0], h![ExpansionCase, "male", 1], h![Text, "\n     ", 0, ["\n     "]]]);
                assert_eq!(parsed.errors, vec![]);
            }

            #[test]
            fn should_not_normalize_line_endings_in_nested_expansion_forms_for_inline_templates_when_i18nnormalizelineendingsinicus_is_not_defined() {
                let parser = HtmlParser::new();
                let parsed = parser.parse("{\r\n  messages.length, plural,\r\n  =0 { zero \r\n       {\r\n         p.gender, select,\r\n         male {m}\r\n       }\r\n     }\r\n}", "TestComp", &TokenizeOptions { tokenize_expansion_forms: Some(true), escaped_string: Some(true), ..Default::default() });
                assert_eq!(humanize_dom_simple(&parsed), vec![h![Expansion, "\r\n  messages.length", "plural", 0], h![ExpansionCase, "=0", 1]]);
                let expansion = match &parsed.root_nodes[0] { Node::Expansion(exp) => exp, other => panic!("Expected Expansion, got {other:?}") };
                assert_eq!(humanize_dom_simple(&ParseTreeResult::new(expansion.cases[0].expression.clone(), vec![])), vec![h![Text, "zero \n       ", 0, ["zero \n       "]], h![Expansion, "\r\n         p.gender", "select", 0], h![ExpansionCase, "male", 1], h![Text, "\n     ", 0, ["\n     "]]]);
                assert_eq!(parsed.errors, vec![]);
            }

            #[test]
            fn should_not_normalize_line_endings_in_nested_expansion_forms_for_external_templates_when_i18nnormalizelineendingsinicus_is_not_set() {
                let parser = HtmlParser::new();
                let parsed = parser.parse("{\r\n  messages.length, plural,\r\n  =0 { zero \r\n       {\r\n         p.gender, select,\r\n         male {m}\r\n       }\r\n     }\r\n}", "TestComp", &TokenizeOptions { tokenize_expansion_forms: Some(true), ..Default::default() });
                assert_eq!(humanize_dom_simple(&parsed), vec![h![Expansion, "\r\n  messages.length", "plural", 0], h![ExpansionCase, "=0", 1]]);
                let expansion = match &parsed.root_nodes[0] { Node::Expansion(exp) => exp, other => panic!("Expected Expansion, got {other:?}") };
                assert_eq!(humanize_dom_simple(&ParseTreeResult::new(expansion.cases[0].expression.clone(), vec![])), vec![h![Text, "zero \n       ", 0, ["zero \n       "]], h![Expansion, "\r\n         p.gender", "select", 0], h![ExpansionCase, "male", 1], h![Text, "\n     ", 0, ["\n     "]]]);
                assert_eq!(parsed.errors, vec![]);
            }

            #[test]
            fn should_error_when_expansion_form_is_not_closed() {
                let parser = HtmlParser::new();
                let p = parser.parse("{messages.length, plural, =0 {one}", "TestComp", &TokenizeOptions { tokenize_expansion_forms: Some(true), ..Default::default() });
                assert_eq!(humanize_errors(&p.errors), vec![HumanParserError::Tree(None, "Invalid ICU message. Missing '}'.".to_string(), "0:34".to_string())]);
            }

            #[test]
            fn should_support_icu_expressions_with_cases_that_contain_numbers() {
                let parser = HtmlParser::new();
                let p = parser.parse("{sex, select, male {m} female {f} 0 {other}}", "TestComp", &TokenizeOptions { tokenize_expansion_forms: Some(true), ..Default::default() });
                assert_eq!(p.errors.len(), 0);
            }

            #[test]
            fn should_support_icu_expressions_with_cases_that_contain_any_character_except() {
                let parser = HtmlParser::new();
                let p = parser.parse("{a, select, b {foo} % bar {% bar}}", "TestComp", &TokenizeOptions { tokenize_expansion_forms: Some(true), ..Default::default() });
                assert_eq!(p.errors.len(), 0);
            }

            #[test]
            fn should_error_when_expansion_case_is_not_properly_closed() {
                let parser = HtmlParser::new();
                let p = parser.parse("{a, select, b {foo} % { bar {% bar}}", "TestComp", &TokenizeOptions { tokenize_expansion_forms: Some(true), ..Default::default() });
                assert_eq!(humanize_errors(&p.errors), vec![HumanParserError::Lexer("Unexpected character \"EOF\" (Do you have an unescaped \"{\" in your template? Use \"{{ '{' }}\") to escape it.)".to_string(), "0:36".to_string()), HumanParserError::Tree(None, "Invalid ICU message. Missing '}'.".to_string(), "0:22".to_string())]);
            }

            #[test]
            fn should_error_when_expansion_case_is_not_closed() {
                let parser = HtmlParser::new();
                let p = parser.parse("{messages.length, plural, =0 {one", "TestComp", &TokenizeOptions { tokenize_expansion_forms: Some(true), ..Default::default() });
                assert_eq!(humanize_errors(&p.errors), vec![HumanParserError::Tree(None, "Invalid ICU message. Missing '}'.".to_string(), "0:29".to_string())]);
            }

            #[test]
            fn should_error_when_invalid_html_in_the_case() {
                let parser = HtmlParser::new();
                let p = parser.parse("{messages.length, plural, =0 {<b/>}", "TestComp", &TokenizeOptions { tokenize_expansion_forms: Some(true), ..Default::default() });
                assert_eq!(humanize_errors(&p.errors), vec![HumanParserError::Tree(Some("b".to_string()), "Only void, custom and foreign elements can be self closed \"b\"".to_string(), "0:30".to_string())]);
            }

        }

        mod blocks {
            use super::*;

            #[test]
            fn should_parse_a_block() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("@defer (a b; c d){hello}", "TestComp", &TokenizeOptions::default())), vec![h![Block, "defer", 0], h![BlockParameter, "a b"], h![BlockParameter, "c d"], h![Text, "hello", 1, ["hello"]]]);
            }

            #[test]
            fn should_parse_a_block_with_an_html_element() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("@defer {<my-cmp/>}", "TestComp", &TokenizeOptions::default())), vec![h![Block, "defer", 0], h![Element, "my-cmp", 1, "#selfClosing"]]);
            }

            #[test]
            fn should_parse_a_block_containing_mixed_plain_text_and_html() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("@switch (expr) {@case (1) {hello<my-cmp/>there}@case (two) {<p>Two...</p>}@case (isThree(3)) {T<strong>htr<i>e</i>e</strong>!}}", "TestComp", &TokenizeOptions::default())), vec![h![Block, "switch", 0], h![BlockParameter, "expr"], h![Block, "case", 1], h![BlockParameter, "1"], h![Text, "hello", 2, ["hello"]], h![Element, "my-cmp", 2, "#selfClosing"], h![Text, "there", 2, ["there"]], h![Block, "case", 1], h![BlockParameter, "two"], h![Element, "p", 2], h![Text, "Two...", 3, ["Two..."]], h![Block, "case", 1], h![BlockParameter, "isThree(3)"], h![Text, "T", 2, ["T"]], h![Element, "strong", 2], h![Text, "htr", 3, ["htr"]], h![Element, "i", 3], h![Text, "e", 4, ["e"]], h![Text, "e", 3, ["e"]], h![Text, "!", 2, ["!"]]]);
            }

            #[test]
            fn should_parse_nested_blocks() {
                let parser = HtmlParser::new();
                let markup = "<root-sibling-one/>@if (root) {<outer-child-one/><outer-child-two>@if (childParam === 1) {@if (innerChild1 === foo) {<inner-child-one/>@switch (grandChild) {@case (innerGrandChild) {<inner-grand-child-one/>}@case (innerGrandChild) {<inner-grand-child-two/>}}}@if (innerChild) {<inner-child-two/>}}</outer-child-two>@for (outerChild1; outerChild2) {<outer-child-three/>}} <root-sibling-two/>";
                assert_eq!(humanize_dom_simple(&parser.parse(markup, "TestComp", &TokenizeOptions::default())), vec![h![Element, "root-sibling-one", 0, "#selfClosing"], h![Block, "if", 0], h![BlockParameter, "root"], h![Element, "outer-child-one", 1, "#selfClosing"], h![Element, "outer-child-two", 1], h![Block, "if", 2], h![BlockParameter, "childParam === 1"], h![Block, "if", 3], h![BlockParameter, "innerChild1 === foo"], h![Element, "inner-child-one", 4, "#selfClosing"], h![Block, "switch", 4], h![BlockParameter, "grandChild"], h![Block, "case", 5], h![BlockParameter, "innerGrandChild"], h![Element, "inner-grand-child-one", 6, "#selfClosing"], h![Block, "case", 5], h![BlockParameter, "innerGrandChild"], h![Element, "inner-grand-child-two", 6, "#selfClosing"], h![Block, "if", 3], h![BlockParameter, "innerChild"], h![Element, "inner-child-two", 4, "#selfClosing"], h![Block, "for", 1], h![BlockParameter, "outerChild1"], h![BlockParameter, "outerChild2"], h![Element, "outer-child-three", 2, "#selfClosing"], h![Text, " ", 0, [" "]], h![Element, "root-sibling-two", 0, "#selfClosing"]]);
            }

            #[test]
            fn should_infer_namespace_through_block_boundary() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<svg>@if (cond) {<circle/>}</svg>", "TestComp", &TokenizeOptions::default())), vec![h![Element, ":svg:svg", 0], h![Block, "if", 1], h![BlockParameter, "cond"], h![Element, ":svg:circle", 2, "#selfClosing"]]);
            }

            #[test]
            fn should_parse_an_empty_block() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("@defer{}", "TestComp", &TokenizeOptions::default())), vec![h![Block, "defer", 0]]);
            }

            #[test]
            fn should_parse_a_block_with_void_elements() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("@defer {<br>}", "TestComp", &TokenizeOptions::default())), vec![h![Block, "defer", 0], h![Element, "br", 1]]);
            }

            #[test]
            fn should_parse_consecutive_at_case_statements() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("@switch (expr) {@case ('foo') @case ('bar') { <input> }}", "TestComp", &TokenizeOptions::default())), vec![h![Block, "switch", 0], h![BlockParameter, "expr"], h![Block, "case", 1], h![BlockParameter, "'foo'"], h![Block, "case", 1], h![BlockParameter, "'bar'"], h![Text, " ", 2, [" "]], h![Element, "input", 2], h![Text, " ", 2, [" "]]]);
            }

            #[test]
            fn should_parse_empty_cases_in_a_switch_block() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("@switch (expr) {@case ('foo') {} @case ('bar') {bar} @case('baz') { baz }}", "TestComp", &TokenizeOptions::default())), vec![h![Block, "switch", 0], h![BlockParameter, "expr"], h![Block, "case", 1], h![BlockParameter, "'foo'"], h![Text, " ", 1, [" "]], h![Block, "case", 1], h![BlockParameter, "'bar'"], h![Text, "bar", 2, ["bar"]], h![Text, " ", 1, [" "]], h![Block, "case", 1], h![BlockParameter, "'baz'"], h![Text, " baz ", 2, [" baz "]]]);
            }

            #[test]
            fn should_parse_exhaustive_default_checks_in_a_switch_block() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("@switch (expr) {@case ('foo') {} @default never;}", "TestComp", &TokenizeOptions::default())), vec![h![Block, "switch", 0], h![BlockParameter, "expr"], h![Block, "case", 1], h![BlockParameter, "'foo'"], h![Text, " ", 1, [" "]], h![Block, "default never", 1]]);
            }

            #[test]
            fn should_close_void_elements_used_right_before_a_block() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<img>@defer {hello}", "TestComp", &TokenizeOptions::default())), vec![h![Element, "img", 0], h![Block, "defer", 0], h![Text, "hello", 1, ["hello"]]]);
            }

            #[test]
            fn should_report_an_unclosed_block() {
                let parser = HtmlParser::new();
                let errors = parser.parse("@defer {hello", "TestComp", &TokenizeOptions::default()).errors;
                assert_eq!(errors.len(), 1);
                assert_eq!(humanize_errors(&errors), vec![HumanParserError::Tree(Some("defer".to_string()), "Unclosed block \"defer\"".to_string(), "0:0".to_string())]);
            }

            #[test]
            fn should_report_an_unexpected_block_close() {
                let parser = HtmlParser::new();
                let errors = parser.parse("hello}", "TestComp", &TokenizeOptions::default()).errors;
                assert_eq!(errors.len(), 1);
                assert_eq!(humanize_errors(&errors), vec![HumanParserError::Tree(None, "Unexpected closing block. The block may have been closed earlier. If you meant to write the `}` character, you should use the \"&#125;\" HTML entity instead.".to_string(), "0:5".to_string())]);
            }

            #[test]
            fn should_report_unclosed_tags_inside_of_a_block() {
                let parser = HtmlParser::new();
                let errors = parser.parse("@defer {<strong>hello}", "TestComp", &TokenizeOptions::default()).errors;
                assert_eq!(errors.len(), 1);
                assert_eq!(humanize_errors(&errors), vec![HumanParserError::Tree(None, "Unexpected closing block. The block may have been closed earlier. Did you forget to close the <strong> element? If you meant to write the `}` character, you should use the \"&#125;\" HTML entity instead.".to_string(), "0:21".to_string())]);
            }

            #[test]
            fn should_report_an_unexpected_closing_tag_inside_a_block() {
                let parser = HtmlParser::new();
                let errors = parser.parse("<div>@if (cond) {hello</div>}", "TestComp", &TokenizeOptions::default()).errors;
                assert_eq!(errors.len(), 2);
                assert_eq!(humanize_errors(&errors), vec![HumanParserError::Tree(Some("div".to_string()), "Unexpected closing tag \"div\". It may happen when the tag has already been closed by another tag. For more info see https://www.w3.org/TR/html5/syntax.html#closing-elements-that-have-implied-end-tags".to_string(), "0:22".to_string()), HumanParserError::Tree(None, "Unexpected closing block. The block may have been closed earlier. If you meant to write the `}` character, you should use the \"&#125;\" HTML entity instead.".to_string(), "0:28".to_string())]);
            }

            #[test]
            fn should_report_a_final_at_case_without_a_body() {
                let parser = HtmlParser::new();
                let errors = parser.parse("@switch (expr) {@case (1)}", "TestComp", &TokenizeOptions::default()).errors;
                assert_eq!(errors.len(), 1);
                assert_eq!(humanize_errors(&errors), vec![HumanParserError::Tree(Some("case".to_string()), "Incomplete block \"case\". If you meant to write the @ character, you should use the \"&#64;\" HTML entity instead.".to_string(), "0:16".to_string())]);
            }

            #[test]
            fn should_store_the_source_locations_of_blocks() {
                let parser = HtmlParser::new();
                let markup = "@switch (expr) {@case (1) {<div>hello</div>world}@case (two) {Two}@case (isThree(3)) {Placeholde<strong>r</strong>}}";
                assert_eq!(humanize_dom_source_spans(&parser.parse(markup, "TestComp", &TokenizeOptions::default())), vec![h![Block, "switch", 0, "@switch (expr) {@case (1) {<div>hello</div>world}@case (two) {Two}@case (isThree(3)) {Placeholde<strong>r</strong>}}", "@switch (expr) {", "}"], h![BlockParameter, "expr", "expr"], h![Block, "case", 1, "@case (1) {<div>hello</div>world}", "@case (1) {", "}"], h![BlockParameter, "1", "1"], h![Element, "div", 2, "<div>hello</div>", "<div>", "</div>"], h![Text, "hello", 3, ["hello"], "hello"], h![Text, "world", 2, ["world"], "world"], h![Block, "case", 1, "@case (two) {Two}", "@case (two) {", "}"], h![BlockParameter, "two", "two"], h![Text, "Two", 2, ["Two"], "Two"], h![Block, "case", 1, "@case (isThree(3)) {Placeholde<strong>r</strong>}", "@case (isThree(3)) {", "}"], h![BlockParameter, "isThree(3)", "isThree(3)"], h![Text, "Placeholde", 2, ["Placeholde"], "Placeholde"], h![Element, "strong", 2, "<strong>r</strong>", "<strong>", "</strong>"], h![Text, "r", 3, ["r"], "r"]]);
            }

            #[test]
            fn should_parse_an_incomplete_block_with_no_parameters() {
                let parser = HtmlParser::new();
                let result = parser.parse("This is the @if() block", "TestComp", &TokenizeOptions::default());
                assert_eq!(humanize_nodes(&result.root_nodes, true), vec![h![Text, "This is the ", 0, ["This is the "], "This is the "], h![Block, "if", 0, "@if() ", "@if() ", null], h![Text, "block", 0, ["block"], "block"]]);
                assert_eq!(humanize_errors(&result.errors), vec![HumanParserError::Tree(Some("if".to_string()), "Incomplete block \"if\". If you meant to write the @ character, you should use the \"&#64;\" HTML entity instead.".to_string(), "0:12".to_string())]);
            }

            #[test]
            fn should_parse_an_incomplete_block_with_no_body() {
                let parser = HtmlParser::new();
                let result = parser.parse("This is the @if({alias: \"foo\"}) block with params", "TestComp", &TokenizeOptions::default());
                assert_eq!(humanize_nodes(&result.root_nodes, true), vec![h![Text, "This is the ", 0, ["This is the "], "This is the "], h![Block, "if", 0, "@if({alias: \"foo\"}) ", "@if({alias: \"foo\"}) ", null], h![BlockParameter, "{alias: \"foo\"}", "{alias: \"foo\"}"], h![Text, "block with params", 0, ["block with params"], "block with params"]]);
                assert_eq!(humanize_errors(&result.errors), vec![HumanParserError::Tree(Some("if".to_string()), "Incomplete block \"if\". If you meant to write the @ character, you should use the \"&#64;\" HTML entity instead.".to_string(), "0:12".to_string())]);
            }

        }

        mod let_declaration {
            use super::*;

            #[test]
            fn should_parse_a_let_declaration() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("@let foo = 123;", "TestCmp", &TokenizeOptions::default())), vec![h![LetDeclaration, "foo", "123"]]);
            }

            #[test]
            fn should_parse_a_let_declaration_that_is_nested_in_a_parent() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("@defer {@if (true) {@let foo = 123;}}", "TestCmp", &TokenizeOptions::default())), vec![h![Block, "defer", 0], h![Block, "if", 1], h![BlockParameter, "true"], h![LetDeclaration, "foo", "123"]]);
            }

            #[test]
            fn should_store_the_source_location_of_a_at_let_declaration() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_source_spans(&parser.parse("@let foo = 123 + 456;", "TestCmp", &TokenizeOptions::default())), vec![h![LetDeclaration, "foo", "123 + 456", "@let foo = 123 + 456;", "foo", "123 + 456"]]);
            }

            #[test]
            fn should_report_an_error_for_an_incomplete_let_declaration() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_errors(&parser.parse("@let foo =", "TestCmp", &TokenizeOptions::default()).errors), vec![HumanParserError::Tree(Some("foo".to_string()), "Incomplete @let declaration \"foo\". @let declarations must be written as `@let <name> = <value>;`".to_string(), "0:0".to_string())]);
            }

            #[test]
            fn should_store_the_locations_of_an_incomplete_let_declaration() {
                let parser = HtmlParser::new();
                let mut parse_result = parser.parse("@let foo =", "TestCmp", &TokenizeOptions::default());
                parse_result.errors.clear();
                assert_eq!(
                    humanize_dom_source_spans(&parse_result),
                    vec![h![LetDeclaration, "foo", "", "@let foo =", "foo =", ""]]
                );
            }

        }

        mod ignored_syntax {
            use super::*;

            #[test]
            fn should_ignore_doctype_declaration() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<!DOCTYPE html>hello", "TestComp", &TokenizeOptions::default())), vec![h![Text, "hello", 0, ["hello"]]]);
            }

            #[test]
            fn should_ignore_processing_instruction() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_simple(&parser.parse("<?xml version=\"1.0\" encoding=\"UTF-8\"?>hello", "TestComp", &TokenizeOptions::default())), vec![h![Text, "hello", 0, ["hello"]]]);
            }

        }

        mod source_spans {
            use super::*;

            #[test]
            fn should_store_the_location() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_source_spans(&parser.parse("<div [prop]=\"v1\" (e)=\"do()\" attr=\"v2\" noValue>\na\n</div>", " TestComp", &TokenizeOptions::default())), vec![h![Element, "div", 0, "<div [prop]=\"v1\" (e)=\"do()\" attr=\"v2\" noValue>\na\n</div>", "<div [prop]=\"v1\" (e)=\"do()\" attr=\"v2\" noValue>", "</div>"], h![Attribute, "[prop]", "v1", ["v1"], "[prop]=\"v1\""], h![Attribute, "(e)", "do()", ["do()"], "(e)=\"do()\""], h![Attribute, "attr", "v2", ["v2"], "attr=\"v2\""], h![Attribute, "noValue", "", "noValue"], h![Text, "\na\n", 1, ["\na\n"], "\na\n"]]);
            }

            #[test]
            fn should_set_the_start_and_end_source_spans() {
                let parser = HtmlParser::new();
                let nodes = parser.parse("<div>a</div>", "TestComp", &TokenizeOptions::default()).root_nodes;
                let node = match &nodes[0] { Node::Element(el) => el, other => panic!("Expected Element, got {other:?}") };
                assert_eq!(node.start_source_span.start.offset, 0);
                assert_eq!(node.start_source_span.end.offset, 5);
                let end_span = node.end_source_span.as_ref().unwrap();
                assert_eq!(end_span.start.offset, 6);
                assert_eq!(end_span.end.offset, 12);
            }

            #[test]
            fn should_decode_html_entities_in_interpolations() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_source_spans(&parser.parse("{{&amp;}}{{&#x25BE;}}{{&#9662;}}{{&unknown;}}{{&amp (no semi-colon)}}{{&#xyz; (invalid hex)}}{{&#25BE; (invalid decimal)}}", "TestComp", &TokenizeOptions::default())), vec![h![Text, "{{&}}{{▾}}{{▾}}{{&unknown;}}{{&amp (no semi-colon)}}{{&#xyz; (invalid hex)}}{{&#25BE; (invalid decimal)}}", 0, [""], ["{{", "&amp;", "}}"], [""], ["{{", "&#x25BE;", "}}"], [""], ["{{", "&#9662;", "}}"], [""], ["{{", "&unknown;", "}}"], [""], ["{{", "&amp (no semi-colon)", "}}"], [""], ["{{", "&#xyz; (invalid hex)", "}}"], [""], ["{{", "&#25BE; (invalid decimal)", "}}"], [""], "{{&amp;}}{{&#x25BE;}}{{&#9662;}}{{&unknown;}}{{&amp (no semi-colon)}}{{&#xyz; (invalid hex)}}{{&#25BE; (invalid decimal)}}"]]);
            }

            #[test]
            fn should_decode_html_entities_with_5_hex_digits_in_interpolations() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_source_spans(&parser.parse("{{&#x1F6C8;}}{{&#128712;}}", "TestComp", &TokenizeOptions::default())), vec![h![Text, "{{🛈}}{{🛈}}", 0, [""], ["{{", "&#x1F6C8;", "}}"], [""], ["{{", "&#128712;", "}}"], [""], "{{&#x1F6C8;}}{{&#128712;}}"]]);
            }

            #[test]
            fn should_support_interpolations_in_text() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_source_spans(&parser.parse("<div> pre {{ value }} post </div>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "div", 0, "<div> pre {{ value }} post </div>", "<div>", "</div>"], h![Text, " pre {{ value }} post ", 1, [" pre "], ["{{", " value ", "}}"], [" post "], " pre {{ value }} post "]]);
            }

            #[test]
            fn should_not_set_the_end_source_span_for_void_elements() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_source_spans(&parser.parse("<div><br></div>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "div", 0, "<div><br></div>", "<div>", "</div>"], h![Element, "br", 1, "<br>", "<br>", null]]);
            }

            #[test]
            fn should_not_set_the_end_source_span_for_multiple_void_elements() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_source_spans(&parser.parse("<div><br><hr></div>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "div", 0, "<div><br><hr></div>", "<div>", "</div>"], h![Element, "br", 1, "<br>", "<br>", null], h![Element, "hr", 1, "<hr>", "<hr>", null]]);
            }

            #[test]
            fn should_not_set_the_end_source_span_for_standalone_void_elements() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_source_spans(&parser.parse("<br>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "br", 0, "<br>", "<br>", null]]);
            }

            #[test]
            fn should_set_the_end_source_span_for_standalone_self_closing_elements() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_source_spans(&parser.parse("<br/>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "br", 0, "<br/>", "#selfClosing", "<br/>", "<br/>"]]);
            }

            #[test]
            fn should_set_the_end_source_span_for_self_closing_elements() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_source_spans(&parser.parse("<div><br/></div>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "div", 0, "<div><br/></div>", "<div>", "</div>"], h![Element, "br", 1, "<br/>", "#selfClosing", "<br/>", "<br/>"]]);
            }

            #[test]
            fn should_not_include_leading_trivia_from_the_following_node_of_an_element_in_the_end_source() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_source_spans(&parser.parse("<input type=\"text\" />\n\n\n  <span>\n</span>", "TestComp", &TokenizeOptions { leading_trivia_chars: Some(vec![' ', '\n', '\r', '\t']), ..Default::default() })), vec![h![Element, "input", 0, "<input type=\"text\" />", "#selfClosing", "<input type=\"text\" />", "<input type=\"text\" />"], h![Attribute, "type", "text", ["text"], "type=\"text\""], h![Text, "\n\n\n  ", 0, ["\n\n\n  "], "", "\n\n\n  "], h![Element, "span", 0, "<span>\n</span>", "<span>", "</span>"], h![Text, "\n", 1, ["\n"], "", "\n"]]);
            }

            #[test]
            fn should_not_set_the_end_source_span_for_elements_that_are_implicitly_closed() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_source_spans(&parser.parse("<div><p></div>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "div", 0, "<div><p></div>", "<div>", "</div>"], h![Element, "p", 1, "<p>", "<p>", null]]);
                assert_eq!(humanize_dom_source_spans(&parser.parse("<div><li>A<li>B</div>", "TestComp", &TokenizeOptions::default())), vec![h![Element, "div", 0, "<div><li>A<li>B</div>", "<div>", "</div>"], h![Element, "li", 1, "<li>", "<li>", null], h![Text, "A", 2, ["A"], "A"], h![Element, "li", 1, "<li>", "<li>", null], h![Text, "B", 2, ["B"], "B"]]);
            }

            #[test]
            fn should_support_expansion_form() {
                let parser = HtmlParser::new();
                assert_eq!(humanize_dom_source_spans(&parser.parse("<div>{count, plural, =0 {msg}}</div>", "TestComp", &TokenizeOptions { tokenize_expansion_forms: Some(true), ..Default::default() })), vec![h![Element, "div", 0, "<div>{count, plural, =0 {msg}}</div>", "<div>", "</div>"], h![Expansion, "count", "plural", 1, "{count, plural, =0 {msg}}"], h![ExpansionCase, "=0", 2, "=0 {msg}"]]);
            }

            #[test]
            fn should_not_report_a_value_span_for_an_attribute_without_a_value() {
                let parser = HtmlParser::new();
                let ast = parser.parse("<div bar></div>", "TestComp", &TokenizeOptions::default());
                let el = match &ast.root_nodes[0] { Node::Element(el) => el, other => panic!("Expected Element, got {other:?}") };
                assert!(el.attrs[0].value_span.is_none());
            }

            #[test]
            fn should_report_a_value_span_for_an_attribute_with_a_value() {
                let parser = HtmlParser::new();
                let ast = parser.parse("<div bar=\"12\"></div>", "TestComp", &TokenizeOptions::default());
                let el = match &ast.root_nodes[0] { Node::Element(el) => el, other => panic!("Expected Element, got {other:?}") };
                let vs = el.attrs[0].value_span.as_ref().unwrap();
                assert_eq!(vs.start.offset, 10);
                assert_eq!(vs.end.offset, 12);
            }

            #[test]
            fn should_report_a_value_span_for_an_unquoted_attribute_value() {
                let parser = HtmlParser::new();
                let ast = parser.parse("<div bar=12></div>", "TestComp", &TokenizeOptions::default());
                let el = match &ast.root_nodes[0] { Node::Element(el) => el, other => panic!("Expected Element, got {other:?}") };
                let vs = el.attrs[0].value_span.as_ref().unwrap();
                assert_eq!(vs.start.offset, 9);
                assert_eq!(vs.end.offset, 11);
            }

        }

        mod visitor {
            use super::*;

            #[test]
            fn should_visit_text_nodes() {
                let parser = HtmlParser::new();
                let result = humanize_dom_simple(&parser.parse("text", "TestComp", &TokenizeOptions::default()));
                assert_eq!(result, vec![h![Text, "text", 0, ["text"]]]);
            }

            #[test]
            fn should_visit_element_nodes() {
                let parser = HtmlParser::new();
                let result = humanize_dom_simple(&parser.parse("<div></div>", "TestComp", &TokenizeOptions::default()));
                assert_eq!(result, vec![h![Element, "div", 0]]);
            }

            #[test]
            fn should_visit_attribute_nodes() {
                let parser = HtmlParser::new();
                let result = humanize_dom_simple(&parser.parse("<div id=\"foo\"></div>", "TestComp", &TokenizeOptions::default()));
                assert!(result.contains(&h![Attribute, "id", "foo", ["foo"]]));
            }

            #[test]
            fn should_visit_all_nodes() {
                struct AccumulatingVisitor { accumulator: Vec<NodeKind> }
                impl ast::Visitor for AccumulatingVisitor {
                    fn visit(&mut self, node: &Node, _context: &mut dyn std::any::Any) -> Option<Node> {
                        let kind = match node {
                            Node::Element(_) => NodeKind::Element,
                            Node::Attribute(_) => NodeKind::Attribute,
                            Node::Text(_) => NodeKind::Text,
                            Node::Comment(_) => NodeKind::Comment,
                            Node::Expansion(_) => NodeKind::Expansion,
                            Node::ExpansionCase(_) => NodeKind::ExpansionCase,
                            Node::Block(_) => NodeKind::Block,
                            Node::BlockParameter(_) => NodeKind::BlockParameter,
                            Node::LetDeclaration(_) => NodeKind::LetDeclaration,
                            Node::StartTagComment(_) => unreachable!(),
                        };
                        self.accumulator.push(kind);
                        None
                    }
                    fn visit_element(&mut self, element: &ast::Element, context: &mut dyn std::any::Any) -> Option<Node> {
                        let attrs: Vec<Node> = element.attrs.iter().cloned().map(Node::Attribute).collect();
                        ast::visit_all(self, &attrs, context);
                        ast::visit_all(self, &element.children, context);
                        None
                    }
                    fn visit_attribute(&mut self, _attribute: &ast::Attribute, _context: &mut dyn std::any::Any) -> Option<Node> { None }
                    fn visit_text(&mut self, _text: &ast::Text, _context: &mut dyn std::any::Any) -> Option<Node> { None }
                    fn visit_comment(&mut self, _comment: &ast::Comment, _context: &mut dyn std::any::Any) -> Option<Node> { None }
                    fn visit_expansion(&mut self, expansion: &ast::Expansion, context: &mut dyn std::any::Any) -> Option<Node> {
                        let cases: Vec<Node> = expansion.cases.iter().cloned().map(Node::ExpansionCase).collect();
                        ast::visit_all(self, &cases, context);
                        None
                    }
                    fn visit_expansion_case(&mut self, _case: &ast::ExpansionCase, _context: &mut dyn std::any::Any) -> Option<Node> { None }
                    fn visit_block(&mut self, block: &ast::Block, context: &mut dyn std::any::Any) -> Option<Node> {
                        let params: Vec<Node> = block.parameters.iter().cloned().map(Node::BlockParameter).collect();
                        ast::visit_all(self, &params, context);
                        ast::visit_all(self, &block.children, context);
                        None
                    }
                    fn visit_block_parameter(&mut self, _param: &ast::BlockParameter, _context: &mut dyn std::any::Any) -> Option<Node> { None }
                    fn visit_let_declaration(&mut self, _decl: &ast::LetDeclaration, _context: &mut dyn std::any::Any) -> Option<Node> { None }
                }

                let parser = HtmlParser::new();
                let result = parser.parse("<div id=\"foo\"><span id=\"bar\">a</span><span>b</span></div>", "TestComp", &TokenizeOptions::default());
                let mut visitor = AccumulatingVisitor { accumulator: Vec::new() };
                let mut dummy: () = ();
                ast::visit_all(&mut visitor, &result.root_nodes, &mut dummy);
                assert_eq!(
                    visitor.accumulator,
                    vec![
                        NodeKind::Element,
                        NodeKind::Attribute,
                        NodeKind::Element,
                        NodeKind::Attribute,
                        NodeKind::Text,
                        NodeKind::Element,
                        NodeKind::Text,
                    ]
                );
            }

            #[test]
            fn should_skip_typed_visit_if_visit_returns_a_truthy_value() {
                struct ShortCircuitVisitor;
                impl ast::Visitor for ShortCircuitVisitor {
                    fn visit(&mut self, node: &Node, _context: &mut dyn std::any::Any) -> Option<Node> {
                        Some(node.clone())
                    }
                    fn visit_element(&mut self, _element: &ast::Element, _context: &mut dyn std::any::Any) -> Option<Node> { panic!("Unexpected") }
                    fn visit_attribute(&mut self, _attribute: &ast::Attribute, _context: &mut dyn std::any::Any) -> Option<Node> { panic!("Unexpected") }
                    fn visit_text(&mut self, _text: &ast::Text, _context: &mut dyn std::any::Any) -> Option<Node> { panic!("Unexpected") }
                    fn visit_comment(&mut self, _comment: &ast::Comment, _context: &mut dyn std::any::Any) -> Option<Node> { panic!("Unexpected") }
                    fn visit_expansion(&mut self, _expansion: &ast::Expansion, _context: &mut dyn std::any::Any) -> Option<Node> { panic!("Unexpected") }
                    fn visit_expansion_case(&mut self, _case: &ast::ExpansionCase, _context: &mut dyn std::any::Any) -> Option<Node> { panic!("Unexpected") }
                    fn visit_block(&mut self, _block: &ast::Block, _context: &mut dyn std::any::Any) -> Option<Node> { panic!("Unexpected") }
                    fn visit_block_parameter(&mut self, _param: &ast::BlockParameter, _context: &mut dyn std::any::Any) -> Option<Node> { panic!("Unexpected") }
                    fn visit_let_declaration(&mut self, _decl: &ast::LetDeclaration, _context: &mut dyn std::any::Any) -> Option<Node> { panic!("Unexpected") }
                }
                let parser = HtmlParser::new();
                let result = parser.parse("<div id=\"foo\"></div><div id=\"bar\"></div>", "TestComp", &TokenizeOptions::default());
                let mut visitor = ShortCircuitVisitor;
                let mut dummy: () = ();
                let traversal = ast::visit_all(&mut visitor, &result.root_nodes, &mut dummy);
                assert_eq!(traversal.len(), 2);
                assert_eq!(traversal, result.root_nodes);
            }

        }

        mod errors {
            use super::*;

            #[test]
            fn should_report_unexpected_closing_tags() {
                let parser = HtmlParser::new();
                let errors = parser.parse("<div></p></div>", "TestComp", &TokenizeOptions::default()).errors;
                assert_eq!(errors.len(), 1);
                assert_eq!(humanize_errors(&errors), vec![HumanParserError::Tree(Some("p".to_string()), "Unexpected closing tag \"p\". It may happen when the tag has already been closed by another tag. For more info see https://www.w3.org/TR/html5/syntax.html#closing-elements-that-have-implied-end-tags".to_string(), "0:5".to_string())]);
            }

            #[test]
            fn gets_correct_close_tag_for_parent_when_a_child_is_not_closed() {
                let parser = HtmlParser::new();
                let parsed_destruct = parser.parse("<div><span></div>", "TestComp", &TokenizeOptions::default());
                let errors = parsed_destruct.errors;
                let root_nodes = parsed_destruct.root_nodes;
                assert_eq!(errors.len(), 1);
                assert_eq!(humanize_errors(&errors), vec![HumanParserError::Tree(Some("div".to_string()), "Unexpected closing tag \"div\". It may happen when the tag has already been closed by another tag. For more info see https://www.w3.org/TR/html5/syntax.html#closing-elements-that-have-implied-end-tags".to_string(), "0:11".to_string())]);
                assert_eq!(humanize_nodes(&root_nodes, true), vec![h![Element, "div", 0, "<div><span></div>", "<div>", "</div>"], h![Element, "span", 1, "<span>", "<span>", null]]);
            }

            mod incomplete_element_tag {
                use super::*;

                #[test]
                fn should_parse_and_report_incomplete_tags_after_the_tag_name() {
                    let parser = HtmlParser::new();
                    let parsed_destruct = parser.parse("<div<span><div  </span>", "TestComp", &TokenizeOptions::default());
                    let errors = parsed_destruct.errors;
                    let root_nodes = parsed_destruct.root_nodes;
                    assert_eq!(humanize_nodes(&root_nodes, true), vec![h![Element, "div", 0, "<div", "<div", null], h![Element, "span", 0, "<span><div  </span>", "<span>", "</span>"], h![Element, "div", 1, "<div  ", "<div  ", null]]);
                    assert_eq!(humanize_errors(&errors), vec![HumanParserError::Tree(Some("div".to_string()), "Opening tag \"div\" not terminated.".to_string(), "0:0".to_string()), HumanParserError::Tree(Some("div".to_string()), "Opening tag \"div\" not terminated.".to_string(), "0:10".to_string())]);
                }

                #[test]
                fn should_parse_and_report_incomplete_tags_after_attribute() {
                    let parser = HtmlParser::new();
                    let parsed_destruct = parser.parse("<div class=\"hi\" sty<span></span>", "TestComp", &TokenizeOptions::default());
                    let errors = parsed_destruct.errors;
                    let root_nodes = parsed_destruct.root_nodes;
                    assert_eq!(humanize_nodes(&root_nodes, true), vec![h![Element, "div", 0, "<div class=\"hi\" sty", "<div class=\"hi\" sty", null], h![Attribute, "class", "hi", ["hi"], "class=\"hi\""], h![Attribute, "sty", "", "sty"], h![Element, "span", 0, "<span></span>", "<span>", "</span>"]]);
                    assert_eq!(humanize_errors(&errors), vec![HumanParserError::Tree(Some("div".to_string()), "Opening tag \"div\" not terminated.".to_string(), "0:0".to_string())]);
                }

                #[test]
                fn should_parse_and_report_incomplete_tags_after_quote() {
                    let parser = HtmlParser::new();
                    let parsed_destruct = parser.parse("<div \"<span></span>", "TestComp", &TokenizeOptions::default());
                    let errors = parsed_destruct.errors;
                    let root_nodes = parsed_destruct.root_nodes;
                    assert_eq!(humanize_nodes(&root_nodes, true), vec![h![Element, "div", 0, "<div ", "<div ", null], h![Text, "\"", 0, ["\""], "\""], h![Element, "span", 0, "<span></span>", "<span>", "</span>"]]);
                    assert_eq!(humanize_errors(&errors), vec![HumanParserError::Tree(Some("div".to_string()), "Opening tag \"div\" not terminated.".to_string(), "0:0".to_string())]);
                }

                #[test]
                fn should_report_subsequent_open_tags_without_proper_close_tag() {
                    let parser = HtmlParser::new();
                    let errors = parser.parse("<div</div>", "TestComp", &TokenizeOptions::default()).errors;
                    assert_eq!(errors.len(), 2);
                    assert_eq!(humanize_errors(&errors), vec![HumanParserError::Tree(Some("div".to_string()), "Opening tag \"div\" not terminated.".to_string(), "0:0".to_string()), HumanParserError::Tree(Some("div".to_string()), "Unexpected closing tag \"div\". It may happen when the tag has already been closed by another tag. For more info see https://www.w3.org/TR/html5/syntax.html#closing-elements-that-have-implied-end-tags".to_string(), "0:4".to_string())]);
                }

            }

            #[test]
            fn should_report_closing_tag_for_void_elements() {
                let parser = HtmlParser::new();
                let errors = parser.parse("<input></input>", "TestComp", &TokenizeOptions::default()).errors;
                assert_eq!(errors.len(), 1);
                assert_eq!(humanize_errors(&errors), vec![HumanParserError::Tree(Some("input".to_string()), "Void elements do not have end tags \"input\"".to_string(), "0:7".to_string())]);
            }

            #[test]
            fn should_report_self_closing_html_element() {
                let parser = HtmlParser::new();
                let errors = parser.parse("<p />", "TestComp", &TokenizeOptions::default()).errors;
                assert_eq!(errors.len(), 1);
                assert_eq!(humanize_errors(&errors), vec![HumanParserError::Tree(Some("p".to_string()), "Only void, custom and foreign elements can be self closed \"p\"".to_string(), "0:0".to_string())]);
            }

            #[test]
            fn should_not_report_self_closing_custom_element() {
                let parser = HtmlParser::new();
                assert_eq!(parser.parse("<my-cmp />", "TestComp", &TokenizeOptions::default()).errors, vec![]);
            }

            #[test]
            fn should_also_report_lexer_errors() {
                let parser = HtmlParser::new();
                let errors = parser.parse("<!-err--><div></p></div>", "TestComp", &TokenizeOptions::default()).errors;
                assert_eq!(errors.len(), 2);
                assert_eq!(humanize_errors(&errors), vec![HumanParserError::Lexer("Unexpected character \"e\"".to_string(), "0:3".to_string()), HumanParserError::Tree(Some("p".to_string()), "Unexpected closing tag \"p\". It may happen when the tag has already been closed by another tag. For more info see https://www.w3.org/TR/html5/syntax.html#closing-elements-that-have-implied-end-tags".to_string(), "0:14".to_string())]);
            }

        }

    }

}
