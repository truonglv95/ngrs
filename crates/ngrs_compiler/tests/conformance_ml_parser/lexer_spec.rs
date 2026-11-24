//! 1:1 Port of `@angular/compiler/test/ml_parser/lexer_spec.ts` (243 tests).
#![allow(unused_imports)]

use ngrs_compiler::ml_parser::lexer::{LexerRange, TokenizeOptions};
use ngrs_compiler::ml_parser::tokens::TokenType;
use ngrs_compiler::util::{ParseError, ParseLocation, ParseSourceFile, ParseSourceSpan};

use crate::conformance_ml_parser::util::{
    humanize_parts, tokenize_and_humanize_errors, tokenize_and_humanize_errors_with_options,
    tokenize_and_humanize_full_start, tokenize_and_humanize_line_column,
    tokenize_and_humanize_line_column_with_options, tokenize_and_humanize_parts,
    tokenize_and_humanize_parts_with_options, tokenize_and_humanize_source_spans,
    tokenize_and_humanize_source_spans_with_options, tokenize_without_errors,
};

mod htmllexer {
    use super::*;

    mod line_column_numbers {
        use super::*;

        #[test]
        fn should_work_without_newlines() {
            assert_eq!(tokenize_and_humanize_line_column("<t>a</t>"), vec![(TokenType::TagOpenStart, "0:0".to_string()), (TokenType::TagOpenEnd, "0:2".to_string()), (TokenType::Text, "0:3".to_string()), (TokenType::TagClose, "0:4".to_string()), (TokenType::Eof, "0:8".to_string())]);
        }

        #[test]
        fn should_work_with_one_newline() {
            assert_eq!(tokenize_and_humanize_line_column("<t>\na</t>"), vec![(TokenType::TagOpenStart, "0:0".to_string()), (TokenType::TagOpenEnd, "0:2".to_string()), (TokenType::Text, "0:3".to_string()), (TokenType::TagClose, "1:1".to_string()), (TokenType::Eof, "1:5".to_string())]);
        }

        #[test]
        fn should_work_with_multiple_newlines() {
            assert_eq!(tokenize_and_humanize_line_column("<t\n>\na</t>"), vec![(TokenType::TagOpenStart, "0:0".to_string()), (TokenType::TagOpenEnd, "1:0".to_string()), (TokenType::Text, "1:1".to_string()), (TokenType::TagClose, "2:1".to_string()), (TokenType::Eof, "2:5".to_string())]);
        }

        #[test]
        fn should_work_with_cr_and_lf() {
            assert_eq!(tokenize_and_humanize_line_column("<t\n>\r\na\r</t>"), vec![(TokenType::TagOpenStart, "0:0".to_string()), (TokenType::TagOpenEnd, "1:0".to_string()), (TokenType::Text, "1:1".to_string()), (TokenType::TagClose, "2:1".to_string()), (TokenType::Eof, "2:5".to_string())]);
        }

        #[test]
        fn should_skip_over_leading_trivia_for_source_span_start() {
            assert_eq!(tokenize_and_humanize_full_start("<t>\n \t a</t>", &TokenizeOptions { leading_trivia_chars: Some(vec!['\n', ' ', '\t']), ..Default::default() }), vec![(TokenType::TagOpenStart, "0:0".to_string(), "0:0".to_string()), (TokenType::TagOpenEnd, "0:2".to_string(), "0:2".to_string()), (TokenType::Text, "1:3".to_string(), "0:3".to_string()), (TokenType::TagClose, "1:4".to_string(), "1:4".to_string()), (TokenType::Eof, "1:8".to_string(), "1:8".to_string())]);
        }

    }

    mod content_ranges {
        use super::*;

        #[test]
        fn should_only_process_the_text_within_the_range() {
            assert_eq!(tokenize_and_humanize_source_spans_with_options("pre 1\npre 2\npre 3 `line 1\nline 2\nline 3` post 1\n post 2\n post 3", &TokenizeOptions { range: Some(LexerRange { start_pos: 19, start_line: 2, start_col: 7, end_pos: 39 }), ..Default::default() }), vec![(TokenType::Text, "line 1\nline 2\nline 3".to_string()), (TokenType::Eof, String::new())]);
        }

        #[test]
        fn should_take_into_account_preceding_non_processed_lines_and_columns() {
            assert_eq!(tokenize_and_humanize_line_column_with_options("pre 1\npre 2\npre 3 `line 1\nline 2\nline 3` post 1\n post 2\n post 3", &TokenizeOptions { range: Some(LexerRange { start_pos: 19, start_line: 2, start_col: 7, end_pos: 39 }), ..Default::default() }), vec![(TokenType::Text, "2:7".to_string()), (TokenType::Eof, "4:6".to_string())]);
        }

    }

    mod comments {
        use super::*;

        #[test]
        fn should_parse_comments() {
            assert_eq!(tokenize_and_humanize_parts("<!--t\ne\rs\r\nt-->"), vec![tp![TokenType::CommentStart], tp![TokenType::RawText, "t\ne\ns\nt"], tp![TokenType::CommentEnd], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_store_the_locations() {
            assert_eq!(tokenize_and_humanize_source_spans("<!--t\ne\rs\r\nt-->"), vec![(TokenType::CommentStart, "<!--".to_string()), (TokenType::RawText, "t\ne\rs\r\nt".to_string()), (TokenType::CommentEnd, "-->".to_string()), (TokenType::Eof, String::new())]);
        }

        #[test]
        fn should_report_lt_bang_dash_without() {
            assert_eq!(tokenize_and_humanize_errors("<!-a"), vec![("Unexpected character \"a\"".to_string(), "0:3".to_string())]);
        }

        #[test]
        fn should_report_missing_end_comment() {
            assert_eq!(tokenize_and_humanize_errors("<!--"), vec![("Unexpected character \"EOF\"".to_string(), "0:4".to_string())]);
        }

        #[test]
        fn should_accept_comments_finishing_by_too_many_dashes_even_number() {
            assert_eq!(tokenize_and_humanize_source_spans("<!-- test ---->"), vec![(TokenType::CommentStart, "<!--".to_string()), (TokenType::RawText, " test --".to_string()), (TokenType::CommentEnd, "-->".to_string()), (TokenType::Eof, String::new())]);
        }

        #[test]
        fn should_accept_comments_finishing_by_too_many_dashes_odd_number() {
            assert_eq!(tokenize_and_humanize_source_spans("<!-- test --->"), vec![(TokenType::CommentStart, "<!--".to_string()), (TokenType::RawText, " test -".to_string()), (TokenType::CommentEnd, "-->".to_string()), (TokenType::Eof, String::new())]);
        }

    }

    mod doctype {
        use super::*;

        #[test]
        fn should_parse_doctypes() {
            assert_eq!(tokenize_and_humanize_parts("<!DOCTYPE html>"), vec![tp![TokenType::DocType, "DOCTYPE html"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_store_the_locations() {
            assert_eq!(tokenize_and_humanize_source_spans("<!DOCTYPE html>"), vec![(TokenType::DocType, "<!DOCTYPE html>".to_string()), (TokenType::Eof, String::new())]);
        }

        #[test]
        fn should_report_missing_end_doctype() {
            assert_eq!(tokenize_and_humanize_errors("<!"), vec![("Unexpected character \"EOF\"".to_string(), "0:2".to_string())]);
        }

    }

    mod processing_instructions {
        use super::*;

        #[test]
        fn should_parse_a_processing_instruction() {
            assert_eq!(tokenize_and_humanize_parts("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"), vec![tp![TokenType::ProcessingInstruction, "xml version=\"1.0\" encoding=\"UTF-8\""], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_a_processing_instruction_ending_with_gt_instead_of_gt() {
            assert_eq!(tokenize_and_humanize_parts("<?xml version=\"1.0\" encoding=\"UTF-8\">"), vec![tp![TokenType::ProcessingInstruction, "xml version=\"1.0\" encoding=\"UTF-8\""], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_a_processing_instruction_surrounded_by_other_content() {
            assert_eq!(tokenize_and_humanize_parts("<!DOCTYPE html>\n<?xml version=\"1.0\" encoding=\"UTF-8\"?> hello"), vec![tp![TokenType::DocType, "DOCTYPE html"], tp![TokenType::Text, "\n"], tp![TokenType::ProcessingInstruction, "xml version=\"1.0\" encoding=\"UTF-8\""], tp![TokenType::Text, " hello"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_a_processing_instruction_that_contains_question_marks_inside_quoted_content() {
            assert_eq!(tokenize_and_humanize_parts("<?xml version=\"?\" encoding=\"UTF?>-8\"?>"), vec![tp![TokenType::ProcessingInstruction, "xml version=\"?\" encoding=\"UTF?>-8\""], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_store_the_location_of_a_processing_instruction() {
            assert_eq!(tokenize_and_humanize_source_spans("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"), vec![(TokenType::ProcessingInstruction, "<?xml version=\"1.0\" encoding=\"UTF-8\"?>".to_string()), (TokenType::Eof, String::new())]);
        }

        #[test]
        fn should_report_missing_end_of_a_processing_instruction() {
            assert_eq!(tokenize_and_humanize_errors("<?"), vec![("Unexpected character \"EOF\"".to_string(), "0:2".to_string())]);
        }

    }

    mod cdata {
        use super::*;

        #[test]
        fn should_parse_cdata() {
            assert_eq!(tokenize_and_humanize_parts("<![CDATA[t\ne\rs\r\nt]]>"), vec![tp![TokenType::CdataStart], tp![TokenType::RawText, "t\ne\ns\nt"], tp![TokenType::CdataEnd], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_store_the_locations() {
            assert_eq!(tokenize_and_humanize_source_spans("<![CDATA[t\ne\rs\r\nt]]>"), vec![(TokenType::CdataStart, "<![CDATA[".to_string()), (TokenType::RawText, "t\ne\rs\r\nt".to_string()), (TokenType::CdataEnd, "]]>".to_string()), (TokenType::Eof, String::new())]);
        }

        #[test]
        fn should_report_lt_bang_bracket_without_cdata() {
            assert_eq!(tokenize_and_humanize_errors("<![a"), vec![("Unexpected character \"a\"".to_string(), "0:3".to_string())]);
        }

        #[test]
        fn should_report_missing_end_cdata() {
            assert_eq!(tokenize_and_humanize_errors("<![CDATA["), vec![("Unexpected character \"EOF\"".to_string(), "0:9".to_string())]);
        }

    }

    mod open_tags {
        use super::*;

        #[test]
        fn should_parse_open_tags_without_prefix() {
            assert_eq!(tokenize_and_humanize_parts("<test>"), vec![tp![TokenType::TagOpenStart, "", "test"], tp![TokenType::TagOpenEnd], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_namespace_prefix() {
            assert_eq!(tokenize_and_humanize_parts("<ns1:test>"), vec![tp![TokenType::TagOpenStart, "ns1", "test"], tp![TokenType::TagOpenEnd], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_void_tags() {
            assert_eq!(tokenize_and_humanize_parts("<test/>"), vec![tp![TokenType::TagOpenStart, "", "test"], tp![TokenType::TagOpenEndVoid], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_allow_whitespace_after_the_tag_name() {
            assert_eq!(tokenize_and_humanize_parts("<test >"), vec![tp![TokenType::TagOpenStart, "", "test"], tp![TokenType::TagOpenEnd], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_store_the_locations() {
            assert_eq!(tokenize_and_humanize_source_spans("<test>"), vec![(TokenType::TagOpenStart, "<test".to_string()), (TokenType::TagOpenEnd, ">".to_string()), (TokenType::Eof, String::new())]);
        }

        mod tags {
            use super::*;

            #[test]
            fn terminated_with_eof() {
                assert_eq!(tokenize_and_humanize_source_spans("<div"), vec![(TokenType::IncompleteTagOpen, "<div".to_string()), (TokenType::Eof, String::new())]);
            }

            #[test]
            fn after_tag_name() {
                assert_eq!(tokenize_and_humanize_source_spans("<div<span><div</span>"), vec![(TokenType::IncompleteTagOpen, "<div".to_string()), (TokenType::TagOpenStart, "<span".to_string()), (TokenType::TagOpenEnd, ">".to_string()), (TokenType::IncompleteTagOpen, "<div".to_string()), (TokenType::TagClose, "</span>".to_string()), (TokenType::Eof, String::new())]);
            }

            #[test]
            fn in_attribute() {
                assert_eq!(tokenize_and_humanize_source_spans("<div class=\"hi\" sty<span></span>"), vec![(TokenType::IncompleteTagOpen, "<div".to_string()), (TokenType::AttrName, "class".to_string()), (TokenType::AttrQuote, "\"".to_string()), (TokenType::AttrValueText, "hi".to_string()), (TokenType::AttrQuote, "\"".to_string()), (TokenType::AttrName, "sty".to_string()), (TokenType::TagOpenStart, "<span".to_string()), (TokenType::TagOpenEnd, ">".to_string()), (TokenType::TagClose, "</span>".to_string()), (TokenType::Eof, String::new())]);
            }

            #[test]
            fn after_quote() {
                assert_eq!(tokenize_and_humanize_source_spans("<div \"<span></span>"), vec![(TokenType::IncompleteTagOpen, "<div".to_string()), (TokenType::Text, "\"".to_string()), (TokenType::TagOpenStart, "<span".to_string()), (TokenType::TagOpenEnd, ">".to_string()), (TokenType::TagClose, "</span>".to_string()), (TokenType::Eof, String::new())]);
            }

        }

        mod escapable_raw_text {
            use super::*;

            #[test]
            fn should_parse_text() {
                assert_eq!(tokenize_and_humanize_parts("<title>t\ne\rs\r\nt</title>"), vec![tp![TokenType::TagOpenStart, "", "title"], tp![TokenType::TagOpenEnd], tp![TokenType::EscapableRawText, "t\ne\ns\nt"], tp![TokenType::TagClose, "", "title"], tp![TokenType::Eof]]);
            }

            #[test]
            fn should_detect_entities() {
                assert_eq!(tokenize_and_humanize_parts("<title>&amp;</title>"), vec![tp![TokenType::TagOpenStart, "", "title"], tp![TokenType::TagOpenEnd], tp![TokenType::EscapableRawText, ""], tp![TokenType::EncodedEntity, "&", "&amp;"], tp![TokenType::EscapableRawText, ""], tp![TokenType::TagClose, "", "title"], tp![TokenType::Eof]]);
            }

            #[test]
            fn should_ignore_other_opening_tags() {
                assert_eq!(tokenize_and_humanize_parts("<title>a<div></title>"), vec![tp![TokenType::TagOpenStart, "", "title"], tp![TokenType::TagOpenEnd], tp![TokenType::EscapableRawText, "a<div>"], tp![TokenType::TagClose, "", "title"], tp![TokenType::Eof]]);
            }

            #[test]
            fn should_ignore_other_closing_tags() {
                assert_eq!(tokenize_and_humanize_parts("<title>a</test></title>"), vec![tp![TokenType::TagOpenStart, "", "title"], tp![TokenType::TagOpenEnd], tp![TokenType::EscapableRawText, "a</test>"], tp![TokenType::TagClose, "", "title"], tp![TokenType::Eof]]);
            }

            #[test]
            fn should_store_the_locations() {
                assert_eq!(tokenize_and_humanize_source_spans("<title>a</title>"), vec![(TokenType::TagOpenStart, "<title".to_string()), (TokenType::TagOpenEnd, ">".to_string()), (TokenType::EscapableRawText, "a".to_string()), (TokenType::TagClose, "</title>".to_string()), (TokenType::Eof, String::new())]);
            }

        }

        mod parsable_data {
            use super::*;

            #[test]
            fn should_parse_an_svg_lttitlegt_tag() {
                assert_eq!(tokenize_and_humanize_parts("<svg:title>test</svg:title>"), vec![tp![TokenType::TagOpenStart, "svg", "title"], tp![TokenType::TagOpenEnd], tp![TokenType::Text, "test"], tp![TokenType::TagClose, "svg", "title"], tp![TokenType::Eof]]);
            }

            #[test]
            fn should_parse_an_svg_lttitlegt_tag_with_children() {
                assert_eq!(tokenize_and_humanize_parts("<svg:title><f>test</f></svg:title>"), vec![tp![TokenType::TagOpenStart, "svg", "title"], tp![TokenType::TagOpenEnd], tp![TokenType::TagOpenStart, "", "f"], tp![TokenType::TagOpenEnd], tp![TokenType::Text, "test"], tp![TokenType::TagClose, "", "f"], tp![TokenType::TagClose, "svg", "title"], tp![TokenType::Eof]]);
            }

        }

        mod expansion_forms {
            use super::*;

            #[test]
            fn should_parse_an_expansion_form() {
                assert_eq!(tokenize_and_humanize_parts_with_options("{one.two, three, =4 {four} =5 {five} foo {bar} }", &TokenizeOptions { tokenize_expansion_forms: Some(true), ..Default::default() }), vec![tp![TokenType::ExpansionFormStart], tp![TokenType::RawText, "one.two"], tp![TokenType::RawText, "three"], tp![TokenType::ExpansionCaseValue, "=4"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "four"], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionCaseValue, "=5"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "five"], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionCaseValue, "foo"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "bar"], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionFormEnd], tp![TokenType::Eof]]);
            }

            #[test]
            fn should_parse_an_expansion_form_with_text_elements_surrounding_it() {
                assert_eq!(tokenize_and_humanize_parts_with_options("before{one.two, three, =4 {four}}after", &TokenizeOptions { tokenize_expansion_forms: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "before"], tp![TokenType::ExpansionFormStart], tp![TokenType::RawText, "one.two"], tp![TokenType::RawText, "three"], tp![TokenType::ExpansionCaseValue, "=4"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "four"], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionFormEnd], tp![TokenType::Text, "after"], tp![TokenType::Eof]]);
            }

            #[test]
            fn should_parse_an_expansion_form_as_a_tag_single_child() {
                assert_eq!(tokenize_and_humanize_parts_with_options("<div><span>{a, b, =4 {c}}</span></div>", &TokenizeOptions { tokenize_expansion_forms: Some(true), ..Default::default() }), vec![tp![TokenType::TagOpenStart, "", "div"], tp![TokenType::TagOpenEnd], tp![TokenType::TagOpenStart, "", "span"], tp![TokenType::TagOpenEnd], tp![TokenType::ExpansionFormStart], tp![TokenType::RawText, "a"], tp![TokenType::RawText, "b"], tp![TokenType::ExpansionCaseValue, "=4"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "c"], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionFormEnd], tp![TokenType::TagClose, "", "span"], tp![TokenType::TagClose, "", "div"], tp![TokenType::Eof]]);
            }

            #[test]
            fn should_parse_an_expansion_form_with_whitespace_surrounding_it() {
                assert_eq!(tokenize_and_humanize_parts_with_options("<div><span> {a, b, =4 {c}} </span></div>", &TokenizeOptions { tokenize_expansion_forms: Some(true), ..Default::default() }), vec![tp![TokenType::TagOpenStart, "", "div"], tp![TokenType::TagOpenEnd], tp![TokenType::TagOpenStart, "", "span"], tp![TokenType::TagOpenEnd], tp![TokenType::Text, " "], tp![TokenType::ExpansionFormStart], tp![TokenType::RawText, "a"], tp![TokenType::RawText, "b"], tp![TokenType::ExpansionCaseValue, "=4"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "c"], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionFormEnd], tp![TokenType::Text, " "], tp![TokenType::TagClose, "", "span"], tp![TokenType::TagClose, "", "div"], tp![TokenType::Eof]]);
            }

            #[test]
            fn should_parse_an_expansion_forms_with_elements_in_it() {
                assert_eq!(tokenize_and_humanize_parts_with_options("{one.two, three, =4 {four <b>a</b>}}", &TokenizeOptions { tokenize_expansion_forms: Some(true), ..Default::default() }), vec![tp![TokenType::ExpansionFormStart], tp![TokenType::RawText, "one.two"], tp![TokenType::RawText, "three"], tp![TokenType::ExpansionCaseValue, "=4"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "four "], tp![TokenType::TagOpenStart, "", "b"], tp![TokenType::TagOpenEnd], tp![TokenType::Text, "a"], tp![TokenType::TagClose, "", "b"], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionFormEnd], tp![TokenType::Eof]]);
            }

            #[test]
            fn should_parse_an_expansion_forms_containing_an_interpolation() {
                assert_eq!(tokenize_and_humanize_parts_with_options("{one.two, three, =4 {four {{a}}}}", &TokenizeOptions { tokenize_expansion_forms: Some(true), ..Default::default() }), vec![tp![TokenType::ExpansionFormStart], tp![TokenType::RawText, "one.two"], tp![TokenType::RawText, "three"], tp![TokenType::ExpansionCaseValue, "=4"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "four "], tp![TokenType::Interpolation, "{{", "a", "}}"], tp![TokenType::Text, ""], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionFormEnd], tp![TokenType::Eof]]);
            }

            #[test]
            fn should_parse_nested_expansion_forms() {
                assert_eq!(tokenize_and_humanize_parts_with_options("{one.two, three, =4 { {xx, yy, =x {one}} }}", &TokenizeOptions { tokenize_expansion_forms: Some(true), ..Default::default() }), vec![tp![TokenType::ExpansionFormStart], tp![TokenType::RawText, "one.two"], tp![TokenType::RawText, "three"], tp![TokenType::ExpansionCaseValue, "=4"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::ExpansionFormStart], tp![TokenType::RawText, "xx"], tp![TokenType::RawText, "yy"], tp![TokenType::ExpansionCaseValue, "=x"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "one"], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionFormEnd], tp![TokenType::Text, " "], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionFormEnd], tp![TokenType::Eof]]);
            }

            mod line_ending_normalization {
                use super::*;

                mod escapedstring_true {
                    use super::*;

                    #[test]
                    fn should_normalize_line_endings_in_expansion_forms_if_i18nnormalizelineendingsinicus_is_true() {
                        let result = tokenize_without_errors("{\r\n    messages.length,\r\n    plural,\r\n    =0 {You have \r\nno\r\n messages}\r\n    =1 {One {{message}}}}\r\n", &TokenizeOptions { tokenize_expansion_forms: Some(true), escaped_string: Some(true), i18n_normalize_line_endings_in_icus: Some(true), ..Default::default() });
                        assert_eq!(humanize_parts(&result.tokens), vec![tp![TokenType::ExpansionFormStart], tp![TokenType::RawText, "\n    messages.length"], tp![TokenType::RawText, "plural"], tp![TokenType::ExpansionCaseValue, "=0"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "You have \nno\n messages"], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionCaseValue, "=1"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "One "], tp![TokenType::Interpolation, "{{", "message", "}}"], tp![TokenType::Text, ""], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionFormEnd], tp![TokenType::Text, "\n"], tp![TokenType::Eof]]);
                        assert_eq!(result.non_normalized_icu_expressions, vec![]);
                    }

                    #[test]
                    fn should_not_normalize_line_endings_in_icu_expressions_when_i18nnormalizelineendingsinicus_is_not_defined() {
                        let result = tokenize_without_errors("{\r\n    messages.length,\r\n    plural,\r\n    =0 {You have \r\nno\r\n messages}\r\n    =1 {One {{message}}}}\r\n", &TokenizeOptions { tokenize_expansion_forms: Some(true), escaped_string: Some(true), ..Default::default() });
                        assert_eq!(humanize_parts(&result.tokens), vec![tp![TokenType::ExpansionFormStart], tp![TokenType::RawText, "\r\n    messages.length"], tp![TokenType::RawText, "plural"], tp![TokenType::ExpansionCaseValue, "=0"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "You have \nno\n messages"], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionCaseValue, "=1"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "One "], tp![TokenType::Interpolation, "{{", "message", "}}"], tp![TokenType::Text, ""], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionFormEnd], tp![TokenType::Text, "\n"], tp![TokenType::Eof]]);
                        assert_eq!(result.non_normalized_icu_expressions.len(), 1);
                        assert_eq!(result.non_normalized_icu_expressions[0].source_span.to_string(), "\r\n    messages.length");
                    }

                    #[test]
                    fn should_not_normalize_line_endings_in_nested_expansion_forms_when_i18nnormalizelineendingsinicus_is_not_defined() {
                        let result = tokenize_without_errors("{\r\n  messages.length, plural,\r\n  =0 { zero \r\n       {\r\n         p.gender, select,\r\n         male {m}\r\n       }\r\n     }\r\n}", &TokenizeOptions { tokenize_expansion_forms: Some(true), escaped_string: Some(true), ..Default::default() });
                        assert_eq!(humanize_parts(&result.tokens), vec![tp![TokenType::ExpansionFormStart], tp![TokenType::RawText, "\r\n  messages.length"], tp![TokenType::RawText, "plural"], tp![TokenType::ExpansionCaseValue, "=0"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "zero \n       "], tp![TokenType::ExpansionFormStart], tp![TokenType::RawText, "\r\n         p.gender"], tp![TokenType::RawText, "select"], tp![TokenType::ExpansionCaseValue, "male"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "m"], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionFormEnd], tp![TokenType::Text, "\n     "], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionFormEnd], tp![TokenType::Eof]]);
                        assert_eq!(result.non_normalized_icu_expressions.len(), 2);
                        assert_eq!(result.non_normalized_icu_expressions[0].source_span.to_string(), "\r\n  messages.length");
                        assert_eq!(result.non_normalized_icu_expressions[1].source_span.to_string(), "\r\n         p.gender");
                    }

                }

                mod escapedstring_false {
                    use super::*;

                    #[test]
                    fn should_normalize_line_endings_in_expansion_forms_if_i18nnormalizelineendingsinicus_is_true() {
                        let result = tokenize_without_errors("{\r\n    messages.length,\r\n    plural,\r\n    =0 {You have \r\nno\r\n messages}\r\n    =1 {One {{message}}}}\r\n", &TokenizeOptions { tokenize_expansion_forms: Some(true), escaped_string: Some(false), i18n_normalize_line_endings_in_icus: Some(true), ..Default::default() });
                        assert_eq!(humanize_parts(&result.tokens), vec![tp![TokenType::ExpansionFormStart], tp![TokenType::RawText, "\n    messages.length"], tp![TokenType::RawText, "plural"], tp![TokenType::ExpansionCaseValue, "=0"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "You have \nno\n messages"], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionCaseValue, "=1"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "One "], tp![TokenType::Interpolation, "{{", "message", "}}"], tp![TokenType::Text, ""], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionFormEnd], tp![TokenType::Text, "\n"], tp![TokenType::Eof]]);
                        assert_eq!(result.non_normalized_icu_expressions, vec![]);
                    }

                    #[test]
                    fn should_not_normalize_line_endings_in_icu_expressions_when_i18nnormalizelineendingsinicus_is_not_defined_escapedstring_false() {
                        let result = tokenize_without_errors("{\r\n    messages.length,\r\n    plural,\r\n    =0 {You have \r\nno\r\n messages}\r\n    =1 {One {{message}}}}\r\n", &TokenizeOptions { tokenize_expansion_forms: Some(true), escaped_string: Some(false), ..Default::default() });
                        assert_eq!(humanize_parts(&result.tokens), vec![tp![TokenType::ExpansionFormStart], tp![TokenType::RawText, "\r\n    messages.length"], tp![TokenType::RawText, "plural"], tp![TokenType::ExpansionCaseValue, "=0"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "You have \nno\n messages"], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionCaseValue, "=1"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "One "], tp![TokenType::Interpolation, "{{", "message", "}}"], tp![TokenType::Text, ""], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionFormEnd], tp![TokenType::Text, "\n"], tp![TokenType::Eof]]);
                        assert_eq!(result.non_normalized_icu_expressions.len(), 1);
                        assert_eq!(result.non_normalized_icu_expressions[0].source_span.to_string(), "\r\n    messages.length");
                    }

                    #[test]
                    fn should_not_normalize_line_endings_in_nested_expansion_forms_when_i18nnormalizelineendingsinicus_is_not_defined() {
                        let result = tokenize_without_errors("{\r\n  messages.length, plural,\r\n  =0 { zero \r\n       {\r\n         p.gender, select,\r\n         male {m}\r\n       }\r\n     }\r\n}", &TokenizeOptions { tokenize_expansion_forms: Some(true), ..Default::default() });
                        assert_eq!(humanize_parts(&result.tokens), vec![tp![TokenType::ExpansionFormStart], tp![TokenType::RawText, "\r\n  messages.length"], tp![TokenType::RawText, "plural"], tp![TokenType::ExpansionCaseValue, "=0"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "zero \n       "], tp![TokenType::ExpansionFormStart], tp![TokenType::RawText, "\r\n         p.gender"], tp![TokenType::RawText, "select"], tp![TokenType::ExpansionCaseValue, "male"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "m"], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionFormEnd], tp![TokenType::Text, "\n     "], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionFormEnd], tp![TokenType::Eof]]);
                        assert_eq!(result.non_normalized_icu_expressions.len(), 2);
                        assert_eq!(result.non_normalized_icu_expressions[0].source_span.to_string(), "\r\n  messages.length");
                        assert_eq!(result.non_normalized_icu_expressions[1].source_span.to_string(), "\r\n         p.gender");
                    }

                }

            }

        }

        mod errors {
            use super::*;

            #[test]
            fn should_report_unescaped_on_error() {
                assert_eq!(tokenize_and_humanize_errors_with_options("<p>before { after</p>", &TokenizeOptions { tokenize_expansion_forms: Some(true), ..Default::default() }), vec![("Unexpected character \"EOF\" (Do you have an unescaped \"{\" in your template? Use \"{{ '{' }}\") to escape it.)".to_string(), "0:21".to_string())]);
            }

            #[test]
            fn should_report_unescaped_as_an_error_even_after_a_prematurely_terminated_interpolation() {
                assert_eq!(tokenize_and_humanize_errors_with_options("<code>{{b}<!---->}</code><pre>import {a} from 'a';</pre>", &TokenizeOptions { tokenize_expansion_forms: Some(true), ..Default::default() }), vec![("Unexpected character \"EOF\" (Do you have an unescaped \"{\" in your template? Use \"{{ '{' }}\") to escape it.)".to_string(), "0:56".to_string())]);
            }

            #[test]
            fn should_include_2_lines_of_context_in_message() {
                let src = "111\n222\n333\nE\n444\n555\n666\n";
                let file = std::sync::Arc::new(ParseSourceFile::new(src, "file://"));
                let location = ParseLocation::new(std::sync::Arc::clone(&file), 12, 123, 456);
                let span = ParseSourceSpan::new(location.clone(), location);
                let error = ParseError::new(span, "**ERROR**");
                assert_eq!(
                    error.to_string(),
                    "**ERROR** (\"\n222\n333\n[ERROR ->]E\n444\n555\n\"): file://@123:456"
                );
            }

        }

        mod unicode_characters {
            use super::*;

            #[test]
            fn should_support_unicode_characters() {
                assert_eq!(tokenize_and_humanize_source_spans("<p>İ</p>"), vec![(TokenType::TagOpenStart, "<p".to_string()), (TokenType::TagOpenEnd, ">".to_string()), (TokenType::Text, "İ".to_string()), (TokenType::TagClose, "</p>".to_string()), (TokenType::Eof, String::new())]);
            }

        }

        mod processing_escaped_strings {
            use super::*;

            #[test]
            fn should_unescape_standard_escape_sequences() {
                assert_eq!(tokenize_and_humanize_parts_with_options("\\' \\' \\'", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "' ' '"], tp![TokenType::Eof]]);
                assert_eq!(tokenize_and_humanize_parts_with_options("\\\" \\\" \\\"", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "\" \" \""], tp![TokenType::Eof]]);
                assert_eq!(tokenize_and_humanize_parts_with_options("\\` \\` \\`", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "` ` `"], tp![TokenType::Eof]]);
                assert_eq!(tokenize_and_humanize_parts_with_options("\\\\ \\\\ \\\\", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "\\ \\ \\"], tp![TokenType::Eof]]);
                assert_eq!(tokenize_and_humanize_parts_with_options("\\n \\n \\n", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "\n \n \n"], tp![TokenType::Eof]]);
                assert_eq!(tokenize_and_humanize_parts_with_options("\\r{{\\r}}\\r", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "\n"], tp![TokenType::Interpolation, "{{", "\n", "}}"], tp![TokenType::Text, "\n"], tp![TokenType::Eof]]);
                assert_eq!(tokenize_and_humanize_parts_with_options("\\v \\v \\v", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "\u{000B} \u{000B} \u{000B}"], tp![TokenType::Eof]]);
                assert_eq!(tokenize_and_humanize_parts_with_options("\\t \\t \\t", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "\t \t \t"], tp![TokenType::Eof]]);
                assert_eq!(tokenize_and_humanize_parts_with_options("\\b \\b \\b", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "\u{0008} \u{0008} \u{0008}"], tp![TokenType::Eof]]);
                assert_eq!(tokenize_and_humanize_parts_with_options("\\f \\f \\f", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "\u{000C} \u{000C} \u{000C}"], tp![TokenType::Eof]]);
                assert_eq!(tokenize_and_humanize_parts_with_options("\\' \\\" \\` \\\\ \\n \\r \\v \\t \\b \\f", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "' \" ` \\ \n \n \u{000B} \t \u{0008} \u{000C}"], tp![TokenType::Eof]]);
            }

            #[test]
            fn should_unescape_null_sequences() {
                assert_eq!(tokenize_and_humanize_parts_with_options("\\0", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Eof]]);
                assert_eq!(tokenize_and_humanize_parts_with_options("\\09", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Eof]]);
            }

            #[test]
            fn should_unescape_octal_sequences() {
                assert_eq!(tokenize_and_humanize_parts_with_options("\\001 \\01 \\1 \\12 \\223 \\19 \\2234 \\999", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "\u{0001} \u{0001} \u{0001} \n \u{0093} \u{0001}9 \u{0093}4 999"], tp![TokenType::Eof]]);
            }

            #[test]
            fn should_unescape_hex_sequences() {
                assert_eq!(tokenize_and_humanize_parts_with_options("\\x12 \\x4F \\xDC", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "\u{0012} O Ü"], tp![TokenType::Eof]]);
            }

            #[test]
            fn should_report_an_error_on_an_invalid_hex_sequence() {
                assert_eq!(tokenize_and_humanize_errors_with_options("\\xGG", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![("Invalid hexadecimal escape sequence".to_string(), "0:2".to_string())]);
                assert_eq!(tokenize_and_humanize_errors_with_options("abc \\x xyz", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![("Invalid hexadecimal escape sequence".to_string(), "0:6".to_string())]);
                assert_eq!(tokenize_and_humanize_errors_with_options("abc\\x", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![("Unexpected character \"EOF\"".to_string(), "0:5".to_string())]);
            }

            #[test]
            fn should_unescape_fixed_length_unicode_sequences() {
                assert_eq!(tokenize_and_humanize_parts_with_options("\\u0123 \\uABCD", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "ģ ꯍ"], tp![TokenType::Eof]]);
            }

            #[test]
            fn should_error_on_an_invalid_fixed_length_unicode_sequence() {
                assert_eq!(tokenize_and_humanize_errors_with_options("\\uGGGG", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![("Invalid hexadecimal escape sequence".to_string(), "0:2".to_string())]);
            }

            #[test]
            fn should_unescape_variable_length_unicode_sequences() {
                assert_eq!(tokenize_and_humanize_parts_with_options("\\u{01} \\u{ABC} \\u{1234} \\u{123AB}", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "\u{0001} ઼ ሴ 𒎫"], tp![TokenType::Eof]]);
            }

            #[test]
            fn should_error_on_an_invalid_variable_length_unicode_sequence() {
                assert_eq!(tokenize_and_humanize_errors_with_options("\\u{GG}", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![("Invalid hexadecimal escape sequence".to_string(), "0:3".to_string())]);
            }

            #[test]
            fn should_unescape_line_continuations() {
                assert_eq!(tokenize_and_humanize_parts_with_options("abc\\\ndef", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "abcdef"], tp![TokenType::Eof]]);
                assert_eq!(tokenize_and_humanize_parts_with_options("\\\nx\\\ny\\\n", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "xy"], tp![TokenType::Eof]]);
            }

            #[test]
            fn should_remove_backslash_from_non_escape_sequences() {
                assert_eq!(tokenize_and_humanize_parts_with_options("a g ~", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "a g ~"], tp![TokenType::Eof]]);
            }

            #[test]
            fn should_unescape_sequences_in_plain_text() {
                assert_eq!(tokenize_and_humanize_parts_with_options("abc\ndef\\nghi\\tjkl\\`\\'\\\"mno", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "abc\ndef\nghi\tjkl`'\"mno"], tp![TokenType::Eof]]);
            }

            #[test]
            fn should_unescape_sequences_in_raw_text() {
                assert_eq!(tokenize_and_humanize_parts_with_options("<script>abc\ndef\\nghi\\tjkl\\`\\'\\\"mno</script>", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::TagOpenStart, "", "script"], tp![TokenType::TagOpenEnd], tp![TokenType::RawText, "abc\ndef\nghi\tjkl`'\"mno"], tp![TokenType::TagClose, "", "script"], tp![TokenType::Eof]]);
            }

            #[test]
            fn should_unescape_sequences_in_escapable_raw_text() {
                assert_eq!(tokenize_and_humanize_parts_with_options("<title>abc\ndef\\nghi\\tjkl\\`\\'\\\"mno</title>", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::TagOpenStart, "", "title"], tp![TokenType::TagOpenEnd], tp![TokenType::EscapableRawText, "abc\ndef\nghi\tjkl`'\"mno"], tp![TokenType::TagClose, "", "title"], tp![TokenType::Eof]]);
            }

            #[test]
            fn should_parse_over_escape_sequences_in_tag_definitions() {
                assert_eq!(tokenize_and_humanize_parts_with_options("<t a=\\\"b\\\" \\n c=\\'d\\'>", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::TagOpenStart, "", "t"], tp![TokenType::AttrName, "", "a"], tp![TokenType::AttrQuote, "\""], tp![TokenType::AttrValueText, "b"], tp![TokenType::AttrQuote, "\""], tp![TokenType::AttrName, "", "c"], tp![TokenType::AttrQuote, "'"], tp![TokenType::AttrValueText, "d"], tp![TokenType::AttrQuote, "'"], tp![TokenType::TagOpenEnd], tp![TokenType::Eof]]);
            }

            #[test]
            fn should_parse_over_escaped_new_line_in_tag_definitions() {
                let text = "<t\\n></t>";
                assert_eq!(tokenize_and_humanize_parts_with_options(text, &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::TagOpenStart, "", "t"], tp![TokenType::TagOpenEnd], tp![TokenType::TagClose, "", "t"], tp![TokenType::Eof]]);
            }

            #[test]
            fn should_parse_over_escaped_characters_in_tag_definitions() {
                let text = "<t\u{0013}></t>";
                assert_eq!(tokenize_and_humanize_parts_with_options(text, &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::TagOpenStart, "", "t"], tp![TokenType::TagOpenEnd], tp![TokenType::TagClose, "", "t"], tp![TokenType::Eof]]);
            }

            #[test]
            fn should_unescape_characters_in_tag_names() {
                let text = "<t\\x64></t\\x64>";
                assert_eq!(tokenize_and_humanize_parts_with_options(text, &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::TagOpenStart, "", "td"], tp![TokenType::TagOpenEnd], tp![TokenType::TagClose, "", "td"], tp![TokenType::Eof]]);
                assert_eq!(tokenize_and_humanize_source_spans_with_options(text, &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![(TokenType::TagOpenStart, "<t\\x64".to_string()), (TokenType::TagOpenEnd, ">".to_string()), (TokenType::TagClose, "</t\\x64>".to_string()), (TokenType::Eof, String::new())]);
            }

            #[test]
            fn should_unescape_characters_in_attributes() {
                let text = "<t \\x64=\"\\x65\"></t>";
                assert_eq!(tokenize_and_humanize_parts_with_options(text, &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::TagOpenStart, "", "t"], tp![TokenType::AttrName, "", "d"], tp![TokenType::AttrQuote, "\""], tp![TokenType::AttrValueText, "e"], tp![TokenType::AttrQuote, "\""], tp![TokenType::TagOpenEnd], tp![TokenType::TagClose, "", "t"], tp![TokenType::Eof]]);
            }

            #[test]
            fn should_parse_over_escaped_new_line_in_attribute_values() {
                let text = "<t a=b\\n></t>";
                assert_eq!(tokenize_and_humanize_parts_with_options(text, &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::TagOpenStart, "", "t"], tp![TokenType::AttrName, "", "a"], tp![TokenType::AttrValueText, "b"], tp![TokenType::TagOpenEnd], tp![TokenType::TagClose, "", "t"], tp![TokenType::Eof]]);
            }

            #[test]
            fn should_tokenize_the_correct_span_when_there_are_escape_sequences() {
                let text = "selector: \"app-root\",\ntemplate: \"line 1\\n\\\"line 2\\\"\\nline 3\",\ninputs: []";
                let range = LexerRange { start_pos: 33, start_line: 1, start_col: 10, end_pos: 59 };
                assert_eq!(tokenize_and_humanize_parts_with_options(text, &TokenizeOptions { range: Some(range), escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "line 1\n\"line 2\"\nline 3"], tp![TokenType::Eof]]);
                assert_eq!(tokenize_and_humanize_source_spans_with_options(text, &TokenizeOptions { range: Some(range), escaped_string: Some(true), ..Default::default() }), vec![(TokenType::Text, "line 1\\n\\\"line 2\\\"\\nline 3".to_string()), (TokenType::Eof, String::new())]);
            }

            #[test]
            fn should_account_for_escape_sequences_when_computing_source_spans() {
                let text = "<t>line 1</t>\n<t>line 2</t>\\n<t>line 3\\\n</t>";
                assert_eq!(tokenize_and_humanize_parts_with_options(text, &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::TagOpenStart, "", "t"], tp![TokenType::TagOpenEnd], tp![TokenType::Text, "line 1"], tp![TokenType::TagClose, "", "t"], tp![TokenType::Text, "\n"], tp![TokenType::TagOpenStart, "", "t"], tp![TokenType::TagOpenEnd], tp![TokenType::Text, "line 2"], tp![TokenType::TagClose, "", "t"], tp![TokenType::Text, "\n"], tp![TokenType::TagOpenStart, "", "t"], tp![TokenType::TagOpenEnd], tp![TokenType::Text, "line 3"], tp![TokenType::TagClose, "", "t"], tp![TokenType::Eof]]);
                assert_eq!(tokenize_and_humanize_line_column_with_options(text, &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![(TokenType::TagOpenStart, "0:0".to_string()), (TokenType::TagOpenEnd, "0:2".to_string()), (TokenType::Text, "0:3".to_string()), (TokenType::TagClose, "0:9".to_string()), (TokenType::Text, "0:13".to_string()), (TokenType::TagOpenStart, "1:0".to_string()), (TokenType::TagOpenEnd, "1:2".to_string()), (TokenType::Text, "1:3".to_string()), (TokenType::TagClose, "1:9".to_string()), (TokenType::Text, "1:13".to_string()), (TokenType::TagOpenStart, "1:15".to_string()), (TokenType::TagOpenEnd, "1:17".to_string()), (TokenType::Text, "1:18".to_string()), (TokenType::TagClose, "2:0".to_string()), (TokenType::Eof, "2:4".to_string())]);
                assert_eq!(tokenize_and_humanize_source_spans_with_options(text, &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![(TokenType::TagOpenStart, "<t".to_string()), (TokenType::TagOpenEnd, ">".to_string()), (TokenType::Text, "line 1".to_string()), (TokenType::TagClose, "</t>".to_string()), (TokenType::Text, "\n".to_string()), (TokenType::TagOpenStart, "<t".to_string()), (TokenType::TagOpenEnd, ">".to_string()), (TokenType::Text, "line 2".to_string()), (TokenType::TagClose, "</t>".to_string()), (TokenType::Text, "\\n".to_string()), (TokenType::TagOpenStart, "<t".to_string()), (TokenType::TagOpenEnd, ">".to_string()), (TokenType::Text, "line 3\\\n".to_string()), (TokenType::TagClose, "</t>".to_string()), (TokenType::Eof, String::new())]);
            }

        }

    }

    mod at_let_declarations {
        use super::*;

        #[test]
        fn should_parse_a_at_let_declaration() {
            assert_eq!(tokenize_and_humanize_parts("@let foo = 123 + 456;"), vec![tp![TokenType::LetStart, "foo"], tp![TokenType::LetValue, "123 + 456"], tp![TokenType::LetEnd], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_at_let_declarations_with_arbitrary_number_of_spaces() {
            let expected = vec![tp![TokenType::LetStart, "foo"], tp![TokenType::LetValue, "123 + 456"], tp![TokenType::LetEnd], tp![TokenType::Eof]];
            assert_eq!(tokenize_and_humanize_parts("@let               foo       =          123 + 456;"), expected.clone());
            assert_eq!(tokenize_and_humanize_parts("@let foo=123 + 456;"), expected.clone());
            assert_eq!(tokenize_and_humanize_parts("@let foo =123 + 456;"), expected.clone());
            assert_eq!(tokenize_and_humanize_parts("@let foo=   123 + 456;"), expected.clone());
        }

        #[test]
        fn should_parse_a_at_let_declaration_with_newlines_before_after_its_name() {
            let expected = vec![tp![TokenType::LetStart, "foo"], tp![TokenType::LetValue, "123"], tp![TokenType::LetEnd], tp![TokenType::Eof]];
            assert_eq!(tokenize_and_humanize_parts("@let\nfoo = 123;"), expected.clone());
            assert_eq!(tokenize_and_humanize_parts("@let    \nfoo = 123;"), expected.clone());
            assert_eq!(tokenize_and_humanize_parts("@let    \n              foo = 123;"), expected.clone());
            assert_eq!(tokenize_and_humanize_parts("@let foo\n= 123;"), expected.clone());
            assert_eq!(tokenize_and_humanize_parts("@let foo\n       = 123;"), expected.clone());
            assert_eq!(tokenize_and_humanize_parts("@let foo   \n   = 123;"), expected.clone());
            assert_eq!(tokenize_and_humanize_parts("@let  \n   foo   \n   = 123;"), expected.clone());
        }

        #[test]
        fn should_parse_a_at_let_declaration_with_new_lines_in_its_value() {
            assert_eq!(tokenize_and_humanize_parts("@let foo = \n123 + \n 456 + \n789\n;"), vec![tp![TokenType::LetStart, "foo"], tp![TokenType::LetValue, "123 + \n 456 + \n789\n"], tp![TokenType::LetEnd], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_a_at_let_declaration_inside_of_a_block() {
            assert_eq!(tokenize_and_humanize_parts("@defer {@let foo = 123 + 456;}"), vec![tp![TokenType::BlockOpenStart, "defer"], tp![TokenType::BlockOpenEnd], tp![TokenType::LetStart, "foo"], tp![TokenType::LetValue, "123 + 456"], tp![TokenType::LetEnd], tp![TokenType::BlockClose], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_at_let_declaration_using_semicolon_inside_of_a_string() {
            assert_eq!(tokenize_and_humanize_parts("@let foo = 'a; b';"), vec![tp![TokenType::LetStart, "foo"], tp![TokenType::LetValue, "'a; b'"], tp![TokenType::LetEnd], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_parts("@let foo = \"';'\";"), vec![tp![TokenType::LetStart, "foo"], tp![TokenType::LetValue, "\"';'\""], tp![TokenType::LetEnd], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_at_let_declaration_using_escaped_quotes_in_a_string() {
            let markup = "@let foo = '\\';\\'' + \"\\\",\";";
            assert_eq!(tokenize_and_humanize_parts(markup), vec![tp![TokenType::LetStart, "foo"], tp![TokenType::LetValue, "'\\';\\'' + \"\\\",\""], tp![TokenType::LetEnd], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_at_let_declaration_using_function_calls_in_its_value() {
            let markup = "@let foo = fn(a, b) + fn2(c, d, e);";
            assert_eq!(tokenize_and_humanize_parts(markup), vec![tp![TokenType::LetStart, "foo"], tp![TokenType::LetValue, "fn(a, b) + fn2(c, d, e)"], tp![TokenType::LetEnd], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_at_let_declarations_using_array_literals_in_their_value() {
            assert_eq!(tokenize_and_humanize_parts("@let foo = [1, 2, 3];"), vec![tp![TokenType::LetStart, "foo"], tp![TokenType::LetValue, "[1, 2, 3]"], tp![TokenType::LetEnd], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_parts("@let foo = [0, [foo[1]], 3];"), vec![tp![TokenType::LetStart, "foo"], tp![TokenType::LetValue, "[0, [foo[1]], 3]"], tp![TokenType::LetEnd], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_at_let_declarations_using_object_literals() {
            assert_eq!(tokenize_and_humanize_parts("@let foo = {a: 1, b: {c: something + 2}};"), vec![tp![TokenType::LetStart, "foo"], tp![TokenType::LetValue, "{a: 1, b: {c: something + 2}}"], tp![TokenType::LetEnd], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_parts("@let foo = {};"), vec![tp![TokenType::LetStart, "foo"], tp![TokenType::LetValue, "{}"], tp![TokenType::LetEnd], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_parts("@let foo = {foo: \";\"};"), vec![tp![TokenType::LetStart, "foo"], tp![TokenType::LetValue, "{foo: \";\"}"], tp![TokenType::LetEnd], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_a_at_let_declaration_containing_complex_expression() {
            let markup = "@let foo = fn({a: 1, b: [otherFn([{c: \";\"}], 321, {d: [',']})]});";
            assert_eq!(tokenize_and_humanize_parts(markup), vec![tp![TokenType::LetStart, "foo"], tp![TokenType::LetValue, "fn({a: 1, b: [otherFn([{c: \";\"}], 321, {d: [',']})]})"], tp![TokenType::LetEnd], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_handle_at_let_declaration_with_invalid_syntax_in_the_value() {
            assert_eq!(tokenize_and_humanize_errors("@let foo = \";"), vec![("Unexpected character \"EOF\"".to_string(), "0:13".to_string())]);
            assert_eq!(tokenize_and_humanize_parts("@let foo = {a: 1,;"), vec![tp![TokenType::LetStart, "foo"], tp![TokenType::LetValue, "{a: 1,"], tp![TokenType::LetEnd], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_parts("@let foo = [1, ;"), vec![tp![TokenType::LetStart, "foo"], tp![TokenType::LetValue, "[1, "], tp![TokenType::LetEnd], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_parts("@let foo = fn(;"), vec![tp![TokenType::LetStart, "foo"], tp![TokenType::LetValue, "fn("], tp![TokenType::LetEnd], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_a_at_let_declaration_without_a_value() {
            assert_eq!(tokenize_and_humanize_parts("@let foo =;"), vec![tp![TokenType::LetStart, "foo"], tp![TokenType::LetValue, ""], tp![TokenType::LetEnd], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_handle_no_space_after_at_let() {
            assert_eq!(tokenize_and_humanize_parts("@letFoo = 123;"), vec![tp![TokenType::IncompleteLet, "@let"], tp![TokenType::Text, "Foo = 123;"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_handle_unsupported_characters_in_the_name_of_at_let() {
            assert_eq!(tokenize_and_humanize_parts("@let foo\\bar = 123;"), vec![tp![TokenType::IncompleteLet, "foo"], tp![TokenType::Text, "\\bar = 123;"], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_parts("@let #foo = 123;"), vec![tp![TokenType::IncompleteLet, ""], tp![TokenType::Text, "#foo = 123;"], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_parts("@let foo\nbar = 123;"), vec![tp![TokenType::IncompleteLet, "foo"], tp![TokenType::Text, "bar = 123;"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_handle_digits_in_the_name_of_an_at_let() {
            assert_eq!(tokenize_and_humanize_parts("@let a123 = foo;"), vec![tp![TokenType::LetStart, "a123"], tp![TokenType::LetValue, "foo"], tp![TokenType::LetEnd], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_parts("@let 123a = 123;"), vec![tp![TokenType::IncompleteLet, ""], tp![TokenType::Text, "123a = 123;"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_handle_an_at_let_declaration_without_an_ending_token() {
            assert_eq!(tokenize_and_humanize_parts("@let foo = 123 + 456"), vec![tp![TokenType::IncompleteLet, "foo"], tp![TokenType::LetValue, "123 + 456"], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_parts("@let foo = 123 + 456                  "), vec![tp![TokenType::IncompleteLet, "foo"], tp![TokenType::LetValue, "123 + 456                  "], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_parts("@let foo = 123, bar = 456"), vec![tp![TokenType::IncompleteLet, "foo"], tp![TokenType::LetValue, "123, bar = 456"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_not_parse_at_let_inside_an_interpolation() {
            assert_eq!(tokenize_and_humanize_parts("{{ @let foo = 123; }}"), vec![tp![TokenType::Text, ""], tp![TokenType::Interpolation, "{{", " @let foo = 123; ", "}}"], tp![TokenType::Text, ""], tp![TokenType::Eof]]);
        }

    }

    mod attributes {
        use super::*;

        #[test]
        fn should_parse_attributes_without_prefix() {
            assert_eq!(tokenize_and_humanize_parts("<t a>"), vec![tp![TokenType::TagOpenStart, "", "t"], tp![TokenType::AttrName, "", "a"], tp![TokenType::TagOpenEnd], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_attributes_with_interpolation() {
            assert_eq!(tokenize_and_humanize_parts("<t a=\"{{v}}\" b=\"s{{m}}e\" c=\"s{{m//c}}e\">"), vec![tp![TokenType::TagOpenStart, "", "t"], tp![TokenType::AttrName, "", "a"], tp![TokenType::AttrQuote, "\""], tp![TokenType::AttrValueText, ""], tp![TokenType::AttrValueInterpolation, "{{", "v", "}}"], tp![TokenType::AttrValueText, ""], tp![TokenType::AttrQuote, "\""], tp![TokenType::AttrName, "", "b"], tp![TokenType::AttrQuote, "\""], tp![TokenType::AttrValueText, "s"], tp![TokenType::AttrValueInterpolation, "{{", "m", "}}"], tp![TokenType::AttrValueText, "e"], tp![TokenType::AttrQuote, "\""], tp![TokenType::AttrName, "", "c"], tp![TokenType::AttrQuote, "\""], tp![TokenType::AttrValueText, "s"], tp![TokenType::AttrValueInterpolation, "{{", "m//c", "}}"], tp![TokenType::AttrValueText, "e"], tp![TokenType::AttrQuote, "\""], tp![TokenType::TagOpenEnd], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_end_interpolation_on_an_unescaped_matching_quote() {
            assert_eq!(tokenize_and_humanize_parts("<t a=\"{{ a \\\" ' b \">"), vec![tp![TokenType::TagOpenStart, "", "t"], tp![TokenType::AttrName, "", "a"], tp![TokenType::AttrQuote, "\""], tp![TokenType::AttrValueText, ""], tp![TokenType::AttrValueInterpolation, "{{", " a \\\" ' b "], tp![TokenType::AttrValueText, ""], tp![TokenType::AttrQuote, "\""], tp![TokenType::TagOpenEnd], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_parts("<t a='{{ a \" \\' b '>"), vec![tp![TokenType::TagOpenStart, "", "t"], tp![TokenType::AttrName, "", "a"], tp![TokenType::AttrQuote, "'"], tp![TokenType::AttrValueText, ""], tp![TokenType::AttrValueInterpolation, "{{", " a \" \\' b "], tp![TokenType::AttrValueText, ""], tp![TokenType::AttrQuote, "'"], tp![TokenType::TagOpenEnd], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_attributes_with_prefix() {
            assert_eq!(tokenize_and_humanize_parts("<t ns1:a>"), vec![tp![TokenType::TagOpenStart, "", "t"], tp![TokenType::AttrName, "ns1", "a"], tp![TokenType::TagOpenEnd], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_attributes_whose_prefix_is_not_valid() {
            assert_eq!(tokenize_and_humanize_parts("<t (ns1:a)>"), vec![tp![TokenType::TagOpenStart, "", "t"], tp![TokenType::AttrName, "", "(ns1:a)"], tp![TokenType::TagOpenEnd], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_not_treat_a_leading_colon_as_a_namespace_prefix_separator() {
            assert_eq!(tokenize_and_humanize_parts("<t :a ::b :[c]>"), vec![tp![TokenType::TagOpenStart, "", "t"], tp![TokenType::AttrName, "", ":a"], tp![TokenType::AttrName, "", "::b"], tp![TokenType::AttrName, "", ":[c]"], tp![TokenType::TagOpenEnd], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_attributes_with_single_quote_value() {
            assert_eq!(tokenize_and_humanize_parts("<t a='b'>"), vec![tp![TokenType::TagOpenStart, "", "t"], tp![TokenType::AttrName, "", "a"], tp![TokenType::AttrQuote, "'"], tp![TokenType::AttrValueText, "b"], tp![TokenType::AttrQuote, "'"], tp![TokenType::TagOpenEnd], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_attributes_with_double_quote_value() {
            assert_eq!(tokenize_and_humanize_parts("<t a=\"b\">"), vec![tp![TokenType::TagOpenStart, "", "t"], tp![TokenType::AttrName, "", "a"], tp![TokenType::AttrQuote, "\""], tp![TokenType::AttrValueText, "b"], tp![TokenType::AttrQuote, "\""], tp![TokenType::TagOpenEnd], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_attributes_with_unquoted_value() {
            assert_eq!(tokenize_and_humanize_parts("<t a=b>"), vec![tp![TokenType::TagOpenStart, "", "t"], tp![TokenType::AttrName, "", "a"], tp![TokenType::AttrValueText, "b"], tp![TokenType::TagOpenEnd], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_attributes_with_unquoted_interpolation_value() {
            assert_eq!(tokenize_and_humanize_parts("<a a={{link.text}}>"), vec![tp![TokenType::TagOpenStart, "", "a"], tp![TokenType::AttrName, "", "a"], tp![TokenType::AttrValueText, ""], tp![TokenType::AttrValueInterpolation, "{{", "link.text", "}}"], tp![TokenType::AttrValueText, ""], tp![TokenType::TagOpenEnd], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_bound_inputs_with_expressions_containing_newlines() {
            assert_eq!(tokenize_and_humanize_parts("<app-component\n        [attr]=\"[\n        {text: 'some text',url:'//www.google.com'},\n        {text:'other text',url:'//www.google.com'}]\">"), vec![tp![TokenType::TagOpenStart, "", "app-component"], tp![TokenType::AttrName, "", "[attr]"], tp![TokenType::AttrQuote, "\""], tp![TokenType::AttrValueText, "[\n        {text: 'some text',url:'//www.google.com'},\n        {text:'other text',url:'//www.google.com'}]"], tp![TokenType::AttrQuote, "\""], tp![TokenType::TagOpenEnd], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_attributes_with_empty_quoted_value() {
            assert_eq!(tokenize_and_humanize_parts("<t a=\"\">"), vec![tp![TokenType::TagOpenStart, "", "t"], tp![TokenType::AttrName, "", "a"], tp![TokenType::AttrQuote, "\""], tp![TokenType::AttrValueText, ""], tp![TokenType::AttrQuote, "\""], tp![TokenType::TagOpenEnd], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_allow_whitespace() {
            assert_eq!(tokenize_and_humanize_parts("<t a = b >"), vec![tp![TokenType::TagOpenStart, "", "t"], tp![TokenType::AttrName, "", "a"], tp![TokenType::AttrValueText, "b"], tp![TokenType::TagOpenEnd], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_attributes_with_entities_in_values() {
            assert_eq!(tokenize_and_humanize_parts("<t a=\"&#65;&#x41;\">"), vec![tp![TokenType::TagOpenStart, "", "t"], tp![TokenType::AttrName, "", "a"], tp![TokenType::AttrQuote, "\""], tp![TokenType::AttrValueText, ""], tp![TokenType::EncodedEntity, "A", "&#65;"], tp![TokenType::AttrValueText, ""], tp![TokenType::EncodedEntity, "A", "&#x41;"], tp![TokenType::AttrValueText, ""], tp![TokenType::AttrQuote, "\""], tp![TokenType::TagOpenEnd], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_not_decode_entities_without_trailing_semi() {
            assert_eq!(tokenize_and_humanize_parts("<t a=\"&amp\" b=\"c&&d\">"), vec![tp![TokenType::TagOpenStart, "", "t"], tp![TokenType::AttrName, "", "a"], tp![TokenType::AttrQuote, "\""], tp![TokenType::AttrValueText, "&amp"], tp![TokenType::AttrQuote, "\""], tp![TokenType::AttrName, "", "b"], tp![TokenType::AttrQuote, "\""], tp![TokenType::AttrValueText, "c&&d"], tp![TokenType::AttrQuote, "\""], tp![TokenType::TagOpenEnd], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_attributes_with_amp_in_values() {
            assert_eq!(tokenize_and_humanize_parts("<t a=\"b && c &\">"), vec![tp![TokenType::TagOpenStart, "", "t"], tp![TokenType::AttrName, "", "a"], tp![TokenType::AttrQuote, "\""], tp![TokenType::AttrValueText, "b && c &"], tp![TokenType::AttrQuote, "\""], tp![TokenType::TagOpenEnd], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_values_with_cr_and_lf() {
            assert_eq!(tokenize_and_humanize_parts("<t a='t\ne\rs\r\nt'>"), vec![tp![TokenType::TagOpenStart, "", "t"], tp![TokenType::AttrName, "", "a"], tp![TokenType::AttrQuote, "'"], tp![TokenType::AttrValueText, "t\ne\ns\nt"], tp![TokenType::AttrQuote, "'"], tp![TokenType::TagOpenEnd], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_store_the_locations() {
            assert_eq!(tokenize_and_humanize_source_spans("<t a=b>"), vec![(TokenType::TagOpenStart, "<t".to_string()), (TokenType::AttrName, "a".to_string()), (TokenType::AttrValueText, "b".to_string()), (TokenType::TagOpenEnd, ">".to_string()), (TokenType::Eof, String::new())]);
        }

        #[test]
        fn should_report_missing_closing_single_quote() {
            assert_eq!(tokenize_and_humanize_errors("<t a='b>"), vec![("Unexpected character \"EOF\"".to_string(), "0:8".to_string())]);
        }

        #[test]
        fn should_report_missing_closing_double_quote() {
            assert_eq!(tokenize_and_humanize_errors("<t a=\"b>"), vec![("Unexpected character \"EOF\"".to_string(), "0:8".to_string())]);
        }

        #[test]
        fn should_permit_more_characters_in_square_bracketed_attributes() {
            assert_eq!(tokenize_and_humanize_parts("<foo [class.text-primary/80]=\"expr\"/>"), vec![tp![TokenType::TagOpenStart, "", "foo"], tp![TokenType::AttrName, "", "[class.text-primary/80]"], tp![TokenType::AttrQuote, "\""], tp![TokenType::AttrValueText, "expr"], tp![TokenType::AttrQuote, "\""], tp![TokenType::TagOpenEndVoid], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_parts("<foo [class.data-active:text-green-300/80]=\"expr\"/>"), vec![tp![TokenType::TagOpenStart, "", "foo"], tp![TokenType::AttrName, "", "[class.data-active:text-green-300/80]"], tp![TokenType::AttrQuote, "\""], tp![TokenType::AttrValueText, "expr"], tp![TokenType::AttrQuote, "\""], tp![TokenType::TagOpenEndVoid], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_parts("<foo [class.data-[size='large']:p-8] = \"expr\"/>"), vec![tp![TokenType::TagOpenStart, "", "foo"], tp![TokenType::AttrName, "", "[class.data-[size='large']:p-8]"], tp![TokenType::AttrQuote, "\""], tp![TokenType::AttrValueText, "expr"], tp![TokenType::AttrQuote, "\""], tp![TokenType::TagOpenEndVoid], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_parts("<foo [class.data-[size='large']:p-8]/>"), vec![tp![TokenType::TagOpenStart, "", "foo"], tp![TokenType::AttrName, "", "[class.data-[size='large']:p-8]"], tp![TokenType::TagOpenEndVoid], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_parts("<foo [class.data-[size='hello white space']]=\"expr\"/>"), vec![tp![TokenType::TagOpenStart, "", "foo"], tp![TokenType::AttrName, "", "[class.data-[size='hello white space']]"], tp![TokenType::AttrQuote, "\""], tp![TokenType::AttrValueText, "expr"], tp![TokenType::AttrQuote, "\""], tp![TokenType::TagOpenEndVoid], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_parts("<foo [class.text-primary/80]=\"expr\" [class.data-active:text-green-300/80]=\"expr2\" [class.data-[size='large']:p-8] = \"expr3\" some-attr/>"), vec![tp![TokenType::TagOpenStart, "", "foo"], tp![TokenType::AttrName, "", "[class.text-primary/80]"], tp![TokenType::AttrQuote, "\""], tp![TokenType::AttrValueText, "expr"], tp![TokenType::AttrQuote, "\""], tp![TokenType::AttrName, "", "[class.data-active:text-green-300/80]"], tp![TokenType::AttrQuote, "\""], tp![TokenType::AttrValueText, "expr2"], tp![TokenType::AttrQuote, "\""], tp![TokenType::AttrName, "", "[class.data-[size='large']:p-8]"], tp![TokenType::AttrQuote, "\""], tp![TokenType::AttrValueText, "expr3"], tp![TokenType::AttrQuote, "\""], tp![TokenType::AttrName, "", "some-attr"], tp![TokenType::TagOpenEndVoid], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_allow_mismatched_square_brackets_in_attribute_name() {
            assert_eq!(tokenize_and_humanize_parts("<foo [class.a]b]c]=\"expr\"/>"), vec![tp![TokenType::TagOpenStart, "", "foo"], tp![TokenType::AttrName, "", "[class.a]b]c]"], tp![TokenType::AttrQuote, "\""], tp![TokenType::AttrValueText, "expr"], tp![TokenType::AttrQuote, "\""], tp![TokenType::TagOpenEndVoid], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_parts("<foo [class.a[]][[]]b]][c]/>"), vec![tp![TokenType::TagOpenStart, "", "foo"], tp![TokenType::AttrName, "", "[class.a[]][[]]b]][c]"], tp![TokenType::TagOpenEndVoid], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_stop_permissive_parsing_of_square_brackets_on_new_line() {
            assert_eq!(tokenize_and_humanize_parts("<foo [class.text-\nprimary/80]=\"expr\"/>"), vec![tp![TokenType::IncompleteTagOpen, "", "foo"], tp![TokenType::AttrName, "", "[class.text-"], tp![TokenType::AttrName, "", "primary"], tp![TokenType::Text, "80]=\"expr\"/>"], tp![TokenType::Eof]]);
        }

    }

    mod closing_tags {
        use super::*;

        #[test]
        fn should_parse_closing_tags_without_prefix() {
            assert_eq!(tokenize_and_humanize_parts("</test>"), vec![tp![TokenType::TagClose, "", "test"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_closing_tags_with_prefix() {
            assert_eq!(tokenize_and_humanize_parts("</ns1:test>"), vec![tp![TokenType::TagClose, "ns1", "test"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_allow_whitespace() {
            assert_eq!(tokenize_and_humanize_parts("</ test >"), vec![tp![TokenType::TagClose, "", "test"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_store_the_locations() {
            assert_eq!(tokenize_and_humanize_source_spans("</test>"), vec![(TokenType::TagClose, "</test>".to_string()), (TokenType::Eof, String::new())]);
        }

        #[test]
        fn should_report_missing_name_after_lt_slash() {
            assert_eq!(tokenize_and_humanize_errors("</"), vec![("Unexpected character \"EOF\"".to_string(), "0:2".to_string())]);
        }

        #[test]
        fn should_report_missing_gt() {
            assert_eq!(tokenize_and_humanize_errors("</test"), vec![("Unexpected character \"EOF\"".to_string(), "0:6".to_string())]);
        }

    }

    mod entities {
        use super::*;

        #[test]
        fn should_parse_named_entities() {
            assert_eq!(tokenize_and_humanize_parts("a&amp;b"), vec![tp![TokenType::Text, "a"], tp![TokenType::EncodedEntity, "&", "&amp;"], tp![TokenType::Text, "b"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_named_entities_containing_digits() {
            assert_eq!(tokenize_and_humanize_parts("&sup1;"), vec![tp![TokenType::Text, ""], tp![TokenType::EncodedEntity, "¹", "&sup1;"], tp![TokenType::Text, ""], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_parts("&frac12;"), vec![tp![TokenType::Text, ""], tp![TokenType::EncodedEntity, "½", "&frac12;"], tp![TokenType::Text, ""], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_parts("&blk34;"), vec![tp![TokenType::Text, ""], tp![TokenType::EncodedEntity, "▓", "&blk34;"], tp![TokenType::Text, ""], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_hexadecimal_entities() {
            assert_eq!(tokenize_and_humanize_parts("&#x41;&#X41;"), vec![tp![TokenType::Text, ""], tp![TokenType::EncodedEntity, "A", "&#x41;"], tp![TokenType::Text, ""], tp![TokenType::EncodedEntity, "A", "&#X41;"], tp![TokenType::Text, ""], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_decimal_entities() {
            assert_eq!(tokenize_and_humanize_parts("&#65;"), vec![tp![TokenType::Text, ""], tp![TokenType::EncodedEntity, "A", "&#65;"], tp![TokenType::Text, ""], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_entities_with_more_than_4_hex_digits() {
            assert_eq!(tokenize_and_humanize_parts("&#x1F6C8;"), vec![tp![TokenType::Text, ""], tp![TokenType::EncodedEntity, "🛈", "&#x1F6C8;"], tp![TokenType::Text, ""], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_entities_with_more_than_4_decimal_digits() {
            assert_eq!(tokenize_and_humanize_parts("&#128712;"), vec![tp![TokenType::Text, ""], tp![TokenType::EncodedEntity, "🛈", "&#128712;"], tp![TokenType::Text, ""], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_store_the_locations() {
            assert_eq!(tokenize_and_humanize_source_spans("a&amp;b"), vec![(TokenType::Text, "a".to_string()), (TokenType::EncodedEntity, "&amp;".to_string()), (TokenType::Text, "b".to_string()), (TokenType::Eof, String::new())]);
        }

        #[test]
        fn should_report_malformed_unknown_entities() {
            assert_eq!(tokenize_and_humanize_errors("&tbo;"), vec![("Unknown entity \"tbo\" - use the \"&#<decimal>;\" or  \"&#x<hex>;\" syntax".to_string(), "0:0".to_string())]);
            assert_eq!(tokenize_and_humanize_errors("&#3sdf;"), vec![("Unable to parse entity \"&#3s\" - decimal character reference entities must end with \";\"".to_string(), "0:4".to_string())]);
            assert_eq!(tokenize_and_humanize_errors("&#xasdf;"), vec![("Unable to parse entity \"&#xas\" - hexadecimal character reference entities must end with \";\"".to_string(), "0:5".to_string())]);
            assert_eq!(tokenize_and_humanize_errors("&#xABC"), vec![("Unexpected character \"EOF\"".to_string(), "0:6".to_string())]);
        }

        #[test]
        fn should_not_parse_js_object_methods() {
            assert_eq!(tokenize_and_humanize_errors("&valueOf;"), vec![("Unknown entity \"valueOf\" - use the \"&#<decimal>;\" or  \"&#x<hex>;\" syntax".to_string(), "0:0".to_string())]);
        }

    }

    mod regular_text {
        use super::*;

        #[test]
        fn should_parse_text() {
            assert_eq!(tokenize_and_humanize_parts("a"), vec![tp![TokenType::Text, "a"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_interpolation() {
            assert_eq!(tokenize_and_humanize_parts("{{ a }}b{{ c // comment }}d{{ e \"}} ' \" f }}g{{ h // \" i }}"), vec![tp![TokenType::Text, ""], tp![TokenType::Interpolation, "{{", " a ", "}}"], tp![TokenType::Text, "b"], tp![TokenType::Interpolation, "{{", " c // comment ", "}}"], tp![TokenType::Text, "d"], tp![TokenType::Interpolation, "{{", " e \"}} ' \" f ", "}}"], tp![TokenType::Text, "g"], tp![TokenType::Interpolation, "{{", " h // \" i ", "}}"], tp![TokenType::Text, ""], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_source_spans("{{ a }}b{{ c // comment }}"), vec![(TokenType::Text, String::new()), (TokenType::Interpolation, "{{ a }}".to_string()), (TokenType::Text, "b".to_string()), (TokenType::Interpolation, "{{ c // comment }}".to_string()), (TokenType::Text, String::new()), (TokenType::Eof, String::new())]);
        }

        #[test]
        fn should_handle_cr_amp_lf_in_text() {
            assert_eq!(tokenize_and_humanize_parts("t\ne\rs\r\nt"), vec![tp![TokenType::Text, "t\ne\ns\nt"], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_source_spans("t\ne\rs\r\nt"), vec![(TokenType::Text, "t\ne\rs\r\nt".to_string()), (TokenType::Eof, String::new())]);
        }

        #[test]
        fn should_handle_cr_amp_lf_in_interpolation() {
            assert_eq!(tokenize_and_humanize_parts("{{t\ne\rs\r\nt}}"), vec![tp![TokenType::Text, ""], tp![TokenType::Interpolation, "{{", "t\ne\ns\nt", "}}"], tp![TokenType::Text, ""], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_source_spans("{{t\ne\rs\r\nt}}"), vec![(TokenType::Text, String::new()), (TokenType::Interpolation, "{{t\ne\rs\r\nt}}".to_string()), (TokenType::Text, String::new()), (TokenType::Eof, String::new())]);
        }

        #[test]
        fn should_parse_entities() {
            assert_eq!(tokenize_and_humanize_parts("a&amp;b"), vec![tp![TokenType::Text, "a"], tp![TokenType::EncodedEntity, "&", "&amp;"], tp![TokenType::Text, "b"], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_source_spans("a&amp;b"), vec![(TokenType::Text, "a".to_string()), (TokenType::EncodedEntity, "&amp;".to_string()), (TokenType::Text, "b".to_string()), (TokenType::Eof, String::new())]);
        }

        #[test]
        fn should_parse_text_starting_with_amp() {
            assert_eq!(tokenize_and_humanize_parts("a && b &"), vec![tp![TokenType::Text, "a && b &"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_store_the_locations() {
            assert_eq!(tokenize_and_humanize_source_spans("a"), vec![(TokenType::Text, "a".to_string()), (TokenType::Eof, String::new())]);
        }

        #[test]
        fn should_allow_lt_in_text_nodes() {
            assert_eq!(tokenize_and_humanize_parts("{{ a < b ? c : d }}"), vec![tp![TokenType::Text, ""], tp![TokenType::Interpolation, "{{", " a < b ? c : d ", "}}"], tp![TokenType::Text, ""], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_source_spans("<p>a<b</p>"), vec![(TokenType::TagOpenStart, "<p".to_string()), (TokenType::TagOpenEnd, ">".to_string()), (TokenType::Text, "a".to_string()), (TokenType::IncompleteTagOpen, "<b".to_string()), (TokenType::TagClose, "</p>".to_string()), (TokenType::Eof, String::new())]);
            assert_eq!(tokenize_and_humanize_parts("< a>"), vec![tp![TokenType::Text, "< a>"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_break_out_of_interpolation_in_text_token_on_valid_start_tag() {
            assert_eq!(tokenize_and_humanize_parts("{{ a <b && c > d }}"), vec![tp![TokenType::Text, ""], tp![TokenType::Interpolation, "{{", " a "], tp![TokenType::Text, ""], tp![TokenType::TagOpenStart, "", "b"], tp![TokenType::AttrName, "", "&&"], tp![TokenType::AttrName, "", "c"], tp![TokenType::TagOpenEnd], tp![TokenType::Text, " d "], tp![TokenType::BlockClose], tp![TokenType::BlockClose], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_break_out_of_interpolation_in_text_token_on_valid_comment() {
            assert_eq!(tokenize_and_humanize_parts("{{ a }<!---->}"), vec![tp![TokenType::Text, ""], tp![TokenType::Interpolation, "{{", " a }"], tp![TokenType::Text, ""], tp![TokenType::CommentStart], tp![TokenType::RawText, ""], tp![TokenType::CommentEnd], tp![TokenType::BlockClose], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_end_interpolation_on_a_valid_closing_tag() {
            assert_eq!(tokenize_and_humanize_parts("<p>{{ a </p>"), vec![tp![TokenType::TagOpenStart, "", "p"], tp![TokenType::TagOpenEnd], tp![TokenType::Text, ""], tp![TokenType::Interpolation, "{{", " a "], tp![TokenType::Text, ""], tp![TokenType::TagClose, "", "p"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_break_out_of_interpolation_in_text_token_on_valid_cdata() {
            assert_eq!(tokenize_and_humanize_parts("{{ a }<![CDATA[]]>}"), vec![tp![TokenType::Text, ""], tp![TokenType::Interpolation, "{{", " a }"], tp![TokenType::Text, ""], tp![TokenType::CdataStart], tp![TokenType::RawText, ""], tp![TokenType::CdataEnd], tp![TokenType::BlockClose], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_ignore_invalid_start_tag_in_interpolation() {
            assert_eq!(tokenize_and_humanize_parts_with_options("<code>{{'<={'}}</code>", &TokenizeOptions { tokenize_expansion_forms: Some(true), ..Default::default() }), vec![tp![TokenType::TagOpenStart, "", "code"], tp![TokenType::TagOpenEnd], tp![TokenType::Text, ""], tp![TokenType::Interpolation, "{{", "'<={'", "}}"], tp![TokenType::Text, ""], tp![TokenType::TagClose, "", "code"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_start_tags_quotes_in_place_of_an_attribute_name_as_text() {
            assert_eq!(tokenize_and_humanize_parts("<t \">"), vec![tp![TokenType::IncompleteTagOpen, "", "t"], tp![TokenType::Text, "\">"], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_parts("<t '>"), vec![tp![TokenType::IncompleteTagOpen, "", "t"], tp![TokenType::Text, "'>"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_start_tags_quotes_in_place_of_an_attribute_name_after_a_valid_attribute() {
            assert_eq!(tokenize_and_humanize_parts("<t a=\"b\" \">"), vec![tp![TokenType::IncompleteTagOpen, "", "t"], tp![TokenType::AttrName, "", "a"], tp![TokenType::AttrQuote, "\""], tp![TokenType::AttrValueText, "b"], tp![TokenType::AttrQuote, "\""], tp![TokenType::Text, "\">"], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_parts("<t a='b' '>"), vec![tp![TokenType::IncompleteTagOpen, "", "t"], tp![TokenType::AttrName, "", "a"], tp![TokenType::AttrQuote, "'"], tp![TokenType::AttrValueText, "b"], tp![TokenType::AttrQuote, "'"], tp![TokenType::Text, "'>"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_be_able_to_escape() {
            assert_eq!(tokenize_and_humanize_parts("{{ \"{\" }}"), vec![tp![TokenType::Text, ""], tp![TokenType::Interpolation, "{{", " \"{\" ", "}}"], tp![TokenType::Text, ""], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_be_able_to_escape_2() {
            assert_eq!(tokenize_and_humanize_parts("{{ \"{{\" }}"), vec![tp![TokenType::Text, ""], tp![TokenType::Interpolation, "{{", " \"{{\" ", "}}"], tp![TokenType::Text, ""], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_capture_everything_up_to_the_end_of_file_in_the_interpolation_expression_part_if_there_are_mismatched_quotes() {
            assert_eq!(tokenize_and_humanize_parts("{{ \"{{a}}' }}"), vec![tp![TokenType::Text, ""], tp![TokenType::Interpolation, "{{", " \"{{a}}' }}"], tp![TokenType::Text, ""], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_treat_expansion_form_as_text_when_they_are_not_parsed() {
            assert_eq!(tokenize_and_humanize_parts_with_options("<span>{a, b, =4 {c}}</span>", &TokenizeOptions { tokenize_expansion_forms: Some(false), tokenize_blocks: Some(false), ..Default::default() }), vec![tp![TokenType::TagOpenStart, "", "span"], tp![TokenType::TagOpenEnd], tp![TokenType::Text, "{a, b, =4 {c}}"], tp![TokenType::TagClose, "", "span"], tp![TokenType::Eof]]);
        }

    }

    mod raw_text {
        use super::*;

        #[test]
        fn should_parse_text() {
            assert_eq!(tokenize_and_humanize_parts("<script>t\ne\rs\r\nt</script>"), vec![tp![TokenType::TagOpenStart, "", "script"], tp![TokenType::TagOpenEnd], tp![TokenType::RawText, "t\ne\ns\nt"], tp![TokenType::TagClose, "", "script"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_not_detect_entities() {
            assert_eq!(tokenize_and_humanize_parts("<script>&amp;</SCRIPT>"), vec![tp![TokenType::TagOpenStart, "", "script"], tp![TokenType::TagOpenEnd], tp![TokenType::RawText, "&amp;"], tp![TokenType::TagClose, "", "script"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_ignore_other_opening_tags() {
            assert_eq!(tokenize_and_humanize_parts("<script>a<div></script>"), vec![tp![TokenType::TagOpenStart, "", "script"], tp![TokenType::TagOpenEnd], tp![TokenType::RawText, "a<div>"], tp![TokenType::TagClose, "", "script"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_ignore_other_closing_tags() {
            assert_eq!(tokenize_and_humanize_parts("<script>a</test></script>"), vec![tp![TokenType::TagOpenStart, "", "script"], tp![TokenType::TagOpenEnd], tp![TokenType::RawText, "a</test>"], tp![TokenType::TagClose, "", "script"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_store_the_locations() {
            assert_eq!(tokenize_and_humanize_source_spans("<script>a</script>"), vec![(TokenType::TagOpenStart, "<script".to_string()), (TokenType::TagOpenEnd, ">".to_string()), (TokenType::RawText, "a".to_string()), (TokenType::TagClose, "</script>".to_string()), (TokenType::Eof, String::new())]);
        }

    }

    mod escapable_raw_text {
        use super::*;

        #[test]
        fn should_parse_text() {
            assert_eq!(tokenize_and_humanize_parts("<title>t\ne\rs\r\nt</title>"), vec![tp![TokenType::TagOpenStart, "", "title"], tp![TokenType::TagOpenEnd], tp![TokenType::EscapableRawText, "t\ne\ns\nt"], tp![TokenType::TagClose, "", "title"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_detect_entities() {
            assert_eq!(tokenize_and_humanize_parts("<title>&amp;</title>"), vec![tp![TokenType::TagOpenStart, "", "title"], tp![TokenType::TagOpenEnd], tp![TokenType::EscapableRawText, ""], tp![TokenType::EncodedEntity, "&", "&amp;"], tp![TokenType::EscapableRawText, ""], tp![TokenType::TagClose, "", "title"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_ignore_other_opening_tags() {
            assert_eq!(tokenize_and_humanize_parts("<title>a<div></title>"), vec![tp![TokenType::TagOpenStart, "", "title"], tp![TokenType::TagOpenEnd], tp![TokenType::EscapableRawText, "a<div>"], tp![TokenType::TagClose, "", "title"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_ignore_other_closing_tags() {
            assert_eq!(tokenize_and_humanize_parts("<title>a</test></title>"), vec![tp![TokenType::TagOpenStart, "", "title"], tp![TokenType::TagOpenEnd], tp![TokenType::EscapableRawText, "a</test>"], tp![TokenType::TagClose, "", "title"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_store_the_locations() {
            assert_eq!(tokenize_and_humanize_source_spans("<title>a</title>"), vec![(TokenType::TagOpenStart, "<title".to_string()), (TokenType::TagOpenEnd, ">".to_string()), (TokenType::EscapableRawText, "a".to_string()), (TokenType::TagClose, "</title>".to_string()), (TokenType::Eof, String::new())]);
        }

    }

    mod parsable_data {
        use super::*;

        #[test]
        fn should_parse_an_svg_lttitlegt_tag() {
            assert_eq!(tokenize_and_humanize_parts("<svg:title>test</svg:title>"), vec![tp![TokenType::TagOpenStart, "svg", "title"], tp![TokenType::TagOpenEnd], tp![TokenType::Text, "test"], tp![TokenType::TagClose, "svg", "title"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_an_svg_lttitlegt_tag_with_children() {
            assert_eq!(tokenize_and_humanize_parts("<svg:title><f>test</f></svg:title>"), vec![tp![TokenType::TagOpenStart, "svg", "title"], tp![TokenType::TagOpenEnd], tp![TokenType::TagOpenStart, "", "f"], tp![TokenType::TagOpenEnd], tp![TokenType::Text, "test"], tp![TokenType::TagClose, "", "f"], tp![TokenType::TagClose, "svg", "title"], tp![TokenType::Eof]]);
        }

    }

    mod expansion_forms {
        use super::*;

        #[test]
        fn should_parse_an_expansion_form() {
            assert_eq!(tokenize_and_humanize_parts_with_options("{one.two, three, =4 {four} =5 {five} foo {bar} }", &TokenizeOptions { tokenize_expansion_forms: Some(true), ..Default::default() }), vec![tp![TokenType::ExpansionFormStart], tp![TokenType::RawText, "one.two"], tp![TokenType::RawText, "three"], tp![TokenType::ExpansionCaseValue, "=4"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "four"], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionCaseValue, "=5"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "five"], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionCaseValue, "foo"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "bar"], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionFormEnd], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_an_expansion_form_with_text_elements_surrounding_it() {
            assert_eq!(tokenize_and_humanize_parts_with_options("before{one.two, three, =4 {four}}after", &TokenizeOptions { tokenize_expansion_forms: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "before"], tp![TokenType::ExpansionFormStart], tp![TokenType::RawText, "one.two"], tp![TokenType::RawText, "three"], tp![TokenType::ExpansionCaseValue, "=4"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "four"], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionFormEnd], tp![TokenType::Text, "after"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_an_expansion_form_as_a_tag_single_child() {
            assert_eq!(tokenize_and_humanize_parts_with_options("<div><span>{a, b, =4 {c}}</span></div>", &TokenizeOptions { tokenize_expansion_forms: Some(true), ..Default::default() }), vec![tp![TokenType::TagOpenStart, "", "div"], tp![TokenType::TagOpenEnd], tp![TokenType::TagOpenStart, "", "span"], tp![TokenType::TagOpenEnd], tp![TokenType::ExpansionFormStart], tp![TokenType::RawText, "a"], tp![TokenType::RawText, "b"], tp![TokenType::ExpansionCaseValue, "=4"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "c"], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionFormEnd], tp![TokenType::TagClose, "", "span"], tp![TokenType::TagClose, "", "div"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_an_expansion_form_with_whitespace_surrounding_it() {
            assert_eq!(tokenize_and_humanize_parts_with_options("<div><span> {a, b, =4 {c}} </span></div>", &TokenizeOptions { tokenize_expansion_forms: Some(true), ..Default::default() }), vec![tp![TokenType::TagOpenStart, "", "div"], tp![TokenType::TagOpenEnd], tp![TokenType::TagOpenStart, "", "span"], tp![TokenType::TagOpenEnd], tp![TokenType::Text, " "], tp![TokenType::ExpansionFormStart], tp![TokenType::RawText, "a"], tp![TokenType::RawText, "b"], tp![TokenType::ExpansionCaseValue, "=4"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "c"], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionFormEnd], tp![TokenType::Text, " "], tp![TokenType::TagClose, "", "span"], tp![TokenType::TagClose, "", "div"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_an_expansion_forms_with_elements_in_it() {
            assert_eq!(tokenize_and_humanize_parts_with_options("{one.two, three, =4 {four <b>a</b>}}", &TokenizeOptions { tokenize_expansion_forms: Some(true), ..Default::default() }), vec![tp![TokenType::ExpansionFormStart], tp![TokenType::RawText, "one.two"], tp![TokenType::RawText, "three"], tp![TokenType::ExpansionCaseValue, "=4"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "four "], tp![TokenType::TagOpenStart, "", "b"], tp![TokenType::TagOpenEnd], tp![TokenType::Text, "a"], tp![TokenType::TagClose, "", "b"], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionFormEnd], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_an_expansion_forms_containing_an_interpolation() {
            assert_eq!(tokenize_and_humanize_parts_with_options("{one.two, three, =4 {four {{a}}}}", &TokenizeOptions { tokenize_expansion_forms: Some(true), ..Default::default() }), vec![tp![TokenType::ExpansionFormStart], tp![TokenType::RawText, "one.two"], tp![TokenType::RawText, "three"], tp![TokenType::ExpansionCaseValue, "=4"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "four "], tp![TokenType::Interpolation, "{{", "a", "}}"], tp![TokenType::Text, ""], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionFormEnd], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_nested_expansion_forms() {
            assert_eq!(tokenize_and_humanize_parts_with_options("{one.two, three, =4 { {xx, yy, =x {one}} }}", &TokenizeOptions { tokenize_expansion_forms: Some(true), ..Default::default() }), vec![tp![TokenType::ExpansionFormStart], tp![TokenType::RawText, "one.two"], tp![TokenType::RawText, "three"], tp![TokenType::ExpansionCaseValue, "=4"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::ExpansionFormStart], tp![TokenType::RawText, "xx"], tp![TokenType::RawText, "yy"], tp![TokenType::ExpansionCaseValue, "=x"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "one"], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionFormEnd], tp![TokenType::Text, " "], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionFormEnd], tp![TokenType::Eof]]);
        }

        mod line_ending_normalization {
            use super::*;

            mod escapedstring_true {
                use super::*;

                #[test]
                fn should_normalize_line_endings_in_expansion_forms_if_i18nnormalizelineendingsinicus_is_true() {
                    let result = tokenize_without_errors("{\r\n    messages.length,\r\n    plural,\r\n    =0 {You have \r\nno\r\n messages}\r\n    =1 {One {{message}}}}\r\n", &TokenizeOptions { tokenize_expansion_forms: Some(true), escaped_string: Some(true), i18n_normalize_line_endings_in_icus: Some(true), ..Default::default() });
                    assert_eq!(humanize_parts(&result.tokens), vec![tp![TokenType::ExpansionFormStart], tp![TokenType::RawText, "\n    messages.length"], tp![TokenType::RawText, "plural"], tp![TokenType::ExpansionCaseValue, "=0"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "You have \nno\n messages"], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionCaseValue, "=1"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "One "], tp![TokenType::Interpolation, "{{", "message", "}}"], tp![TokenType::Text, ""], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionFormEnd], tp![TokenType::Text, "\n"], tp![TokenType::Eof]]);
                    assert_eq!(result.non_normalized_icu_expressions, vec![]);
                }

                #[test]
                fn should_not_normalize_line_endings_in_icu_expressions_when_i18nnormalizelineendingsinicus_is_not_defined() {
                    let result = tokenize_without_errors("{\r\n    messages.length,\r\n    plural,\r\n    =0 {You have \r\nno\r\n messages}\r\n    =1 {One {{message}}}}\r\n", &TokenizeOptions { tokenize_expansion_forms: Some(true), escaped_string: Some(true), ..Default::default() });
                    assert_eq!(humanize_parts(&result.tokens), vec![tp![TokenType::ExpansionFormStart], tp![TokenType::RawText, "\r\n    messages.length"], tp![TokenType::RawText, "plural"], tp![TokenType::ExpansionCaseValue, "=0"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "You have \nno\n messages"], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionCaseValue, "=1"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "One "], tp![TokenType::Interpolation, "{{", "message", "}}"], tp![TokenType::Text, ""], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionFormEnd], tp![TokenType::Text, "\n"], tp![TokenType::Eof]]);
                    assert_eq!(result.non_normalized_icu_expressions.len(), 1);
                    assert_eq!(result.non_normalized_icu_expressions[0].source_span.to_string(), "\r\n    messages.length");
                }

                #[test]
                fn should_not_normalize_line_endings_in_nested_expansion_forms_when_i18nnormalizelineendingsinicus_is_not_defined() {
                    let result = tokenize_without_errors("{\r\n  messages.length, plural,\r\n  =0 { zero \r\n       {\r\n         p.gender, select,\r\n         male {m}\r\n       }\r\n     }\r\n}", &TokenizeOptions { tokenize_expansion_forms: Some(true), escaped_string: Some(true), ..Default::default() });
                    assert_eq!(humanize_parts(&result.tokens), vec![tp![TokenType::ExpansionFormStart], tp![TokenType::RawText, "\r\n  messages.length"], tp![TokenType::RawText, "plural"], tp![TokenType::ExpansionCaseValue, "=0"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "zero \n       "], tp![TokenType::ExpansionFormStart], tp![TokenType::RawText, "\r\n         p.gender"], tp![TokenType::RawText, "select"], tp![TokenType::ExpansionCaseValue, "male"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "m"], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionFormEnd], tp![TokenType::Text, "\n     "], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionFormEnd], tp![TokenType::Eof]]);
                    assert_eq!(result.non_normalized_icu_expressions.len(), 2);
                    assert_eq!(result.non_normalized_icu_expressions[0].source_span.to_string(), "\r\n  messages.length");
                    assert_eq!(result.non_normalized_icu_expressions[1].source_span.to_string(), "\r\n         p.gender");
                }

            }

            mod escapedstring_false {
                use super::*;

                #[test]
                fn should_normalize_line_endings_in_expansion_forms_if_i18nnormalizelineendingsinicus_is_true() {
                    let result = tokenize_without_errors("{\r\n    messages.length,\r\n    plural,\r\n    =0 {You have \r\nno\r\n messages}\r\n    =1 {One {{message}}}}\r\n", &TokenizeOptions { tokenize_expansion_forms: Some(true), escaped_string: Some(false), i18n_normalize_line_endings_in_icus: Some(true), ..Default::default() });
                    assert_eq!(humanize_parts(&result.tokens), vec![tp![TokenType::ExpansionFormStart], tp![TokenType::RawText, "\n    messages.length"], tp![TokenType::RawText, "plural"], tp![TokenType::ExpansionCaseValue, "=0"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "You have \nno\n messages"], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionCaseValue, "=1"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "One "], tp![TokenType::Interpolation, "{{", "message", "}}"], tp![TokenType::Text, ""], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionFormEnd], tp![TokenType::Text, "\n"], tp![TokenType::Eof]]);
                    assert_eq!(result.non_normalized_icu_expressions, vec![]);
                }

                #[test]
                fn should_not_normalize_line_endings_in_icu_expressions_when_i18nnormalizelineendingsinicus_is_not_defined_escapestring_false() {
                    let result = tokenize_without_errors("{\r\n    messages.length,\r\n    plural,\r\n    =0 {You have \r\nno\r\n messages}\r\n    =1 {One {{message}}}}\r\n", &TokenizeOptions { tokenize_expansion_forms: Some(true), escaped_string: Some(false), ..Default::default() });
                    assert_eq!(humanize_parts(&result.tokens), vec![tp![TokenType::ExpansionFormStart], tp![TokenType::RawText, "\r\n    messages.length"], tp![TokenType::RawText, "plural"], tp![TokenType::ExpansionCaseValue, "=0"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "You have \nno\n messages"], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionCaseValue, "=1"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "One "], tp![TokenType::Interpolation, "{{", "message", "}}"], tp![TokenType::Text, ""], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionFormEnd], tp![TokenType::Text, "\n"], tp![TokenType::Eof]]);
                    assert_eq!(result.non_normalized_icu_expressions.len(), 1);
                    assert_eq!(result.non_normalized_icu_expressions[0].source_span.to_string(), "\r\n    messages.length");
                }

                #[test]
                fn should_not_normalize_line_endings_in_nested_expansion_forms_when_i18nnormalizelineendingsinicus_is_not_defined() {
                    let result = tokenize_without_errors("{\r\n  messages.length, plural,\r\n  =0 { zero \r\n       {\r\n         p.gender, select,\r\n         male {m}\r\n       }\r\n     }\r\n}", &TokenizeOptions { tokenize_expansion_forms: Some(true), ..Default::default() });
                    assert_eq!(humanize_parts(&result.tokens), vec![tp![TokenType::ExpansionFormStart], tp![TokenType::RawText, "\r\n  messages.length"], tp![TokenType::RawText, "plural"], tp![TokenType::ExpansionCaseValue, "=0"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "zero \n       "], tp![TokenType::ExpansionFormStart], tp![TokenType::RawText, "\r\n         p.gender"], tp![TokenType::RawText, "select"], tp![TokenType::ExpansionCaseValue, "male"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "m"], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionFormEnd], tp![TokenType::Text, "\n     "], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionFormEnd], tp![TokenType::Eof]]);
                    assert_eq!(result.non_normalized_icu_expressions.len(), 2);
                    assert_eq!(result.non_normalized_icu_expressions[0].source_span.to_string(), "\r\n  messages.length");
                    assert_eq!(result.non_normalized_icu_expressions[1].source_span.to_string(), "\r\n         p.gender");
                }

            }

        }

    }

    mod errors {
        use super::*;

        #[test]
        fn should_report_unescaped_on_error() {
            assert_eq!(tokenize_and_humanize_errors_with_options("<p>before { after</p>", &TokenizeOptions { tokenize_expansion_forms: Some(true), ..Default::default() }), vec![("Unexpected character \"EOF\" (Do you have an unescaped \"{\" in your template? Use \"{{ '{' }}\") to escape it.)".to_string(), "0:21".to_string())]);
        }

        #[test]
        fn should_report_unescaped_as_an_error_even_after_a_prematurely_terminated_interpolation() {
            assert_eq!(tokenize_and_humanize_errors_with_options("<code>{{b}<!---->}</code><pre>import {a} from 'a';</pre>", &TokenizeOptions { tokenize_expansion_forms: Some(true), ..Default::default() }), vec![("Unexpected character \"EOF\" (Do you have an unescaped \"{\" in your template? Use \"{{ '{' }}\") to escape it.)".to_string(), "0:56".to_string())]);
        }

        #[test]
        fn should_include_2_lines_of_context_in_message() {
            let src = "111\n222\n333\nE\n444\n555\n666\n";
            let file = std::sync::Arc::new(ParseSourceFile::new(src, "file://"));
            let location = ParseLocation::new(std::sync::Arc::clone(&file), 12, 123, 456);
            let span = ParseSourceSpan::new(location.clone(), location);
            let error = ParseError::new(span, "**ERROR**");
            assert_eq!(
                error.to_string(),
                "**ERROR** (\"\n222\n333\n[ERROR ->]E\n444\n555\n\"): file://@123:456"
            );
        }

    }

    mod unicode_characters {
        use super::*;

        #[test]
        fn should_support_unicode_characters() {
            assert_eq!(tokenize_and_humanize_source_spans("<p>İ</p>"), vec![(TokenType::TagOpenStart, "<p".to_string()), (TokenType::TagOpenEnd, ">".to_string()), (TokenType::Text, "İ".to_string()), (TokenType::TagClose, "</p>".to_string()), (TokenType::Eof, String::new())]);
        }

    }

    mod processing_escaped_strings {
        use super::*;

        #[test]
        fn should_unescape_standard_escape_sequences() {
            assert_eq!(tokenize_and_humanize_parts_with_options("\\' \\' \\'", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "' ' '"], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_parts_with_options("\\\" \\\" \\\"", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "\" \" \""], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_parts_with_options("\\` \\` \\`", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "` ` `"], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_parts_with_options("\\\\ \\\\ \\\\", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "\\ \\ \\"], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_parts_with_options("\\n \\n \\n", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "\n \n \n"], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_parts_with_options("\\r{{\\r}}\\r", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "\n"], tp![TokenType::Interpolation, "{{", "\n", "}}"], tp![TokenType::Text, "\n"], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_parts_with_options("\\v \\v \\v", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "\u{000B} \u{000B} \u{000B}"], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_parts_with_options("\\t \\t \\t", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "\t \t \t"], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_parts_with_options("\\b \\b \\b", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "\u{0008} \u{0008} \u{0008}"], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_parts_with_options("\\f \\f \\f", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "\u{000C} \u{000C} \u{000C}"], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_parts_with_options("\\' \\\" \\` \\\\ \\n \\r \\v \\t \\b \\f", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "' \" ` \\ \n \n \u{000B} \t \u{0008} \u{000C}"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_unescape_null_sequences() {
            assert_eq!(tokenize_and_humanize_parts_with_options("\\0", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_parts_with_options("\\09", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Eof]]);
        }

        #[test]
        fn should_unescape_octal_sequences() {
            assert_eq!(tokenize_and_humanize_parts_with_options("\\001 \\01 \\1 \\12 \\223 \\19 \\2234 \\999", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "\u{0001} \u{0001} \u{0001} \n \u{0093} \u{0001}9 \u{0093}4 999"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_unescape_hex_sequences() {
            assert_eq!(tokenize_and_humanize_parts_with_options("\\x12 \\x4F \\xDC", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "\u{0012} O Ü"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_report_an_error_on_an_invalid_hex_sequence() {
            assert_eq!(tokenize_and_humanize_errors_with_options("\\xGG", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![("Invalid hexadecimal escape sequence".to_string(), "0:2".to_string())]);
            assert_eq!(tokenize_and_humanize_errors_with_options("abc \\x xyz", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![("Invalid hexadecimal escape sequence".to_string(), "0:6".to_string())]);
            assert_eq!(tokenize_and_humanize_errors_with_options("abc\\x", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![("Unexpected character \"EOF\"".to_string(), "0:5".to_string())]);
        }

        #[test]
        fn should_unescape_fixed_length_unicode_sequences() {
            assert_eq!(tokenize_and_humanize_parts_with_options("\\u0123 \\uABCD", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "ģ ꯍ"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_error_on_an_invalid_fixed_length_unicode_sequence() {
            assert_eq!(tokenize_and_humanize_errors_with_options("\\uGGGG", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![("Invalid hexadecimal escape sequence".to_string(), "0:2".to_string())]);
        }

        #[test]
        fn should_unescape_variable_length_unicode_sequences() {
            assert_eq!(tokenize_and_humanize_parts_with_options("\\u{01} \\u{ABC} \\u{1234} \\u{123AB}", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "\u{0001} ઼ ሴ 𒎫"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_error_on_an_invalid_variable_length_unicode_sequence() {
            assert_eq!(tokenize_and_humanize_errors_with_options("\\u{GG}", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![("Invalid hexadecimal escape sequence".to_string(), "0:3".to_string())]);
        }

        #[test]
        fn should_unescape_line_continuations() {
            assert_eq!(tokenize_and_humanize_parts_with_options("abc\\\ndef", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "abcdef"], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_parts_with_options("\\\nx\\\ny\\\n", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "xy"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_remove_backslash_from_non_escape_sequences() {
            assert_eq!(tokenize_and_humanize_parts_with_options("a g ~", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "a g ~"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_unescape_sequences_in_plain_text() {
            assert_eq!(tokenize_and_humanize_parts_with_options("abc\ndef\\nghi\\tjkl\\`\\'\\\"mno", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "abc\ndef\nghi\tjkl`'\"mno"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_unescape_sequences_in_raw_text() {
            assert_eq!(tokenize_and_humanize_parts_with_options("<script>abc\ndef\\nghi\\tjkl\\`\\'\\\"mno</script>", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::TagOpenStart, "", "script"], tp![TokenType::TagOpenEnd], tp![TokenType::RawText, "abc\ndef\nghi\tjkl`'\"mno"], tp![TokenType::TagClose, "", "script"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_unescape_sequences_in_escapable_raw_text() {
            assert_eq!(tokenize_and_humanize_parts_with_options("<title>abc\ndef\\nghi\\tjkl\\`\\'\\\"mno</title>", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::TagOpenStart, "", "title"], tp![TokenType::TagOpenEnd], tp![TokenType::EscapableRawText, "abc\ndef\nghi\tjkl`'\"mno"], tp![TokenType::TagClose, "", "title"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_over_escape_sequences_in_tag_definitions() {
            assert_eq!(tokenize_and_humanize_parts_with_options("<t a=\\\"b\\\" \\n c=\\'d\\'>", &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::TagOpenStart, "", "t"], tp![TokenType::AttrName, "", "a"], tp![TokenType::AttrQuote, "\""], tp![TokenType::AttrValueText, "b"], tp![TokenType::AttrQuote, "\""], tp![TokenType::AttrName, "", "c"], tp![TokenType::AttrQuote, "'"], tp![TokenType::AttrValueText, "d"], tp![TokenType::AttrQuote, "'"], tp![TokenType::TagOpenEnd], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_over_escaped_new_line_in_tag_definitions() {
            let text = "<t\\n></t>";
            assert_eq!(tokenize_and_humanize_parts_with_options(text, &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::TagOpenStart, "", "t"], tp![TokenType::TagOpenEnd], tp![TokenType::TagClose, "", "t"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_over_escaped_characters_in_tag_definitions() {
            let text = "<t\u{0013}></t>";
            assert_eq!(tokenize_and_humanize_parts_with_options(text, &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::TagOpenStart, "", "t"], tp![TokenType::TagOpenEnd], tp![TokenType::TagClose, "", "t"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_unescape_characters_in_tag_names() {
            let text = "<t\\x64></t\\x64>";
            assert_eq!(tokenize_and_humanize_parts_with_options(text, &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::TagOpenStart, "", "td"], tp![TokenType::TagOpenEnd], tp![TokenType::TagClose, "", "td"], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_source_spans_with_options(text, &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![(TokenType::TagOpenStart, "<t\\x64".to_string()), (TokenType::TagOpenEnd, ">".to_string()), (TokenType::TagClose, "</t\\x64>".to_string()), (TokenType::Eof, String::new())]);
        }

        #[test]
        fn should_unescape_characters_in_attributes() {
            let text = "<t \\x64=\"\\x65\"></t>";
            assert_eq!(tokenize_and_humanize_parts_with_options(text, &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::TagOpenStart, "", "t"], tp![TokenType::AttrName, "", "d"], tp![TokenType::AttrQuote, "\""], tp![TokenType::AttrValueText, "e"], tp![TokenType::AttrQuote, "\""], tp![TokenType::TagOpenEnd], tp![TokenType::TagClose, "", "t"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_over_escaped_new_line_in_attribute_values() {
            let text = "<t a=b\\n></t>";
            assert_eq!(tokenize_and_humanize_parts_with_options(text, &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::TagOpenStart, "", "t"], tp![TokenType::AttrName, "", "a"], tp![TokenType::AttrValueText, "b"], tp![TokenType::TagOpenEnd], tp![TokenType::TagClose, "", "t"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_tokenize_the_correct_span_when_there_are_escape_sequences() {
            let text = "selector: \"app-root\",\ntemplate: \"line 1\\n\\\"line 2\\\"\\nline 3\",\ninputs: []";
            let range = LexerRange { start_pos: 33, start_line: 1, start_col: 10, end_pos: 59 };
            assert_eq!(tokenize_and_humanize_parts_with_options(text, &TokenizeOptions { range: Some(range), escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::Text, "line 1\n\"line 2\"\nline 3"], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_source_spans_with_options(text, &TokenizeOptions { range: Some(range), escaped_string: Some(true), ..Default::default() }), vec![(TokenType::Text, "line 1\\n\\\"line 2\\\"\\nline 3".to_string()), (TokenType::Eof, String::new())]);
        }

        #[test]
        fn should_account_for_escape_sequences_when_computing_source_spans() {
            let text = "<t>line 1</t>\n<t>line 2</t>\\n<t>line 3\\\n</t>";
            assert_eq!(tokenize_and_humanize_parts_with_options(text, &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![tp![TokenType::TagOpenStart, "", "t"], tp![TokenType::TagOpenEnd], tp![TokenType::Text, "line 1"], tp![TokenType::TagClose, "", "t"], tp![TokenType::Text, "\n"], tp![TokenType::TagOpenStart, "", "t"], tp![TokenType::TagOpenEnd], tp![TokenType::Text, "line 2"], tp![TokenType::TagClose, "", "t"], tp![TokenType::Text, "\n"], tp![TokenType::TagOpenStart, "", "t"], tp![TokenType::TagOpenEnd], tp![TokenType::Text, "line 3"], tp![TokenType::TagClose, "", "t"], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_line_column_with_options(text, &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![(TokenType::TagOpenStart, "0:0".to_string()), (TokenType::TagOpenEnd, "0:2".to_string()), (TokenType::Text, "0:3".to_string()), (TokenType::TagClose, "0:9".to_string()), (TokenType::Text, "0:13".to_string()), (TokenType::TagOpenStart, "1:0".to_string()), (TokenType::TagOpenEnd, "1:2".to_string()), (TokenType::Text, "1:3".to_string()), (TokenType::TagClose, "1:9".to_string()), (TokenType::Text, "1:13".to_string()), (TokenType::TagOpenStart, "1:15".to_string()), (TokenType::TagOpenEnd, "1:17".to_string()), (TokenType::Text, "1:18".to_string()), (TokenType::TagClose, "2:0".to_string()), (TokenType::Eof, "2:4".to_string())]);
            assert_eq!(tokenize_and_humanize_source_spans_with_options(text, &TokenizeOptions { escaped_string: Some(true), ..Default::default() }), vec![(TokenType::TagOpenStart, "<t".to_string()), (TokenType::TagOpenEnd, ">".to_string()), (TokenType::Text, "line 1".to_string()), (TokenType::TagClose, "</t>".to_string()), (TokenType::Text, "\n".to_string()), (TokenType::TagOpenStart, "<t".to_string()), (TokenType::TagOpenEnd, ">".to_string()), (TokenType::Text, "line 2".to_string()), (TokenType::TagClose, "</t>".to_string()), (TokenType::Text, "\\n".to_string()), (TokenType::TagOpenStart, "<t".to_string()), (TokenType::TagOpenEnd, ">".to_string()), (TokenType::Text, "line 3\\\n".to_string()), (TokenType::TagClose, "</t>".to_string()), (TokenType::Eof, String::new())]);
        }

    }

    mod blocks {
        use super::*;

        #[test]
        fn should_parse_a_block_without_parameters() {
            let expected = vec![tp![TokenType::BlockOpenStart, "if"], tp![TokenType::BlockOpenEnd], tp![TokenType::Text, "hello"], tp![TokenType::BlockClose], tp![TokenType::Eof]];
            assert_eq!(tokenize_and_humanize_parts("@if {hello}"), expected.clone());
            assert_eq!(tokenize_and_humanize_parts("@if () {hello}"), expected.clone());
            assert_eq!(tokenize_and_humanize_parts("@if(){hello}"), expected.clone());
        }

        #[test]
        fn should_parse_at_default_neversemi() {
            assert_eq!(tokenize_and_humanize_parts("@default never;"), vec![tp![TokenType::BlockOpenStart, "default never"], tp![TokenType::BlockOpenEnd], tp![TokenType::BlockClose], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_parts("@default                  never;"), vec![tp![TokenType::BlockOpenStart, "default never"], tp![TokenType::BlockOpenEnd], tp![TokenType::BlockClose], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_at_default_never_expr_semi() {
            assert_eq!(tokenize_and_humanize_parts("@default never(expr);"), vec![tp![TokenType::BlockOpenStart, "default never"], tp![TokenType::BlockParameter, "expr"], tp![TokenType::BlockOpenEnd], tp![TokenType::BlockClose], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_at_default_never_semi() {
            assert_eq!(tokenize_and_humanize_parts("@default never ;"), vec![tp![TokenType::BlockOpenStart, "default never"], tp![TokenType::BlockOpenEnd], tp![TokenType::BlockClose], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_a_block_with_parameters() {
            assert_eq!(tokenize_and_humanize_parts("@for (item of items; track item.id) {hello}"), vec![tp![TokenType::BlockOpenStart, "for"], tp![TokenType::BlockParameter, "item of items"], tp![TokenType::BlockParameter, "track item.id"], tp![TokenType::BlockOpenEnd], tp![TokenType::Text, "hello"], tp![TokenType::BlockClose], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_a_block_with_a_trailing_semicolon_after_the_parameters() {
            assert_eq!(tokenize_and_humanize_parts("@for (item of items;) {hello}"), vec![tp![TokenType::BlockOpenStart, "for"], tp![TokenType::BlockParameter, "item of items"], tp![TokenType::BlockOpenEnd], tp![TokenType::Text, "hello"], tp![TokenType::BlockClose], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_a_block_with_a_space_in_its_name() {
            assert_eq!(tokenize_and_humanize_parts("@else if {hello}"), vec![tp![TokenType::BlockOpenStart, "else if"], tp![TokenType::BlockOpenEnd], tp![TokenType::Text, "hello"], tp![TokenType::BlockClose], tp![TokenType::Eof]]);
            assert_eq!(tokenize_and_humanize_parts("@else if (foo !== 2) {hello}"), vec![tp![TokenType::BlockOpenStart, "else if"], tp![TokenType::BlockParameter, "foo !== 2"], tp![TokenType::BlockOpenEnd], tp![TokenType::Text, "hello"], tp![TokenType::BlockClose], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_normalize_at_else_if_block_name_with_spaces() {
            assert_eq!(tokenize_and_humanize_parts("@else            if {hello}"), vec![tp![TokenType::BlockOpenStart, "else if"], tp![TokenType::BlockOpenEnd], tp![TokenType::Text, "hello"], tp![TokenType::BlockClose], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_a_block_with_an_arbitrary_amount_of_spaces_around_the_parentheses() {
            let expected = vec![tp![TokenType::BlockOpenStart, "for"], tp![TokenType::BlockParameter, "a"], tp![TokenType::BlockParameter, "b"], tp![TokenType::BlockParameter, "c"], tp![TokenType::BlockOpenEnd], tp![TokenType::Text, "hello"], tp![TokenType::BlockClose], tp![TokenType::Eof]];
            assert_eq!(tokenize_and_humanize_parts("@for(a; b; c){hello}"), expected.clone());
            assert_eq!(tokenize_and_humanize_parts("@for      (a; b; c)      {hello}"), expected.clone());
            assert_eq!(tokenize_and_humanize_parts("@for(a; b; c)      {hello}"), expected.clone());
            assert_eq!(tokenize_and_humanize_parts("@for      (a; b; c){hello}"), expected.clone());
        }

        #[test]
        fn should_parse_a_block_with_multiple_trailing_semicolons() {
            assert_eq!(tokenize_and_humanize_parts("@for (item of items;;;;;) {hello}"), vec![tp![TokenType::BlockOpenStart, "for"], tp![TokenType::BlockParameter, "item of items"], tp![TokenType::BlockOpenEnd], tp![TokenType::Text, "hello"], tp![TokenType::BlockClose], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_a_block_with_trailing_whitespace() {
            assert_eq!(tokenize_and_humanize_parts("@defer                        {hello}"), vec![tp![TokenType::BlockOpenStart, "defer"], tp![TokenType::BlockOpenEnd], tp![TokenType::Text, "hello"], tp![TokenType::BlockClose], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_a_block_with_no_trailing_semicolon() {
            assert_eq!(tokenize_and_humanize_parts("@for (item of items){hello}"), vec![tp![TokenType::BlockOpenStart, "for"], tp![TokenType::BlockParameter, "item of items"], tp![TokenType::BlockOpenEnd], tp![TokenType::Text, "hello"], tp![TokenType::BlockClose], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_handle_semicolons_braces_and_parentheses_used_in_a_block_parameter() {
            let input = "@for (a === \";\"; b === ')'; c === \"(\"; d === '}'; e === \"{\") {hello}";
            assert_eq!(tokenize_and_humanize_parts(input), vec![tp![TokenType::BlockOpenStart, "for"], tp![TokenType::BlockParameter, "a === \";\""], tp![TokenType::BlockParameter, "b === ')'"], tp![TokenType::BlockParameter, "c === \"(\""], tp![TokenType::BlockParameter, "d === '}'"], tp![TokenType::BlockParameter, "e === \"{\""], tp![TokenType::BlockOpenEnd], tp![TokenType::Text, "hello"], tp![TokenType::BlockClose], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_handle_object_literals_and_function_calls_in_block_parameters() {
            assert_eq!(tokenize_and_humanize_parts("@defer (on a({a: 1, b: 2}, false, {c: 3}); when b({d: 4})) {hello}"), vec![tp![TokenType::BlockOpenStart, "defer"], tp![TokenType::BlockParameter, "on a({a: 1, b: 2}, false, {c: 3})"], tp![TokenType::BlockParameter, "when b({d: 4})"], tp![TokenType::BlockOpenEnd], tp![TokenType::Text, "hello"], tp![TokenType::BlockClose], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_block_with_unclosed_parameters() {
            assert_eq!(tokenize_and_humanize_parts("@if (a === b {hello}"), vec![tp![TokenType::IncompleteBlockOpen, "if"], tp![TokenType::BlockParameter, "a === b {hello}"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_block_with_stray_parentheses_in_the_parameter_position() {
            assert_eq!(tokenize_and_humanize_parts("@if a === b) {hello}"), vec![tp![TokenType::IncompleteBlockOpen, "if a"], tp![TokenType::Text, "=== b) {hello"], tp![TokenType::BlockClose], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_report_invalid_quotes_in_a_parameter() {
            assert_eq!(tokenize_and_humanize_errors("@if (a === \") {hello}"), vec![("Unexpected character \"EOF\"".to_string(), "0:21".to_string())]);
            assert_eq!(tokenize_and_humanize_errors("@if (a === \"hi') {hello}"), vec![("Unexpected character \"EOF\"".to_string(), "0:24".to_string())]);
        }

        #[test]
        fn should_report_unclosed_object_literal_inside_a_parameter() {
            assert_eq!(tokenize_and_humanize_parts("@if ({invalid: true) hello}"), vec![tp![TokenType::IncompleteBlockOpen, "if"], tp![TokenType::BlockParameter, "{invalid: true"], tp![TokenType::Text, "hello"], tp![TokenType::BlockClose], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_handle_a_semicolon_used_in_a_nested_string_inside_a_block_parameter() {
            assert_eq!(tokenize_and_humanize_parts("@if (condition === \"';'\") {hello}"), vec![tp![TokenType::BlockOpenStart, "if"], tp![TokenType::BlockParameter, "condition === \"';'\""], tp![TokenType::BlockOpenEnd], tp![TokenType::Text, "hello"], tp![TokenType::BlockClose], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_handle_a_semicolon_next_to_an_escaped_quote_used_in_a_block_parameter() {
            assert_eq!(tokenize_and_humanize_parts("@if (condition === \"\\\";\") {hello}"), vec![tp![TokenType::BlockOpenStart, "if"], tp![TokenType::BlockParameter, "condition === \"\\\";\""], tp![TokenType::BlockOpenEnd], tp![TokenType::Text, "hello"], tp![TokenType::BlockClose], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_mixed_text_and_html_content_in_a_block() {
            assert_eq!(tokenize_and_humanize_parts("@if (a === 1) {foo <b>bar</b> baz}"), vec![tp![TokenType::BlockOpenStart, "if"], tp![TokenType::BlockParameter, "a === 1"], tp![TokenType::BlockOpenEnd], tp![TokenType::Text, "foo "], tp![TokenType::TagOpenStart, "", "b"], tp![TokenType::TagOpenEnd], tp![TokenType::Text, "bar"], tp![TokenType::TagClose, "", "b"], tp![TokenType::Text, " baz"], tp![TokenType::BlockClose], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_html_tags_with_attributes_containing_curly_braces_inside_blocks() {
            assert_eq!(tokenize_and_humanize_parts("@if (a === 1) {<div a=\"}\" b=\"{\"></div>}"), vec![tp![TokenType::BlockOpenStart, "if"], tp![TokenType::BlockParameter, "a === 1"], tp![TokenType::BlockOpenEnd], tp![TokenType::TagOpenStart, "", "div"], tp![TokenType::AttrName, "", "a"], tp![TokenType::AttrQuote, "\""], tp![TokenType::AttrValueText, "}"], tp![TokenType::AttrQuote, "\""], tp![TokenType::AttrName, "", "b"], tp![TokenType::AttrQuote, "\""], tp![TokenType::AttrValueText, "{"], tp![TokenType::AttrQuote, "\""], tp![TokenType::TagOpenEnd], tp![TokenType::TagClose, "", "div"], tp![TokenType::BlockClose], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_html_tags_with_attribute_containing_block_syntax() {
            assert_eq!(tokenize_and_humanize_parts("<div a=\"@if (foo) {}\"></div>"), vec![tp![TokenType::TagOpenStart, "", "div"], tp![TokenType::AttrName, "", "a"], tp![TokenType::AttrQuote, "\""], tp![TokenType::AttrValueText, "@if (foo) {}"], tp![TokenType::AttrQuote, "\""], tp![TokenType::TagOpenEnd], tp![TokenType::TagClose, "", "div"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_nested_blocks() {
            assert_eq!(tokenize_and_humanize_parts("@if (a) {hello a@if {hello unnamed@if (b) {hello b@if (c) {hello c}}}}"), vec![tp![TokenType::BlockOpenStart, "if"], tp![TokenType::BlockParameter, "a"], tp![TokenType::BlockOpenEnd], tp![TokenType::Text, "hello a"], tp![TokenType::BlockOpenStart, "if"], tp![TokenType::BlockOpenEnd], tp![TokenType::Text, "hello unnamed"], tp![TokenType::BlockOpenStart, "if"], tp![TokenType::BlockParameter, "b"], tp![TokenType::BlockOpenEnd], tp![TokenType::Text, "hello b"], tp![TokenType::BlockOpenStart, "if"], tp![TokenType::BlockParameter, "c"], tp![TokenType::BlockOpenEnd], tp![TokenType::Text, "hello c"], tp![TokenType::BlockClose], tp![TokenType::BlockClose], tp![TokenType::BlockClose], tp![TokenType::BlockClose], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_a_block_containing_an_expansion() {
            let result = tokenize_and_humanize_parts_with_options("@defer {{one.two, three, =4 {four} =5 {five} foo {bar} }}", &TokenizeOptions { tokenize_expansion_forms: Some(true), ..Default::default() });
            assert_eq!(result, vec![tp![TokenType::BlockOpenStart, "defer"], tp![TokenType::BlockOpenEnd], tp![TokenType::ExpansionFormStart], tp![TokenType::RawText, "one.two"], tp![TokenType::RawText, "three"], tp![TokenType::ExpansionCaseValue, "=4"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "four"], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionCaseValue, "=5"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "five"], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionCaseValue, "foo"], tp![TokenType::ExpansionCaseExpStart], tp![TokenType::Text, "bar"], tp![TokenType::ExpansionCaseExpEnd], tp![TokenType::ExpansionFormEnd], tp![TokenType::BlockClose], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_a_block_containing_an_interpolation() {
            assert_eq!(tokenize_and_humanize_parts("@defer {{{message}}}"), vec![tp![TokenType::BlockOpenStart, "defer"], tp![TokenType::BlockOpenEnd], tp![TokenType::Text, ""], tp![TokenType::Interpolation, "{{", "message", "}}"], tp![TokenType::Text, ""], tp![TokenType::BlockClose], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_an_incomplete_block_start_without_parameters_with_surrounding_text() {
            assert_eq!(tokenize_and_humanize_parts("My email frodo@for.com"), vec![tp![TokenType::Text, "My email frodo"], tp![TokenType::IncompleteBlockOpen, "for"], tp![TokenType::Text, ".com"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_an_incomplete_block_start_at_the_end_of_the_input() {
            assert_eq!(tokenize_and_humanize_parts("My favorite console is @switch"), vec![tp![TokenType::Text, "My favorite console is "], tp![TokenType::IncompleteBlockOpen, "switch"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_an_incomplete_block_start_with_parentheses_but_without_params() {
            assert_eq!(tokenize_and_humanize_parts("Use the @for() block"), vec![tp![TokenType::Text, "Use the "], tp![TokenType::IncompleteBlockOpen, "for"], tp![TokenType::Text, "block"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_an_incomplete_block_start_with_parentheses_and_params() {
            assert_eq!(tokenize_and_humanize_parts("This is the @if({alias: \"foo\"}) expression"), vec![tp![TokenType::Text, "This is the "], tp![TokenType::IncompleteBlockOpen, "if"], tp![TokenType::BlockParameter, "{alias: \"foo\"}"], tp![TokenType::Text, "expression"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_at_as_text() {
            assert_eq!(tokenize_and_humanize_parts("@"), vec![tp![TokenType::Text, "@"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_space_followed_by_at_as_text() {
            assert_eq!(tokenize_and_humanize_parts(" @"), vec![tp![TokenType::Text, " @"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_at_followed_by_space_as_text() {
            assert_eq!(tokenize_and_humanize_parts("@ "), vec![tp![TokenType::Text, "@ "], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_at_followed_by_newline_and_text_as_text() {
            assert_eq!(tokenize_and_humanize_parts("@\nfoo"), vec![tp![TokenType::Text, "@\nfoo"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_at_in_the_middle_of_text_as_text() {
            assert_eq!(tokenize_and_humanize_parts("foo bar @ baz clink"), vec![tp![TokenType::Text, "foo bar @ baz clink"], tp![TokenType::Eof]]);
        }

        #[test]
        fn should_parse_incomplete_block_with_space_then_name_as_text() {
            assert_eq!(tokenize_and_humanize_parts("@ if"), vec![tp![TokenType::Text, "@ if"], tp![TokenType::Eof]]);
        }

    }

}
