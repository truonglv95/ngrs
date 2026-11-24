//! 1:1 port of `@angular/compiler/test/expression_parser/parser_spec.ts`

use ngrs_compiler::expression_parser::{
    AST, ASTWithSource, AbsoluteSourceSpan, Lexer, LiteralMapKey, ParseSpan, Parser,
    SplitInterpolation, TemplateBinding, TemplateBindingParseResult,
};
use ngrs_compiler::util::ParseError;

use super::utils::{
    get_fake_span, get_fake_span_with_file, js_substring, unparse, unparse_with_span, validate,
};

fn create_parser() -> Parser {
    Parser::new(Lexer::new())
}

fn parse_action(text: &str) -> ASTWithSource {
    create_parser().parse_action(text, &get_fake_span(), 0)
}

fn parse_binding(text: &str) -> ASTWithSource {
    create_parser().parse_binding(text, &get_fake_span(), 0)
}

fn parse_template_bindings(attribute: &str) -> Vec<TemplateBinding> {
    parse_template_bindings_with_url(attribute, "foo.html")
}

fn parse_template_bindings_with_url(attribute: &str, template_url: &str) -> Vec<TemplateBinding> {
    let result = parse_template_bindings_raw(attribute, template_url);
    assert_eq!(result.errors, Vec::new(), "unexpected errors for {attribute}");
    assert_eq!(
        result.warnings,
        Vec::<String>::new(),
        "unexpected warnings for {attribute}"
    );
    result.template_bindings
}

fn expect_parse_template_bindings_error(attribute: &str, error: &str) {
    let result = parse_template_bindings_raw(attribute, "foo.html");
    assert!(
        !result.errors.is_empty(),
        "expected error for {attribute}, got none"
    );
    assert_eq!(result.errors[0].msg, error);
}

fn parse_template_bindings_raw(attribute: &str, template_url: &str) -> TemplateBindingParseResult {
    // Matches `/^\*(.+)="(.*)"$/`
    assert!(
        attribute.starts_with('*') && attribute.ends_with('"'),
        "failed to extract key and value from {attribute}"
    );
    let eq_quote = attribute
        .find("=\"")
        .unwrap_or_else(|| panic!("failed to extract key and value from {attribute}"));
    let key = &attribute[1..eq_quote];
    assert!(
        !key.is_empty(),
        "failed to extract key and value from {attribute}"
    );
    let value = &attribute[eq_quote + 2..attribute.len() - 1];
    let abs_key_offset = 1; // skip the * prefix
    let abs_value_offset = attribute.find('=').unwrap() + "=\"".len();
    let parser = create_parser();
    parser.parse_template_bindings(
        key,
        value,
        &get_fake_span_with_file(template_url),
        abs_key_offset,
        abs_value_offset,
    )
}

fn parse_interpolation(text: &str) -> Option<ASTWithSource> {
    create_parser().parse_interpolation(text, &get_fake_span(), 0, None)
}

fn split_interpolation(text: &str) -> SplitInterpolation {
    let mut errors = Vec::new();
    create_parser().split_interpolation(text, &get_fake_span(), &mut errors, None)
}

fn parse_simple_binding(text: &str) -> ASTWithSource {
    create_parser().parse_simple_binding(text, &get_fake_span(), 0)
}

fn check_interpolation(exp: &str) {
    check_interpolation_expected(exp, exp);
}

fn check_interpolation_expected(exp: &str, expected: &str) {
    let ast = parse_interpolation(exp)
        .unwrap_or_else(|| panic!("Failed to parse expression \"{exp}\""));
    assert_eq!(unparse(&ast), expected, "for {exp:?}");
    validate(&ast);
}

fn check_binding(exp: &str) {
    check_binding_expected(exp, exp);
}

fn check_binding_expected(exp: &str, expected: &str) {
    let ast = parse_binding(exp);
    assert_eq!(unparse(&ast), expected, "for {exp:?}");
    validate(&ast);
}

fn check_action(exp: &str) {
    check_action_expected(exp, exp);
}

fn check_action_expected(exp: &str, expected: &str) {
    let ast = parse_action(exp);
    assert_eq!(unparse(&ast), expected, "for {exp:?}");
    validate(&ast);
}

fn expect_error(errors: &[ParseError], message: &str, error_count: Option<usize>) {
    if let Some(count) = error_count {
        assert_eq!(
            errors.len(),
            count,
            "expected {count} errors, got {}: {:?}",
            errors.len(),
            errors
        );
    } else {
        assert!(
            !errors.is_empty(),
            "expected at least 1 error containing {message:?}, got none"
        );
    }

    for error in errors {
        if error.msg.contains(message) {
            return;
        }
    }
    let err_msgs = errors
        .iter()
        .map(|err| err.msg.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    panic!(
        "Expected an error containing \"{message}\" to be reported, but got the errors:\n{err_msgs}"
    );
}

fn expect_action_error(text: &str, message: &str) {
    let ast = validate(parse_action(text));
    expect_error(&ast.errors, message, None);
}

fn expect_action_error_count(text: &str, message: &str, error_count: usize) {
    let ast = validate(parse_action(text));
    expect_error(&ast.errors, message, Some(error_count));
}

fn expect_binding_error(text: &str, message: &str) {
    let ast = validate(parse_binding(text));
    expect_error(&ast.errors, message, None);
}

fn expect_binding_error_count(text: &str, message: &str, error_count: usize) {
    let ast = validate(parse_binding(text));
    expect_error(&ast.errors, message, Some(error_count));
}

fn check_action_with_error(text: &str, expected: &str, error: &str) {
    check_action_expected(text, expected);
    expect_action_error(text, error);
}

fn raw_span(span: AbsoluteSourceSpan) -> [usize; 2] {
    [span.start, span.end]
}

fn assert_contains_pair(list: &[(String, String)], expected: (&str, &str)) {
    assert!(
        list.iter()
            .any(|(a, b)| a == expected.0 && b == expected.1),
        "Expected {list:?} to contain {expected:?}"
    );
}

fn to_str_pairs(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(a, b)| ((*a).to_string(), (*b).to_string()))
        .collect()
}

mod parser {
    use super::*;

    mod parse_action_tests {
        use super::*;

        #[test]
        fn should_parse_numbers() {
            check_action("1");
        }

        #[test]
        fn should_parse_strings() {
            check_action_expected("'1'", "\"1\"");
            check_action("\"1\"");
        }

        #[test]
        fn should_parse_null() {
            check_action("null");
        }

        #[test]
        fn should_parse_undefined() {
            check_action("undefined");
        }

        #[test]
        fn should_parse_unary_minus_and_plus_expressions() {
            check_action_expected("-1", "-1");
            check_action_expected("+1", "+1");
            check_action_expected("-'1'", "-\"1\"");
            check_action_expected("+'1'", "+\"1\"");
        }

        #[test]
        fn should_parse_unary_not_expressions() {
            check_action("!true");
            check_action("!!true");
            check_action("!!!true");
        }

        #[test]
        fn should_parse_postfix_not_expression() {
            check_action("true!");
            check_action("a!.b");
            check_action("a!!!!.b");
            check_action("a!()");
            check_action("a.b!()");
        }

        #[test]
        fn should_parse_exponentiation_expressions() {
            check_action_expected("1*2**3", "1 * 2 ** 3");
        }

        #[test]
        fn should_allow_inc_and_dec_on_the_left_hand_side_of_exponentiation() {
            check_action("a++ ** 2");
            check_action("++a ** 2");
            check_action("a-- ** 2");
            check_action("--a ** 2");
            check_action("a.b++ ** 2");
            check_action("a[0]++ ** 2");
            check_action("2 ** a++");
            check_action("a ** b++ ** c");
        }

        #[test]
        fn should_not_allow_other_unary_operators_on_the_left_hand_side_of_exponentiation() {
            let error = "Unary operator used immediately before exponentiation expression";
            expect_action_error("-a ** 2", error);
            expect_action_error("+a ** 2", error);
            expect_action_error("!a ** 2", error);
            expect_action_error("typeof a ** 2", error);
            expect_action_error("void a ** 2", error);
        }

        #[test]
        fn should_parse_multiplicative_expressions() {
            check_action_expected("3*4/2%5", "3 * 4 / 2 % 5");
        }

        #[test]
        fn should_parse_additive_expressions() {
            check_action("3 + 6 - 2");
        }

        #[test]
        fn should_parse_relational_expressions() {
            check_action("2 < 3");
            check_action("2 > 3");
            check_action("2 <= 2");
            check_action("2 >= 2");
            check_action("\"key\" in obj");
            check_action("foo instanceof Foo");
        }

        #[test]
        fn should_parse_equality_expressions() {
            check_action("2 == 3");
            check_action("2 != 3");
        }

        #[test]
        fn should_parse_strict_equality_expressions() {
            check_action("2 === 3");
            check_action("2 !== 3");
        }

        #[test]
        fn should_parse_expressions() {
            check_action("true && true");
            check_action("true || false");
            check_action("null ?? 0");
            check_action("null ?? undefined ?? 0");
        }

        #[test]
        fn should_parse_typeof_expression() {
            check_action("typeof {} === \"object\"");
            check_action("(!(typeof {} === \"number\"))");
        }

        #[test]
        fn should_parse_void_expression() {
            check_action("void 0");
            check_action("(!(void 0))");
        }

        #[test]
        fn should_parse_grouped_expressions() {
            check_action("(1 + 2) * 3");
        }

        #[test]
        fn should_parse_in_expressions() {
            check_action_expected("'key' in obj", "\"key\" in obj");
            check_action_expected("('key' in obj) && true", "(\"key\" in obj) && true");
            check_action_expected("'in' in {in: foo}", "\"in\" in {in: foo}");
        }

        #[test]
        fn should_throw_on_invalid_in_expressions() {
            expect_action_error("in", "Unexpected token in");
            expect_action_error("in foo", "Unexpected token in");
            expect_action_error(
                "'foo' in",
                "Unexpected end of expression: 'foo' in at the end of the expression ['foo' in]",
            );
        }

        #[test]
        fn should_ignore_comments_in_expressions() {
            check_action_expected("a //comment", "a");
        }

        #[test]
        fn should_parse_instanceof_expressions() {
            check_action_expected("obj instanceof MyClass", "obj instanceof MyClass");
            check_action_expected(
                "(obj instanceof MyClass) || false",
                "(obj instanceof MyClass) || false",
            );
        }

        #[test]
        fn should_retain_double_slash_in_string_literals() {
            check_action_expected("\"http://www.google.com\"", "\"http://www.google.com\"");
        }

        #[test]
        fn should_parse_an_empty_string() {
            check_action("");
        }

        #[test]
        fn should_parse_assignment_operators_with_property_reads() {
            check_action("a = b");
            check_action("a += b");
            check_action("a -= b");
            check_action("a *= b");
            check_action("a /= b");
            check_action("a %= b");
            check_action("a **= b");
            check_action("a &&= b");
            check_action("a ||= b");
            check_action("a ??= b");
        }

        #[test]
        fn should_parse_assignment_operators_with_keyed_reads() {
            check_action("a[0] = b");
            check_action("a[0] += b");
            check_action("a[0] -= b");
            check_action("a[0] *= b");
            check_action("a[0] /= b");
            check_action("a[0] %= b");
            check_action("a[0] **= b");
            check_action("a[0] &&= b");
            check_action("a[0] ||= b");
            check_action("a[0] ??= b");
        }

        #[test]
        fn should_parse_prefix_inc_and_dec() {
            check_action("++a");
            check_action("--a");
            check_action("++a.b");
            check_action("--a.b");
            check_action("++a[0]");
            check_action("--a[0]");
            check_action_expected("++this.a", "++a");
            check_action_expected("--this.a", "--a");
            check_action("++a!");
            check_action("--a!");
            check_action("++(a)");
            check_action("--(a)");
        }

        #[test]
        fn should_parse_postfix_inc_and_dec() {
            check_action("a++");
            check_action("a--");
            check_action("a.b++");
            check_action("a.b--");
            check_action("a[0]++");
            check_action("a[0]--");
            check_action_expected("this.a++", "a++");
            check_action_expected("this.a--", "a--");
            check_action("a!++");
            check_action("a!--");
            check_action("(a)++");
            check_action("(a)--");
        }

        #[test]
        fn should_parse_consecutive_unary_expressions() {
            check_action_expected("- - foo++", "- -foo++");
            check_action_expected("+ + foo++", "+ +foo++");
            check_action_expected("- ++foo", "-++foo");
            check_action_expected("+ --foo", "+--foo");
            check_action_expected("a+++b", "a++ + b");
            check_action_expected("a---b", "a-- - b");
            check_action_expected("a+++b+++c", "a++ + b++ + c");
            check_action_expected("a+++ +b", "a++ + +b");
            check_action_expected("a+ ++b", "a + ++b");
            check_action_expected("a- --b", "a - --b");
            check_action("a - -b");
            check_action_expected("a + + b", "a + +b");
        }

        #[test]
        fn should_bind_inc_and_dec_tighter_than_the_other_unary_operators() {
            check_action("-a++");
            check_action("+a++");
            check_action("!a++");
            check_action("-a--");
            check_action("typeof a++");
            check_action("void a++");
        }

        #[test]
        fn should_allow_inc_and_dec_expressions_as_operands_of_other_operators() {
            check_action("a++ instanceof b");
            check_action("a++ in o");
            check_action("a++ < 3");
            check_action("a++ * 2");
            check_action("a++ ?? b");
            check_action("a ? b++ : c--");
            check_action("o[a++]");
            check_action("f(a++)");
            check_action("[a++]");
            check_action("{x: a++}");
            check_action("c = a++");
            check_action("c += a++");
            check_action("a.b[c++].d++");
            check_action("a++ + ++a");
        }

        mod literals {
            use super::*;

            #[test]
            fn should_parse_array() {
                check_action("[1][0]");
                check_action("[[1]][0][0]");
                check_action("[]");
                check_action("[].length");
                check_action("[1, 2].length");
                check_action_expected("[1, 2,]", "[1, 2]");
            }

            #[test]
            fn should_parse_map() {
                check_action("{}");
                check_action("{a: 1, \"b\": 2}[2]");
                check_action("{}[\"a\"]");
                check_action_expected("{a: 1, b: 2,}", "{a: 1, b: 2}");
            }

            #[test]
            fn should_only_allow_identifier_string_or_keyword_as_map_key() {
                expect_action_error("{(:0}", "expected identifier, keyword, or string");
                expect_action_error("{1234:0}", "expected identifier, keyword, or string");
                expect_action_error("{#myField:0}", "expected identifier, keyword or string");
            }

            #[test]
            fn should_parse_property_shorthand_declarations() {
                check_action_expected("{a, b, c}", "{a: a, b: b, c: c}");
                check_action_expected("{a: 1, b}", "{a: 1, b: b}");
                check_action_expected("{a, b: 1}", "{a: a, b: 1}");
                check_action_expected("{a: 1, b, c: 2}", "{a: 1, b: b, c: 2}");
            }

            #[test]
            fn should_not_allow_property_shorthand_declaration_on_quoted_properties() {
                expect_action_error("{\"a-b\"}", "expected : at column 7");
            }

            #[test]
            fn should_not_infer_invalid_identifiers_as_shorthand_property_declarations() {
                expect_action_error("{a.b}", "expected } at column 3");
                expect_action_error("{a[\"b\"]}", "expected } at column 3");
                expect_action_error("{1234}", " expected identifier, keyword, or string at column 2");
            }

            #[test]
            fn should_parse_spread_assignments_in_object_literals() {
                check_action("{...foo}");
                check_action("{one: 1, ...foo, two: 2}");
                check_action("{...foo, middle: true, ...bar}");
                check_action("{...{...{...{foo: 1}}}}");
            }

            #[test]
            fn should_spread_elements_in_array_literals() {
                check_action("[...foo]");
                check_action("[1, ...foo, 2]");
                check_action("[...foo, middle, ...bar]");
                check_action("[...[...[...[1]]]]");
                check_action("[a, ...b, ...[1, 2, 3]]");
            }
        }

        mod member_access {
            use super::*;

            #[test]
            fn should_parse_field_access() {
                check_action("a");
                check_action_expected("this.a", "a");
                check_action("a.a");
            }

            #[test]
            fn should_error_for_private_identifiers_with_implicit_receiver() {
                check_action_with_error(
                    "#privateField",
                    "",
                    "Private identifiers are not supported. Unexpected private identifier: #privateField at column 1",
                );
            }

            #[test]
            fn should_only_allow_identifier_or_keyword_as_member_names() {
                check_action_with_error("x.", "x.", "identifier or keyword");
                check_action_with_error("x.(", "x.", "identifier or keyword");
                check_action_with_error("x. 1234", "x.", "identifier or keyword");
                check_action_with_error("x.\"foo\"", "x.", "identifier or keyword");
                check_action_with_error(
                    "x.#privateField",
                    "x.",
                    "Private identifiers are not supported. Unexpected private identifier: #privateField, expected identifier or keyword",
                );
            }

            #[test]
            fn should_parse_safe_field_access() {
                check_action("a?.a");
                check_action("a.a?.a");
            }

            #[test]
            fn should_parse_incomplete_safe_field_accesses() {
                check_action_with_error("a?.a.", "a?.a.", "identifier or keyword");
                check_action_with_error("a.a?.a.", "a.a?.a.", "identifier or keyword");
                check_action_with_error("a.a?.a?. 1234", "a.a?.a?.", "identifier or keyword");
            }
        }

        mod property_write {
            use super::*;

            #[test]
            fn should_parse_property_writes() {
                check_action("a.a = 1 + 2");
                check_action_expected("this.a.a = 1 + 2", "a.a = 1 + 2");
                check_action("a.a.a = 1 + 2");
            }

            mod malformed_property_writes {
                use super::*;

                #[test]
                fn should_recover_on_empty_rvalues() {
                    check_action_with_error("a.a = ", "a.a = ", "Unexpected end of expression");
                }

                #[test]
                fn should_recover_on_incomplete_rvalues() {
                    check_action_with_error(
                        "a.a = 1 + ",
                        "a.a = 1 + ",
                        "Unexpected end of expression",
                    );
                }

                #[test]
                fn should_recover_on_missing_properties() {
                    check_action_with_error(
                        "a. = 1",
                        "a. = 1",
                        "Expected identifier for property access at column 2",
                    );
                }

                #[test]
                fn should_error_on_writes_after_a_property_write() {
                    let ast = parse_action("a.a = 1 = 2");
                    assert_eq!(unparse(&ast), "a.a = 1");
                    validate(&ast);

                    assert_eq!(ast.errors.len(), 1);
                    assert!(ast.errors[0].msg.contains("Unexpected token '='"));
                }
            }
        }

        mod calls {
            use super::*;

            #[test]
            fn should_parse_calls() {
                check_action("fn()");
                check_action("add(1, 2)");
                check_action("a.add(1, 2)");
                check_action("fn().add(1, 2)");
                check_action("fn()(1, 2)");
            }

            #[test]
            fn should_parse_an_empty_expr_with_a_correct_span_for_a_trailing_empty_argument() {
                let parsed = parse_action("fn(1, )");
                let call = match &parsed.ast {
                    AST::Call(c) => c,
                    other => panic!("expected Call, got {other:?}"),
                };
                let empty = match &call.args[1] {
                    AST::EmptyExpr(e) => e,
                    other => panic!("expected EmptyExpr, got {other:?}"),
                };
                assert_eq!([empty.source_span.start, empty.source_span.end], [5, 6]);
            }

            #[test]
            fn should_parse_safe_calls() {
                check_action("fn?.()");
                check_action("add?.(1, 2)");
                check_action("a.add?.(1, 2)");
                check_action("a?.add?.(1, 2)");
                check_action("fn?.().add?.(1, 2)");
                check_action("fn?.()?.(1, 2)");
            }

            #[test]
            fn should_parse_rest_arguments_in_calls() {
                check_action("fn(...foo)");
                check_action("fn(1, ...foo, 2)");
                check_action("fn(...foo, middle, ...bar)");
                check_action("fn(a, ...b, ...[1, 2, 3])");
            }

            #[test]
            fn should_parse_rest_arguments_in_safe_calls() {
                check_action("fn?.(...foo)");
                check_action("fn?.(1, ...foo, 2)");
                check_action("fn?.(...foo, middle, ...bar)");
                check_action("fn?.(a, ...b, ...[1, 2, 3])");
            }
        }

        mod keyed_read {
            use super::*;

            #[test]
            fn should_parse_keyed_reads() {
                check_binding("a[\"a\"]");
                check_binding_expected("this.a[\"a\"]", "a[\"a\"]");
                check_binding("a.a[\"a\"]");
            }

            #[test]
            fn should_parse_safe_keyed_reads() {
                check_binding("a?.[\"a\"]");
                check_binding_expected("this.a?.[\"a\"]", "a?.[\"a\"]");
                check_binding("a.a?.[\"a\"]");
                check_binding_expected("a.a?.[\"a\" | foo]", "a.a?.[(\"a\" | foo)]");
            }

            mod malformed_keyed_reads {
                use super::*;

                #[test]
                fn should_recover_on_missing_keys() {
                    check_action_with_error("a[]", "a[]", "Key access cannot be empty");
                }

                #[test]
                fn should_recover_on_incomplete_expression_keys() {
                    check_action_with_error("a[1 + ]", "a[1 + ]", "Unexpected token ]");
                }

                #[test]
                fn should_recover_on_unterminated_keys() {
                    check_action_with_error(
                        "a[1 + 2",
                        "a[1 + 2]",
                        "Missing expected ] at the end of the expression",
                    );
                }

                #[test]
                fn should_recover_on_incomplete_and_unterminated_keys() {
                    check_action_with_error(
                        "a[1 + ",
                        "a[1 + ]",
                        "Missing expected ] at the end of the expression",
                    );
                }
            }
        }

        mod keyed_write {
            use super::*;

            #[test]
            fn should_parse_keyed_writes() {
                check_action("a[\"a\"] = 1 + 2");
                check_action_expected("this.a[\"a\"] = 1 + 2", "a[\"a\"] = 1 + 2");
                check_action("a.a[\"a\"] = 1 + 2");
            }

            #[test]
            fn should_report_on_safe_keyed_writes() {
                expect_action_error("a?.[\"a\"] = 123", "cannot be used in the assignment");
            }

            mod malformed_keyed_writes {
                use super::*;

                #[test]
                fn should_recover_on_empty_rvalues() {
                    check_action_with_error(
                        "a[\"a\"] = ",
                        "a[\"a\"] = ",
                        "Unexpected end of expression",
                    );
                }

                #[test]
                fn should_recover_on_incomplete_rvalues() {
                    check_action_with_error(
                        "a[\"a\"] = 1 + ",
                        "a[\"a\"] = 1 + ",
                        "Unexpected end of expression",
                    );
                }

                #[test]
                fn should_recover_on_missing_keys() {
                    check_action_with_error("a[] = 1", "a[] = 1", "Key access cannot be empty");
                }

                #[test]
                fn should_recover_on_incomplete_expression_keys() {
                    check_action_with_error("a[1 + ] = 1", "a[1 + ] = 1", "Unexpected token ]");
                }

                #[test]
                fn should_recover_on_unterminated_keys() {
                    check_action_with_error("a[1 + 2 = 1", "a[1 + 2] = 1", "Missing expected ]");
                }

                #[test]
                fn should_recover_on_incomplete_and_unterminated_keys() {
                    let ast = parse_action("a[1 + = 1");
                    assert_eq!(unparse(&ast), "a[1 + ] = 1");
                    validate(&ast);

                    let errors: Vec<&str> = ast.errors.iter().map(|e| e.msg.as_str()).collect();
                    assert_eq!(errors.len(), 2);
                    assert!(errors[0].contains("Unexpected token ="));
                    assert!(errors[1].contains("Missing expected ]"));
                }

                #[test]
                fn should_error_on_writes_after_a_keyed_write() {
                    let ast = parse_action("a[1] = 1 = 2");
                    assert_eq!(unparse(&ast), "a[1] = 1");
                    validate(&ast);

                    assert_eq!(ast.errors.len(), 1);
                    assert!(ast.errors[0].msg.contains("Unexpected token '='"));
                }

                #[test]
                fn should_recover_on_parenthesized_empty_rvalues() {
                    let ast = parse_action("(a[1] = b) = c = d");
                    assert_eq!(unparse(&ast), "(a[1] = b)");
                    validate(&ast);

                    assert_eq!(ast.errors.len(), 1);
                    assert!(ast.errors[0].msg.contains("Unexpected token '='"));
                }
            }
        }

        mod conditional {
            use super::*;

            #[test]
            fn should_parse_ternary_conditional_expressions() {
                check_action("7 == 3 + 4 ? 10 : 20");
                check_action("false ? 10 : 20");
            }

            #[test]
            fn should_report_incorrect_ternary_operator_syntax() {
                expect_action_error(
                    "true?1",
                    "Conditional expression true?1 requires all 3 expressions",
                );
            }
        }

        mod assignment {
            use super::*;

            #[test]
            fn should_support_field_assignments() {
                check_action("a = 12");
                check_action("a.a.a = 123");
                check_action("a = 123; b = 234;");
            }

            #[test]
            fn should_report_on_safe_field_assignments() {
                expect_action_error("a?.a = 123", "cannot be used in the assignment");
            }

            #[test]
            fn should_support_array_updates() {
                check_action("a[0] = 200");
            }

            #[test]
            fn should_report_invalid_increment_decrement_expressions() {
                expect_action_error("-- foo++", "cannot be used in the assignment");
                expect_action_error("++ foo--", "cannot be used in the assignment");
                expect_action_error("a?.a++", "cannot be used in the assignment");
                expect_action_error("++a?.a", "cannot be used in the assignment");
                expect_action_error("a?.[0]++", "cannot be used in the assignment");
                expect_action_error("++a?.[0]", "cannot be used in the assignment");
                expect_action_error("5++", "cannot be used in the assignment");
                expect_action_error("++5", "cannot be used in the assignment");
                expect_action_error("foo()++", "cannot be used in the assignment");
                expect_action_error("++foo()", "cannot be used in the assignment");
                expect_action_error("---foo", "cannot be used in the assignment");
                expect_action_error("+++foo", "cannot be used in the assignment");
                expect_action_error("(foo++)++", "cannot be used in the assignment");
                expect_action_error("++(foo++)", "cannot be used in the assignment");
                expect_action_error("++foo++", "cannot be used in the assignment");
                expect_action_error("--foo--", "cannot be used in the assignment");
                expect_action_error("++foo--", "cannot be used in the assignment");
                expect_action_error("--foo++", "cannot be used in the assignment");
                expect_action_error("++ ++foo", "cannot be used in the assignment");
                expect_action_error("-- --foo", "cannot be used in the assignment");
                expect_action_error("++foo+++bar", "cannot be used in the assignment");
                expect_action_error("(-foo)++", "cannot be used in the assignment");
                expect_action_error("(foo + bar)++", "cannot be used in the assignment");
                expect_action_error("++(foo + bar)", "cannot be used in the assignment");
                expect_action_error("\"foo\"++", "cannot be used in the assignment");
            }

            #[test]
            fn should_report_unexpected_token_for_chained_postfix_operators() {
                expect_action_error("foo++ ++", "Unexpected token '++'");
                expect_action_error("foo-- --", "Unexpected token '--'");
                expect_action_error("foo+++++bar", "Unexpected token '++'");
                expect_action_error("foo-----bar", "Unexpected token '--'");
            }

            #[test]
            fn should_report_a_dangling_plus_or_minus_left_over_after_an_update_operator() {
                expect_action_error("a+++", "Unexpected end of expression");
                expect_action_error("a---", "Unexpected end of expression");
                expect_action_error("a++ +", "Unexpected end of expression");
                expect_action_error("a++-", "Unexpected end of expression");
                expect_action_error("++a+", "Unexpected end of expression");
                expect_action_error("a+++b+", "Unexpected end of expression");
                expect_action_error("foo.bar+++", "Unexpected end of expression");
                expect_action_error("foo[0]+++", "Unexpected end of expression");
            }

            #[test]
            fn should_report_a_increment_decrement_expression_with_no_target() {
                expect_action_error("++", "Unexpected end of expression");
                expect_action_error("--", "Unexpected end of expression");
                expect_action_error("+++", "Unexpected end of expression");
            }

            #[test]
            fn should_not_allow_member_access_or_calls_after_a_postfix_update() {
                expect_action_error("foo++.bar", "Unexpected token '.'");
                expect_action_error("foo++[0]", "Unexpected token '['");
                expect_action_error("foo++()", "Unexpected token '('");
                expect_action_error("foo--.bar", "Unexpected token '.'");
                expect_action_error("foo-- bar", "Unexpected token 'bar'");
            }

            #[test]
            fn should_not_allow_assigning_to_an_update_expression() {
                expect_action_error("foo++ = 1", "Unexpected token '='");
                expect_action_error("++foo = 1", "cannot be used in the assignment");
                expect_action_error("foo+++=bar", "Unexpected token '+='");
            }
        }

        #[test]
        fn should_error_when_using_pipes() {
            expect_action_error("x|blah", "Cannot have a pipe");
        }

        #[test]
        fn should_report_when_encountering_interpolation() {
            expect_action_error(
                "{{a()}}",
                "Got interpolation ({{}}) where expression was expected",
            );
        }

        #[test]
        fn should_not_report_interpolation_inside_a_string() {
            assert_eq!(parse_action("\"{{a()}}\"").errors, Vec::new());
            assert_eq!(parse_action("'{{a()}}'").errors, Vec::new());
            assert_eq!(parse_action("\"{{a('\\\"')}}\"").errors, Vec::new());
            assert_eq!(parse_action("'{{a(\"\\'\")}}'").errors, Vec::new());
        }

        mod template_literals {
            use super::*;

            #[test]
            fn should_parse_template_literals_without_interpolations() {
                check_binding("`hello world`");
                check_binding("`foo $`");
                check_binding("`foo }`");
                check_binding("`foo $ {}`");
            }

            #[test]
            fn should_parse_template_literals_with_interpolations() {
                check_binding("`hello ${name}`");
                check_binding("`${name} Johnson`");
                check_binding("`foo${bar}baz`");
                check_binding("`${a} - ${b} - ${c}`");
                check_binding("`foo ${{$: true}} baz`");
                check_binding("`foo ${`hello ${`${a} - b`}`} baz`");
                check_binding("[`hello ${name}`, `see ${name} later`]");
                check_binding("`hello ${name}` + 123");
            }

            #[test]
            fn should_parse_template_literals_with_pipes_inside_interpolations() {
                check_binding_expected(
                    "`hello ${name | capitalize}!!!`",
                    "`hello ${(name | capitalize)}!!!`",
                );
                check_binding_expected(
                    "`hello ${(name | capitalize)}!!!`",
                    "`hello ${((name | capitalize))}!!!`",
                );
            }

            #[test]
            fn should_parse_template_literals_in_objects_literals() {
                check_binding("{\"a\": `${name}`}");
                check_binding("{\"a\": `hello ${name}!`}");
                check_binding("{\"a\": `hello ${`hello ${`hello`}`}!`}");
                check_binding("{\"a\": `hello ${{\"b\": `hello`}}`}");
            }

            #[test]
            fn should_report_error_if_interpolation_is_empty() {
                // Even though an empty interpolation should result in an error,
                // we should retain the expression.
                check_binding("`hello ${}`");
                expect_binding_error(
                    "`hello ${}`",
                    "Template literal interpolation cannot be empty",
                );
            }

            #[test]
            fn should_not_report_errors_for_valid_interpolations() {
                for text in [
                    "`${a}`",
                    "`${a + b}`",
                    "`${foo.bar}`",
                    "`${condition ? a : b}`",
                    "`${a?.b}`",
                    "`${fn(a, [b, c])}`",
                    "`${{a: 1}.a}`",
                    "`${() => a}`",
                    "`${a | pipe: b}`",
                    "`before ${a} and ${b} after`",
                    "`outer ${`inner ${a}`}`",
                    "{\"key\": `${a}`}",
                    "tag`${a}`",
                ] {
                    assert_eq!(parse_binding(text).errors, Vec::new(), "context: {text}");
                }
            }

            #[test]
            fn should_report_an_error_if_an_interpolation_has_unexpected_tokens_after_the_expression()
            {
                expect_binding_error("`hello ${a b} world`", "Missing expected }");
                // Operators that are not supported in Angular expressions.
                expect_binding_error("`hello ${a & b} world`", "Missing expected }");
                expect_binding_error("`hello ${a, b} world`", "Missing expected }");
                // Interpolations that are nested inside of other constructs that expect a closing brace.
                expect_binding_error("`hello ${`nested ${a b}`} world`", "Missing expected }");
                expect_binding_error("{\"a\": `hello ${b c}`}", "Missing expected }");
                expect_binding_error("tag`hello ${a b} world`", "Missing expected }");
                expect_binding_error("`hello ${a | pipe b} world`", "Missing expected }");
                expect_action_error("`hello ${a; b} world`", "Missing expected }");
            }

            #[test]
            fn should_report_an_error_if_an_interpolation_is_not_closed() {
                expect_binding_error(
                    "`hello ${a",
                    "Missing expected } at the end of the expression",
                );
                expect_binding_error(
                    "`hello ${a ",
                    "Missing expected } at the end of the expression",
                );
            }

            #[test]
            fn should_report_an_error_if_a_template_literal_with_an_interpolation_is_not_closed() {
                expect_binding_error_count("`hello ${a}", "Unterminated template literal", 1);
                expect_binding_error_count("`hello ${a} world", "Unterminated template literal", 1);
                expect_binding_error_count(
                    "`hello ${a} and ${b} world",
                    "Unterminated template literal",
                    1,
                );
            }

            #[test]
            fn should_retain_all_the_elements_and_expressions_of_a_malformed_template_literal() {
                for text in [
                    "`before ${a b} after`",
                    "`before ${a b} ${c d} after`",
                    "`before ${a & b} after`",
                    "`before ${a; b} after`",
                ] {
                    let result = validate(parse_action(text));
                    let literal = match &result.ast {
                        AST::TemplateLiteral(t) => t,
                        other => panic!("expected TemplateLiteral for {text}, got {other:?}"),
                    };
                    assert!(!result.errors.is_empty(), "context: {text}");
                    assert_eq!(
                        literal.elements.len(),
                        literal.expressions.len() + 1,
                        "context: {text}"
                    );
                }
            }

            #[test]
            fn should_parse_tagged_template_literals_with_no_interpolations() {
                check_binding("tag`hello!`");
                check_binding("tags.first`hello!`");
                check_binding("tags[0]`hello!`");
                check_binding("tag()`hello!`");
                check_binding("(tag ?? otherTag)`hello!`");
                check_binding("tag!`hello!`");
            }

            #[test]
            fn should_parse_tagged_template_literals_with_interpolations() {
                check_binding("tag`hello ${name}!`");
                check_binding("tags.first`hello ${name}!`");
                check_binding("tags[0]`hello ${name}!`");
                check_binding("tag()`hello ${name}!`");
                check_binding("(tag ?? otherTag)`hello ${name}!`");
                check_binding("tag!`hello ${name}!`");
            }

            #[test]
            fn should_not_mistake_operator_for_tagged_literal_tag() {
                check_binding("typeof `hello!`");
                check_binding("typeof `hello ${name}!`");
            }
        }

        mod regular_expression_literals {
            use super::*;

            #[test]
            fn should_parse_a_regular_expression_literal_without_flags() {
                check_binding("/abc/");
                check_binding("/[a/]$/");
                check_binding("/a\\w+/");
                check_binding("/^http:\\/\\/foo\\.bar/");
            }

            #[test]
            fn should_parse_a_regular_expression_literal_with_flags() {
                check_binding("/abc/g");
                check_binding("/[a/]$/gi");
                check_binding("/a\\w+/gim");
                check_binding("/^http:\\/\\/foo\\.bar/i");
            }

            #[test]
            fn should_parse_a_regular_expression_that_is_a_part_of_other_expressions() {
                check_binding("/abc/.test(\"foo\")");
                check_binding("\"foo\".match(/(abc)/)[1].toUpperCase()");
                check_binding("/abc/.test(\"foo\") && something || somethingElse");
            }

            #[test]
            fn should_parse_a_regular_expression_literal_that_ends_with_an_escaped_slash() {
                check_binding("/^https?:\\/\\//");
                check_binding_expected("url.replace(/^\\//, \"\") //comment", "url.replace(/^\\//, \"\")");
            }

            #[test]
            fn should_report_invalid_regular_expression_flag() {
                expect_binding_error(
                    "\"foo\".match(/abc/O)",
                    "Unsupported regular expression flag \"O\"",
                );
            }

            #[test]
            fn should_report_duplicated_regular_expression_flags() {
                expect_binding_error(
                    "\"foo\".match(/abc/gig)",
                    "Duplicate regular expression flag \"g\"",
                );
            }
        }
    }

    mod parse_spans {
        use super::*;

        #[test]
        fn should_record_property_read_span() {
            let ast = parse_action("foo");
            let spans = unparse_with_span(&ast);
            assert_contains_pair(&spans, ("foo", "foo"));
            assert_contains_pair(&spans, ("foo", "[nameSpan] foo"));
        }

        #[test]
        fn should_record_accessed_property_read_span() {
            let ast = parse_action("foo.bar");
            let spans = unparse_with_span(&ast);
            assert_contains_pair(&spans, ("foo.bar", "foo.bar"));
            assert_contains_pair(&spans, ("foo.bar", "[nameSpan] bar"));
        }

        #[test]
        fn should_record_safe_property_read_span() {
            let ast = parse_action("foo?.bar");
            let spans = unparse_with_span(&ast);
            assert_contains_pair(&spans, ("foo?.bar", "foo?.bar"));
            assert_contains_pair(&spans, ("foo?.bar", "[nameSpan] bar"));
        }

        #[test]
        fn should_record_call_span() {
            let ast = parse_action("foo()");
            let spans = unparse_with_span(&ast);
            assert_contains_pair(&spans, ("foo()", "foo()"));
            assert_contains_pair(&spans, ("foo()", "[argumentSpan] "));
            assert_contains_pair(&spans, ("foo", "[nameSpan] foo"));
        }

        #[test]
        fn should_record_call_argument_span() {
            let ast = parse_action("foo(1 + 2)");
            let spans = unparse_with_span(&ast);
            assert_contains_pair(&spans, ("foo(1 + 2)", "[argumentSpan] 1 + 2"));
        }

        #[test]
        fn should_record_accessed_call_span() {
            let ast = parse_action("foo.bar()");
            let spans = unparse_with_span(&ast);
            assert_contains_pair(&spans, ("foo.bar()", "foo.bar()"));
            assert_contains_pair(&spans, ("foo.bar", "[nameSpan] bar"));
        }

        #[test]
        fn should_record_property_write_span() {
            let ast = parse_action("a = b");
            let spans = unparse_with_span(&ast);
            assert_contains_pair(&spans, ("a = b", "a = b"));
            assert_contains_pair(&spans, ("a", "[nameSpan] a"));
        }

        #[test]
        fn should_record_accessed_property_write_span() {
            let ast = parse_action("a.b = c");
            let spans = unparse_with_span(&ast);
            assert_contains_pair(&spans, ("a.b = c", "a.b = c"));
            assert_contains_pair(&spans, ("a.b", "[nameSpan] b"));
        }

        #[test]
        fn should_record_spans_for_untagged_template_literals_with_no_interpolations() {
            let ast = parse_action("`hello world`");
            let unparsed = unparse_with_span(&ast);
            assert_eq!(
                unparsed,
                to_str_pairs(&[
                    ("`hello world`", "`hello world`"),
                    ("hello world", "`hello world`"),
                ])
            );
        }

        #[test]
        fn should_record_spans_for_untagged_template_literals_with_interpolations() {
            let ast = parse_action("`before ${one} - ${two} - ${three} after`");
            let unparsed = unparse_with_span(&ast);
            assert_eq!(
                unparsed,
                to_str_pairs(&[
                    (
                        "`before ${one} - ${two} - ${three} after`",
                        "`before ${one} - ${two} - ${three} after`",
                    ),
                    ("before ", "`before "),
                    ("one", "one"),
                    ("one", "[nameSpan] one"),
                    ("", ""), // Implicit receiver
                    (" - ", " - "),
                    ("two", "two"),
                    ("two", "[nameSpan] two"),
                    ("", ""), // Implicit receiver
                    (" - ", " - "),
                    ("three", "three"),
                    ("three", "[nameSpan] three"),
                    ("", ""), // Implicit receiver
                    (" after", " after`"),
                ])
            );
        }

        #[test]
        fn should_record_spans_for_tagged_template_literal_with_no_interpolations() {
            let ast = parse_action("tag`text`");
            let unparsed = unparse_with_span(&ast);
            assert_eq!(
                unparsed,
                to_str_pairs(&[
                    ("tag`text`", "tag`text`"),
                    ("tag", "tag"),
                    ("tag", "[nameSpan] tag"),
                    ("", ""), // Implicit receiver
                    ("`text`", "`text`"),
                    ("text", "`text`"),
                ])
            );
        }

        #[test]
        fn should_record_spans_for_tagged_template_literal_with_interpolations() {
            let ast = parse_action("tag`before ${one} - ${two} - ${three} after`");
            let unparsed = unparse_with_span(&ast);
            assert_eq!(
                unparsed,
                to_str_pairs(&[
                    (
                        "tag`before ${one} - ${two} - ${three} after`",
                        "tag`before ${one} - ${two} - ${three} after`",
                    ),
                    ("tag", "tag"),
                    ("tag", "[nameSpan] tag"),
                    ("", ""), // Implicit receiver
                    (
                        "`before ${one} - ${two} - ${three} after`",
                        "`before ${one} - ${two} - ${three} after`",
                    ),
                    ("before ", "`before "),
                    ("one", "one"),
                    ("one", "[nameSpan] one"),
                    ("", ""), // Implicit receiver
                    (" - ", " - "),
                    ("two", "two"),
                    ("two", "[nameSpan] two"),
                    ("", ""), // Implicit receiver
                    (" - ", " - "),
                    ("three", "three"),
                    ("three", "[nameSpan] three"),
                    ("", ""), // Implicit receiver
                    (" after", " after`"),
                ])
            );
        }

        #[test]
        fn should_record_spans_for_binary_assignment_operations() {
            assert_eq!(
                unparse_with_span(&parse_action("a.b ??= c")),
                to_str_pairs(&[
                    ("a.b ??= c", "a.b ??= c"),
                    ("a.b", "a.b"),
                    ("a.b", "[nameSpan] b"),
                    ("a", "a"),
                    ("a", "[nameSpan] a"),
                    ("", ""),
                    ("c", "c"),
                    ("c", "[nameSpan] c"),
                    ("", " "),
                ])
            );
            assert_eq!(
                unparse_with_span(&parse_action("a[b] ||= c")),
                to_str_pairs(&[
                    ("a[b] ||= c", "a[b] ||= c"),
                    ("a[b]", "a[b]"),
                    ("a", "a"),
                    ("a", "[nameSpan] a"),
                    ("", ""),
                    ("b", "b"),
                    ("b", "[nameSpan] b"),
                    ("", ""),
                    ("c", "c"),
                    ("c", "[nameSpan] c"),
                    ("", " "),
                ])
            );
        }

        #[test]
        fn should_include_parenthesis_in_spans() {
            fn expect_span(input: &str) {
                let spans = unparse_with_span(&parse_binding(input));
                assert!(
                    spans.iter().any(|(_, src)| src == input),
                    "Expected {spans:?} to contain (_, {input:?})"
                );
            }

            expect_span("(foo) && (bar)");
            expect_span("(foo) || (bar)");
            expect_span("(foo) == (bar)");
            expect_span("(foo) === (bar)");
            expect_span("(foo) != (bar)");
            expect_span("(foo) !== (bar)");
            expect_span("(foo) > (bar)");
            expect_span("(foo) >= (bar)");
            expect_span("(foo) < (bar)");
            expect_span("(foo) <= (bar)");
            expect_span("(foo) + (bar)");
            expect_span("(foo) - (bar)");
            expect_span("(foo) * (bar)");
            expect_span("(foo) / (bar)");
            expect_span("(foo) % (bar)");
            expect_span("(foo) | pipe");
            expect_span("(foo)()");
            expect_span("(foo).bar");
            expect_span("(foo)?.bar");
            expect_span("(foo).bar = (baz)");
            expect_span("(foo | pipe) == false");
            expect_span("(((foo) && bar) || baz) === true");
        }

        #[test]
        fn should_produce_correct_span_for_typeof_expression() {
            let ast = parse_action("foo = typeof bar");

            assert_eq!(
                unparse_with_span(&ast),
                to_str_pairs(&[
                    ("foo = typeof bar", "foo = typeof bar"),
                    ("foo", "foo"),
                    ("foo", "[nameSpan] foo"),
                    ("", ""),
                    ("typeof bar", "typeof bar"),
                    ("bar", "bar"),
                    ("bar", "[nameSpan] bar"),
                    ("", " "),
                ])
            );
        }

        #[test]
        fn should_produce_correct_span_for_void_expression() {
            let ast = parse_action("foo = void bar");

            assert_eq!(
                unparse_with_span(&ast),
                to_str_pairs(&[
                    ("foo = void bar", "foo = void bar"),
                    ("foo", "foo"),
                    ("foo", "[nameSpan] foo"),
                    ("", ""),
                    ("void bar", "void bar"),
                    ("bar", "bar"),
                    ("bar", "[nameSpan] bar"),
                    ("", " "),
                ])
            );
        }

        #[test]
        fn should_record_span_for_a_regex_without_flags() {
            let ast = parse_binding("/^http:\\/\\/foo\\.bar/");
            assert_contains_pair(
                &unparse_with_span(&ast),
                ("/^http:\\/\\/foo\\.bar/", "/^http:\\/\\/foo\\.bar/"),
            );
        }

        #[test]
        fn should_record_span_for_a_regex_with_flags() {
            let ast = parse_binding("/^http:\\/\\/foo\\.bar/gim");
            assert_contains_pair(
                &unparse_with_span(&ast),
                ("/^http:\\/\\/foo\\.bar/gim", "/^http:\\/\\/foo\\.bar/gim"),
            );
        }

        #[test]
        fn should_record_span_for_literal_map_keys() {
            let ast = parse_binding("{one: 1, two: \"the number two\", three, \"four\": 4, ...five}");
            let literal = match &ast.ast {
                AST::LiteralMap(m) => m,
                other => panic!("expected LiteralMap, got {other:?}"),
            };
            let src = ast.source.as_deref().unwrap();
            let get_source = |span: ParseSpan| js_substring(src, span.start, span.end);

            assert_eq!(get_source(literal.keys[0].span()), "one");
            assert_eq!(get_source(literal.keys[1].span()), "two");
            assert_eq!(get_source(literal.keys[2].span()), "three");
            assert_eq!(get_source(literal.keys[3].span()), "\"four\"");
            assert_eq!(get_source(literal.keys[4].span()), "...");
        }

        #[test]
        fn should_record_span_for_spread_elements() {
            assert_eq!(
                unparse_with_span(&parse_binding("[...foo]")),
                to_str_pairs(&[
                    ("[...foo]", "[...foo]"),
                    ("...foo", "...foo"),
                    ("foo", "foo"),
                    ("foo", "[nameSpan] foo"),
                    ("", ""),
                ])
            );
        }

        #[test]
        fn should_record_span_for_rest_arguments_in_functions() {
            assert_eq!(
                unparse_with_span(&parse_binding("fn(1, ...foo)")),
                to_str_pairs(&[
                    ("fn(1, ...foo)", "fn(1, ...foo)"),
                    ("fn(1, ...foo)", "[argumentSpan] 1, ...foo"),
                    ("fn", "fn"),
                    ("fn", "[nameSpan] fn"),
                    ("", ""),
                    ("1", "1"),
                    ("...foo", "...foo"),
                    ("foo", "foo"),
                    ("foo", "[nameSpan] foo"),
                    ("", ""),
                ])
            );
        }
    }

    mod general_error_handling {
        use super::*;

        #[test]
        fn should_report_an_unexpected_token() {
            expect_action_error("[1,2] trac", "Unexpected token 'trac'");
        }

        #[test]
        fn should_report_reasonable_error_for_unconsumed_tokens() {
            expect_action_error(")", "Unexpected token ) at column 1 in [)]");
        }

        #[test]
        fn should_report_a_missing_expected_token() {
            expect_action_error("a(b", "Missing expected ) at the end of the expression [a(b]");
        }

        #[test]
        fn should_report_a_single_error_for_an_as_expression_inside_a_parenthesized_expression() {
            expect_action_error_count(
                "foo(($event.target as HTMLElement).value)",
                "Missing closing parentheses at column 20",
                1,
            );
            expect_action_error_count(
                "foo(((($event.target as HTMLElement))).value)",
                "Missing closing parentheses at column 22",
                1,
            );
        }
    }

    mod parse_binding_tests {
        use super::*;

        mod pipes {
            use super::*;

            #[test]
            fn should_parse_pipes() {
                check_binding_expected("a(b | c)", "a((b | c))");
                check_binding_expected("a.b(c.d(e) | f)", "a.b((c.d(e) | f))");
                check_binding_expected("[1, 2, 3] | a", "([1, 2, 3] | a)");
                check_binding_expected("{a: 1, \"b\": 2} | c", "({a: 1, \"b\": 2} | c)");
                check_binding_expected("a[b] | c", "(a[b] | c)");
                check_binding_expected("a?.b | c", "(a?.b | c)");
                check_binding_expected("true | a", "(true | a)");
                check_binding_expected("a | b:c | d", "((a | b:c) | d)");
                check_binding_expected("a | b:(c | d)", "(a | b:((c | d)))");
            }

            mod should_parse_incomplete_pipes {
                use super::*;

                #[test]
                fn should_parse_missing_pipe_names_end() {
                    let input = "a | b | ";
                    let output = "((a | b) | )";
                    let err = "Unexpected end of input, expected identifier or keyword";
                    check_binding_expected(input, output);
                    expect_binding_error(input, err);
                }

                #[test]
                fn should_parse_missing_pipe_names_middle() {
                    let input = "a | | b";
                    let output = "((a | ) | b)";
                    let err = "Unexpected token |, expected identifier or keyword";
                    check_binding_expected(input, output);
                    expect_binding_error(input, err);
                }

                #[test]
                fn should_parse_missing_pipe_names_start() {
                    let input = " | a | b";
                    let output = "(( | a) | b)";
                    let err = "Unexpected token |";
                    check_binding_expected(input, output);
                    expect_binding_error(input, err);
                }

                #[test]
                fn should_parse_missing_pipe_args_end() {
                    let input = "a | b | c: ";
                    let output = "((a | b) | c:)";
                    let err = "Unexpected end of expression";
                    check_binding_expected(input, output);
                    expect_binding_error(input, err);
                }

                #[test]
                fn should_parse_missing_pipe_args_middle() {
                    let input = "a | b: | c";
                    let output = "((a | b:) | c)";
                    let err = "Unexpected token |";
                    check_binding_expected(input, output);
                    expect_binding_error(input, err);
                }

                #[test]
                fn should_parse_incomplete_pipe_args() {
                    let input = "a | b: (a | ) + | c";
                    let output = "((a | b:((a | )) + ) | c)";
                    let err = "Unexpected token |";
                    check_binding_expected(input, output);
                    expect_binding_error(input, err);
                }

                #[test]
                fn should_parse_an_incomplete_pipe_with_a_source_span_that_includes_trailing_whitespace()
                {
                    let binding_text = "foo | ";
                    let parsed = parse_binding(binding_text);
                    let binding = match &parsed.ast {
                        AST::BindingPipe(b) => b,
                        other => panic!("expected BindingPipe, got {other:?}"),
                    };

                    // The sourceSpan should include all characters of the input.
                    assert_eq!(raw_span(binding.source_span), [0, binding_text.len()]);
                    // The nameSpan should be positioned at the end of the input.
                    assert_eq!(
                        raw_span(binding.name_span),
                        [binding_text.len(), binding_text.len()]
                    );
                }
            }

            #[test]
            fn should_only_allow_identifier_or_keyword_as_formatter_names() {
                expect_binding_error("\"Foo\"|(", "identifier or keyword");
                expect_binding_error("\"Foo\"|1234", "identifier or keyword");
                expect_binding_error("\"Foo\"|\"uppercase\"", "identifier or keyword");
                expect_binding_error("\"Foo\"|#privateIdentifier\"", "identifier or keyword");
            }

            #[test]
            fn should_not_crash_when_prefix_part_is_not_tokenizable() {
                check_binding_expected("\"a:b\"", "\"a:b\"");
            }
        }

        #[test]
        fn should_store_the_source_in_the_result() {
            assert_eq!(parse_binding("someExpr").source.as_deref(), Some("someExpr"));
        }

        #[test]
        fn should_report_chain_expressions() {
            expect_error(&parse_binding("1;2").errors, "contain chained expression", None);
        }

        #[test]
        fn should_report_assignment() {
            expect_error(&parse_binding("a=2").errors, "contain assignments", None);
        }

        #[test]
        fn should_report_update_operators_in_bindings() {
            expect_error(&parse_binding("a++").errors, "contain assignments", None);
            expect_error(&parse_binding("a--").errors, "contain assignments", None);
            expect_error(&parse_binding("++a").errors, "contain assignments", None);
            expect_error(&parse_binding("--a").errors, "contain assignments", None);
        }

        #[test]
        fn should_report_when_encountering_interpolation() {
            expect_binding_error(
                "{{a.b}}",
                "Got interpolation ({{}}) where expression was expected",
            );
        }

        #[test]
        fn should_not_report_interpolation_inside_a_string() {
            assert_eq!(parse_binding("\"{{exp}}\"").errors, Vec::new());
            assert_eq!(parse_binding("'{{exp}}'").errors, Vec::new());
            assert_eq!(parse_binding("'{{\\\"}}'").errors, Vec::new());
            assert_eq!(parse_binding("'{{\\'}}'").errors, Vec::new());
        }

        #[test]
        fn should_parse_conditional_expression() {
            check_binding("a < b ? a : b");
        }

        #[test]
        fn should_ignore_comments_in_bindings() {
            check_binding_expected("a //comment", "a");
        }

        #[test]
        fn should_retain_double_slash_in_string_literals() {
            check_binding_expected("\"http://www.google.com\"", "\"http://www.google.com\"");
        }

        #[test]
        fn should_expose_object_shorthand_information_in_ast() {
            let parser = Parser::new(Lexer::new());
            let ast = parser.parse_binding("{bla}", &get_fake_span(), 0);
            let map = match &ast.ast {
                AST::LiteralMap(m) => m,
                other => panic!("expected LiteralMap, got {other:?}"),
            };
            assert_eq!(map.keys.len(), 1);
            match &map.keys[0] {
                LiteralMapKey::Property(prop) => assert!(prop.is_shorthand_initialized),
                other @ LiteralMapKey::Spread(_) => panic!("expected Property key, got {other:?}"),
            }
        }

        mod arrow_functions {
            use super::*;

            #[test]
            fn should_parse_a_single_parameter_arrow_function() {
                check_binding("a => a");
            }

            #[test]
            fn should_parse_a_single_parameter_arrow_function_with_parentheses() {
                check_binding_expected("(a) => a", "a => a");
            }

            #[test]
            fn should_parse_an_arrow_function_with_not_parameters() {
                check_binding("() => 1");
            }

            #[test]
            fn should_parse_an_arrow_function_with_multiple_parameters() {
                check_binding("(a, b, c, d, e) => a / b + c * d");
            }

            #[test]
            fn should_parse_an_immediately_invoked_arrow_function() {
                check_binding("((a, b) => a + b)(1, 2)");
            }

            #[test]
            fn should_parse_an_arrow_function_that_returns_other_arrow_functions() {
                check_binding("(a, b) => c => (d, e) => () => a + b + c + d + e");
            }

            #[test]
            fn should_parse_an_arrow_function_that_returns_an_object_literal() {
                check_binding("() => ({a: 1, b: 2})");
            }

            #[test]
            fn should_parse_an_arrow_function_containing_an_assignment() {
                check_binding("(a, b) => c = a + b");
            }

            #[test]
            fn should_parse_an_arrow_function_containing_update_operators() {
                check_binding("a => a++");
                check_binding("a => a--");
                check_binding("a => ++a");
                check_binding("a => --a");
                check_binding_expected("(a) => a++", "a => a++");
            }

            #[test]
            fn should_be_able_to_pass_an_arrow_function_through_a_pipe() {
                check_binding_expected("(a, b) => a + b | pipe", "((a, b) => a + b | pipe)");
            }

            #[test]
            fn should_parse_an_arrow_function_that_returns_an_array() {
                check_binding("(a, b) => [a, b, foo]");
            }

            mod arrow_function_spans {
                use super::*;

                #[test]
                fn should_produce_spans_for_the_entire_arrow_function() {
                    assert_eq!(
                        unparse_with_span(&parse_binding("a => a")),
                        to_str_pairs(&[
                            ("a => a", "a => a"),
                            ("a", "a"),
                            ("a", "[nameSpan] a"),
                            ("", " "),
                        ])
                    );
                    assert_eq!(
                        unparse_with_span(&parse_binding("(a, b, c) => a + b + c")),
                        to_str_pairs(&[
                            ("(a, b, c) => a + b + c", "(a, b, c) => a + b + c"),
                            ("a + b + c", "a + b + c"),
                            ("a + b", "a + b"),
                            ("a", "a"),
                            ("a", "[nameSpan] a"),
                            ("", " "),
                            ("b", "b"),
                            ("b", "[nameSpan] b"),
                            ("", " "),
                            ("c", "c"),
                            ("c", "[nameSpan] c"),
                            ("", " "),
                        ])
                    );
                }

                #[test]
                fn should_produce_spans_for_the_arrow_function_parameters() {
                    let ast = parse_binding("(foo, bar, baz) => foo + bar + baz");
                    let arrow_fn = match &ast.ast {
                        AST::ArrowFunction(f) => f,
                        other => panic!("expected ArrowFunction, got {other:?}"),
                    };
                    let src = ast.source.as_deref().unwrap();
                    let get_source = |span: ParseSpan| js_substring(src, span.start, span.end);

                    assert_eq!(get_source(arrow_fn.parameters[0].span), "foo");
                    assert_eq!(get_source(arrow_fn.parameters[1].span), "bar");
                    assert_eq!(get_source(arrow_fn.parameters[2].span), "baz");
                }

                #[test]
                fn should_produce_spans_for_the_arrow_function_parameters_inside_an_interpolation()
                {
                    let ast = parse_interpolation("{{(foo, bar) => foo + bar}}").unwrap();
                    let interp = match &ast.ast {
                        AST::Interpolation(i) => i,
                        other => panic!("expected Interpolation, got {other:?}"),
                    };
                    let arrow_fn = match &interp.expressions[0] {
                        AST::ArrowFunction(f) => f,
                        other => panic!("expected ArrowFunction, got {other:?}"),
                    };
                    let src = ast.source.as_deref().unwrap();

                    assert_eq!(
                        js_substring(src, arrow_fn.parameters[0].span.start, arrow_fn.parameters[0].span.end),
                        "foo"
                    );
                    assert_eq!(
                        js_substring(
                            src,
                            arrow_fn.parameters[0].source_span.start,
                            arrow_fn.parameters[0].source_span.end
                        ),
                        "foo"
                    );
                    assert_eq!(
                        js_substring(src, arrow_fn.parameters[1].span.start, arrow_fn.parameters[1].span.end),
                        "bar"
                    );
                    assert_eq!(
                        js_substring(
                            src,
                            arrow_fn.parameters[1].source_span.start,
                            arrow_fn.parameters[1].source_span.end
                        ),
                        "bar"
                    );
                }

                #[test]
                fn should_produce_spans_for_an_unparenthesized_parameter_inside_an_interpolation() {
                    let template = "{{foo => foo}}";
                    let ast = create_parser()
                        .parse_interpolation(template, &get_fake_span(), 100, None)
                        .unwrap();
                    let interp = match &ast.ast {
                        AST::Interpolation(i) => i,
                        other => panic!("expected Interpolation, got {other:?}"),
                    };
                    let arrow_fn = match &interp.expressions[0] {
                        AST::ArrowFunction(f) => f,
                        other => panic!("expected ArrowFunction, got {other:?}"),
                    };

                    assert_eq!(ast.errors, Vec::new());
                    assert_eq!(arrow_fn.parameters[0].span, ParseSpan::new(2, 5));
                    assert_eq!(
                        arrow_fn.parameters[0].source_span,
                        AbsoluteSourceSpan::new(102, 105)
                    );
                }
            }

            mod arrow_function_validations {
                use super::*;

                #[test]
                fn should_not_allow_pipe_to_be_used_inside_an_arrow_function() {
                    expect_binding_error(
                        "(a, b) => (a + b | pipe)",
                        "Cannot have a pipe in an action expression",
                    );
                }

                #[test]
                fn should_report_an_error_for_an_arrow_function_with_a_body() {
                    expect_binding_error(
                        "() => {}",
                        "Multi-line arrow functions are not supported",
                    );
                }

                #[test]
                fn should_report_missing_comma_between_arrow_function_parameters() {
                    expect_binding_error("(a b) => a + b", "Missing expected ,");
                }

                #[test]
                fn should_report_arrow_function_parameter_starting_with_a_comma() {
                    expect_binding_error("(, a) => a", "Unexpected token ,");
                }

                #[test]
                fn should_report_arrow_function_parameter_with_a_trailing_comma() {
                    expect_binding_error("(a, ) => a", "Unexpected token )");
                }

                #[test]
                fn should_report_an_arrow_function_without_a_closing_paren() {
                    expect_binding_error(
                        "(a => a + 1",
                        "Missing closing parentheses at the end of the expression",
                    );
                }

                #[test]
                fn should_report_an_arrow_function_without_an_opening_paren() {
                    expect_binding_error("a) => a + 1", "Unexpected token ')'");
                }

                #[test]
                fn should_report_an_error_inside_the_arrow_function_expression() {
                    expect_binding_error(
                        "(a) => a. + 1",
                        "Unexpected token +, expected identifier or keyword",
                    );
                }

                #[test]
                fn should_report_an_error_for_chained_expression_in_arrow_function() {
                    expect_binding_error(
                        "() => foo(); bar()",
                        "Binding expression cannot contain chained expression",
                    );
                    expect_binding_error(
                        "() => (foo; bar)",
                        "Binding expression cannot contain chained expression",
                    );
                }
            }
        }
    }

    mod parse_template_bindings_tests {
        use super::*;

        fn humanize(bindings: &[TemplateBinding]) -> Vec<(String, Option<String>, bool)> {
            bindings
                .iter()
                .map(|binding| match binding {
                    TemplateBinding::Variable(v) => (
                        v.key.source.clone(),
                        v.value.as_ref().map(|id| id.source.clone()),
                        true,
                    ),
                    TemplateBinding::Expression(e) => (
                        e.key.source.clone(),
                        e.value.as_ref().and_then(|aws| aws.source.clone()),
                        false,
                    ),
                })
                .collect()
        }

        fn humanize_spans<'a>(
            bindings: &[TemplateBinding],
            attr: &'a str,
        ) -> Vec<(&'a str, &'a str, Option<&'a str>)> {
            bindings
                .iter()
                .map(|binding| {
                    let source_span = binding.source_span();
                    let key = binding.key();
                    let source_str = js_substring(attr, source_span.start, source_span.end);
                    let key_str = js_substring(attr, key.span.start, key.span.end);
                    let value_str = match binding {
                        TemplateBinding::Variable(v) => v
                            .value
                            .as_ref()
                            .map(|val| js_substring(attr, val.span.start, val.span.end)),
                        TemplateBinding::Expression(e) => e.value.as_ref().map(|aws| {
                            let sp = aws.ast.source_span();
                            js_substring(attr, sp.start, sp.end)
                        }),
                    };
                    (source_str, key_str, value_str)
                })
                .collect()
        }

        fn expected_humanized(
            items: &[(&str, Option<&str>, bool)],
        ) -> Vec<(String, Option<String>, bool)> {
            items
                .iter()
                .map(|(k, v, is_var)| ((*k).to_string(), v.map(str::to_string), *is_var))
                .collect()
        }

        #[test]
        fn should_parse_key_and_value() {
            let cases: &[(&str, &str, Option<&str>, bool, &str, &str, Option<&str>)] = &[
                // expression, key, value, VariableBinding, source span, key span, value span
                ("*a=\"\"", "a", None, false, "a=\"", "a", None),
                ("*a=\"b\"", "a", Some("b"), false, "a=\"b", "a", Some("b")),
                (
                    "*a-b=\"c\"",
                    "a-b",
                    Some("c"),
                    false,
                    "a-b=\"c",
                    "a-b",
                    Some("c"),
                ),
                (
                    "*a=\"1+1\"",
                    "a",
                    Some("1+1"),
                    false,
                    "a=\"1+1",
                    "a",
                    Some("1+1"),
                ),
            ];
            for &(attr, key, value, key_is_var, source_span, key_span, value_span) in cases {
                let bindings = parse_template_bindings(attr);
                assert_eq!(
                    humanize(&bindings),
                    expected_humanized(&[(key, value, key_is_var)])
                );
                assert_eq!(
                    humanize_spans(&bindings, attr),
                    vec![(source_span, key_span, value_span)]
                );
            }
        }

        #[test]
        fn should_variable_declared_via_let() {
            let bindings = parse_template_bindings("*a=\"let b\"");
            assert_eq!(
                humanize(&bindings),
                expected_humanized(&[("a", None, false), ("b", None, true)])
            );
        }

        #[test]
        fn should_allow_multiple_pairs() {
            let bindings = parse_template_bindings("*a=\"1 b 2\"");
            assert_eq!(
                humanize(&bindings),
                expected_humanized(&[("a", Some("1"), false), ("aB", Some("2"), false)])
            );
        }

        #[test]
        fn should_allow_space_and_colon_as_separators() {
            let bindings = parse_template_bindings("*a=\"1,b 2\"");
            assert_eq!(
                humanize(&bindings),
                expected_humanized(&[("a", Some("1"), false), ("aB", Some("2"), false)])
            );
        }

        #[test]
        fn should_store_the_template_url() {
            let bindings = parse_template_bindings_with_url("*a=\"1,b 2\"", "/foo/bar.html");
            assert_eq!(
                humanize(&bindings),
                expected_humanized(&[("a", Some("1"), false), ("aB", Some("2"), false)])
            );
            let expr_binding = bindings[0].as_expression().unwrap();
            assert_eq!(
                expr_binding.value.as_ref().unwrap().location,
                "/foo/bar.html@0:0"
            );
        }

        #[test]
        fn should_support_common_usage_of_ng_if() {
            let bindings = parse_template_bindings("*ngIf=\"cond | pipe as foo, let x; ngIf as y\"");
            assert_eq!(
                humanize(&bindings),
                expected_humanized(&[
                    ("ngIf", Some("cond | pipe"), false),
                    ("foo", Some("ngIf"), true),
                    ("x", None, true),
                    ("y", Some("ngIf"), true),
                ])
            );
        }

        #[test]
        fn should_support_common_usage_of_ng_for() {
            let mut bindings = parse_template_bindings("*ngFor=\"let person of people\"");
            assert_eq!(
                humanize(&bindings),
                expected_humanized(&[
                    ("ngFor", None, false),
                    ("person", None, true),
                    ("ngForOf", Some("people"), false),
                ])
            );

            bindings = parse_template_bindings(
                "*ngFor=\"let item; of items | slice:0:1 as collection, trackBy: func; index as i\"",
            );
            assert_eq!(
                humanize(&bindings),
                expected_humanized(&[
                    ("ngFor", None, false),
                    ("item", None, true),
                    ("ngForOf", Some("items | slice:0:1"), false),
                    ("collection", Some("ngForOf"), true),
                    ("ngForTrackBy", Some("func"), false),
                    ("i", Some("index"), true),
                ])
            );

            bindings = parse_template_bindings(
                "*ngFor=\"let item, of: [1,2,3] | pipe as items; let i=index, count as len\"",
            );
            assert_eq!(
                humanize(&bindings),
                expected_humanized(&[
                    ("ngFor", None, false),
                    ("item", None, true),
                    ("ngForOf", Some("[1,2,3] | pipe"), false),
                    ("items", Some("ngForOf"), true),
                    ("i", Some("index"), true),
                    ("len", Some("count"), true),
                ])
            );
        }

        #[test]
        fn should_parse_pipes() {
            let bindings = parse_template_bindings("*key=\"value|pipe \"");
            assert_eq!(
                humanize(&bindings),
                expected_humanized(&[("key", Some("value|pipe"), false)])
            );
            let expr_binding = bindings[0].as_expression().unwrap();
            let value = expr_binding.value.as_ref().unwrap();
            assert!(matches!(value.ast, AST::BindingPipe(_)));
        }

        mod let_binding {
            use super::*;

            #[test]
            fn should_support_single_declaration() {
                let bindings = parse_template_bindings("*key=\"let i\"");
                assert_eq!(
                    humanize(&bindings),
                    expected_humanized(&[("key", None, false), ("i", None, true)])
                );
            }

            #[test]
            fn should_support_multiple_declarations() {
                let bindings = parse_template_bindings("*key=\"let a; let b\"");
                assert_eq!(
                    humanize(&bindings),
                    expected_humanized(&[
                        ("key", None, false),
                        ("a", None, true),
                        ("b", None, true),
                    ])
                );
            }

            #[test]
            fn should_support_empty_string_assignment() {
                let bindings = parse_template_bindings("*key=\"let a=''; let b='';\"");
                assert_eq!(
                    humanize(&bindings),
                    expected_humanized(&[
                        ("key", None, false),
                        ("a", Some(""), true),
                        ("b", Some(""), true),
                    ])
                );
            }

            #[test]
            fn should_support_key_and_value_names_with_dash() {
                let bindings = parse_template_bindings("*key=\"let i-a = j-a,\"");
                assert_eq!(
                    humanize(&bindings),
                    expected_humanized(&[("key", None, false), ("i-a", Some("j-a"), true)])
                );
            }

            #[test]
            fn should_support_declarations_with_or_without_value_assignment() {
                let bindings = parse_template_bindings("*key=\"let item; let i = k\"");
                assert_eq!(
                    humanize(&bindings),
                    expected_humanized(&[
                        ("key", None, false),
                        ("item", None, true),
                        ("i", Some("k"), true),
                    ])
                );
            }

            #[test]
            fn should_support_declaration_before_an_expression() {
                let bindings =
                    parse_template_bindings("*directive=\"let item in expr; let a = b\"");
                assert_eq!(
                    humanize(&bindings),
                    expected_humanized(&[
                        ("directive", None, false),
                        ("item", None, true),
                        ("directiveIn", Some("expr"), false),
                        ("a", Some("b"), true),
                    ])
                );
            }
        }

        mod as_binding {
            use super::*;

            #[test]
            fn should_support_single_declaration() {
                let bindings = parse_template_bindings("*ngIf=\"exp as local\"");
                assert_eq!(
                    humanize(&bindings),
                    expected_humanized(&[
                        ("ngIf", Some("exp"), false),
                        ("local", Some("ngIf"), true),
                    ])
                );
            }

            #[test]
            fn should_support_declaration_after_an_expression() {
                let bindings =
                    parse_template_bindings("*ngFor=\"let item of items as iter; index as i\"");
                assert_eq!(
                    humanize(&bindings),
                    expected_humanized(&[
                        ("ngFor", None, false),
                        ("item", None, true),
                        ("ngForOf", Some("items"), false),
                        ("iter", Some("ngForOf"), true),
                        ("i", Some("index"), true),
                    ])
                );
            }

            #[test]
            fn should_support_key_and_value_names_with_dash() {
                let bindings = parse_template_bindings("*key=\"foo, k-b as l-b;\"");
                assert_eq!(
                    humanize(&bindings),
                    expected_humanized(&[
                        ("key", Some("foo"), false),
                        ("l-b", Some("k-b"), true),
                    ])
                );
            }
        }

        mod source_key_value_spans {
            use super::*;

            #[test]
            fn should_map_empty_expression() {
                let attr = "*ngIf=\"\"";
                let bindings = parse_template_bindings(attr);
                assert_eq!(humanize_spans(&bindings, attr), vec![("ngIf=\"", "ngIf", None)]);
            }

            #[test]
            fn should_map_variable_declaration_via_let() {
                let attr = "*key=\"let i\"";
                let bindings = parse_template_bindings(attr);
                assert_eq!(
                    humanize_spans(&bindings, attr),
                    vec![
                        ("key=\"", "key", None), // source span stretches till next binding
                        ("let i", "i", None),
                    ]
                );
            }

            #[test]
            fn shoud_map_multiple_variable_declarations_via_let() {
                let attr = "*key=\"let item; let i=index; let e=even;\"";
                let bindings = parse_template_bindings(attr);
                assert_eq!(
                    humanize_spans(&bindings, attr),
                    vec![
                        ("key=\"", "key", None),
                        ("let item; ", "item", None),
                        ("let i=index; ", "i", Some("index")),
                        ("let e=even;", "e", Some("even")),
                    ]
                );
            }

            #[test]
            fn shoud_map_expression_with_pipe() {
                let attr = "*ngIf=\"cond | pipe as foo, let x; ngIf as y\"";
                let bindings = parse_template_bindings(attr);
                assert_eq!(
                    humanize_spans(&bindings, attr),
                    vec![
                        ("ngIf=\"cond | pipe ", "ngIf", Some("cond | pipe")),
                        ("ngIf=\"cond | pipe as foo, ", "foo", Some("ngIf")),
                        ("let x; ", "x", None),
                        ("ngIf as y", "y", Some("ngIf")),
                    ]
                );
            }

            #[test]
            fn should_report_unexpected_token_when_encountering_interpolation() {
                let attr = "*ngIf=\"name && {{name}}\"";

                expect_parse_template_bindings_error(
                    attr,
                    "Parser Error: Unexpected token {, expected identifier, keyword, or string at column 10 in [name && {{name}}] in foo.html@0:0",
                );
            }

            #[test]
            fn should_map_variable_declaration_via_as() {
                let attr =
                    "*ngFor=\"let item; of items | slice:0:1 as collection, trackBy: func; index as i\"";
                let bindings = parse_template_bindings(attr);
                assert_eq!(
                    humanize_spans(&bindings, attr),
                    vec![
                        ("ngFor=\"", "ngFor", None),
                        ("let item; ", "item", None),
                        ("of items | slice:0:1 ", "of", Some("items | slice:0:1")),
                        ("of items | slice:0:1 as collection, ", "collection", Some("of")),
                        ("trackBy: func; ", "trackBy", Some("func")),
                        ("index as i", "i", Some("index")),
                    ]
                );
            }

            #[test]
            fn should_map_literal_array() {
                let attr =
                    "*ngFor=\"let item, of: [1,2,3] | pipe as items; let i=index, count as len, \"";
                let bindings = parse_template_bindings(attr);
                assert_eq!(
                    humanize_spans(&bindings, attr),
                    vec![
                        ("ngFor=\"", "ngFor", None),
                        ("let item, ", "item", None),
                        ("of: [1,2,3] | pipe ", "of", Some("[1,2,3] | pipe")),
                        ("of: [1,2,3] | pipe as items; ", "items", Some("of")),
                        ("let i=index, ", "i", Some("index")),
                        ("count as len,", "len", Some("count")),
                    ]
                );
            }
        }
    }

    mod parse_interpolation_tests {
        use super::*;

        #[test]
        fn should_return_null_if_no_interpolation() {
            assert_eq!(parse_interpolation("nothing"), None);
        }

        #[test]
        fn should_not_parse_malformed_interpolations_as_strings() {
            let parsed = parse_interpolation("{{a}} {{example}<!--->}").unwrap();
            let ast = match &parsed.ast {
                AST::Interpolation(i) => i,
                other => panic!("expected Interpolation, got {other:?}"),
            };
            assert_eq!(ast.strings, vec!["", " {{example}<!--->}"]);
            assert_eq!(ast.expressions.len(), 1);
            match &ast.expressions[0] {
                AST::PropertyRead(p) => assert_eq!(p.name, "a"),
                other => panic!("expected PropertyRead, got {other:?}"),
            }
        }

        #[test]
        fn should_parse_no_prefix_suffix_interpolation() {
            let parsed = parse_interpolation("{{a}}").unwrap();
            let ast = match &parsed.ast {
                AST::Interpolation(i) => i,
                other => panic!("expected Interpolation, got {other:?}"),
            };
            assert_eq!(ast.strings, vec!["", ""]);
            assert_eq!(ast.expressions.len(), 1);
            match &ast.expressions[0] {
                AST::PropertyRead(p) => assert_eq!(p.name, "a"),
                other => panic!("expected PropertyRead, got {other:?}"),
            }
        }

        #[test]
        fn should_parse_interpolation_inside_quotes() {
            let parsed = parse_interpolation("\"{{a}}\"").unwrap();
            let ast = match &parsed.ast {
                AST::Interpolation(i) => i,
                other => panic!("expected Interpolation, got {other:?}"),
            };
            assert_eq!(ast.strings, vec!["\"", "\""]);
            assert_eq!(ast.expressions.len(), 1);
            match &ast.expressions[0] {
                AST::PropertyRead(p) => assert_eq!(p.name, "a"),
                other => panic!("expected PropertyRead, got {other:?}"),
            }
        }

        #[test]
        fn should_parse_interpolation_with_interpolation_characters_inside_quotes() {
            check_interpolation_expected("{{\"{{a}}\"}}", "{{ \"{{a}}\" }}");
            check_interpolation_expected("{{\"{{\"}}", "{{ \"{{\" }}");
            check_interpolation_expected("{{\"}}\"}}", "{{ \"}}\" }}");
            check_interpolation_expected("{{\"{\"}}", "{{ \"{\" }}");
            check_interpolation_expected("{{\"}\"}}", "{{ \"}\" }}");
        }

        #[test]
        fn should_parse_interpolation_with_escaped_quotes() {
            check_interpolation_expected("{{'It\\'s just Angular'}}", "{{ \"It's just Angular\" }}");
            check_interpolation_expected(
                "{{'It\\'s {{ just Angular'}}",
                "{{ \"It's {{ just Angular\" }}",
            );
            check_interpolation_expected(
                "{{'It\\'s }} just Angular'}}",
                "{{ \"It's }} just Angular\" }}",
            );
        }

        #[test]
        fn should_parse_interpolation_with_escaped_backslashes() {
            check_interpolation_expected("{{foo.split('\\\\')}}", "{{ foo.split(\"\\\") }}");
            check_interpolation_expected("{{foo.split('\\\\\\\\')}}", "{{ foo.split(\"\\\\\") }}");
            check_interpolation_expected(
                "{{foo.split('\\\\\\\\\\\\')}}",
                "{{ foo.split(\"\\\\\\\") }}",
            );
        }

        #[test]
        fn should_not_parse_interpolation_with_mismatching_quotes() {
            assert_eq!(parse_interpolation("{{ \"{{a}}' }}"), None);
        }

        #[test]
        fn should_parse_prefix_suffix_with_multiple_interpolation() {
            let original_exp = "before {{ a }} middle {{ b }} after";
            let ast = parse_interpolation(original_exp).unwrap().ast;
            assert_eq!(unparse(&ast), original_exp);
            validate(&ast);
        }

        #[test]
        fn should_report_empty_interpolation_expressions() {
            expect_error(
                &parse_interpolation("{{}}").unwrap().errors,
                "Blank expressions are not allowed in interpolated strings",
                None,
            );

            expect_error(
                &parse_interpolation("foo {{  }}").unwrap().errors,
                "Parser Error: Blank expressions are not allowed in interpolated strings",
                None,
            );

            expect_error(
                &parse_interpolation("{{  }}").unwrap().errors,
                "Parser Error: Blank expressions are not allowed in interpolated strings",
                None,
            );
        }

        #[test]
        fn should_produce_an_empty_expression_ast_for_empty_interpolations() {
            let parsed = parse_interpolation("{{}}").unwrap();
            let interp = match &parsed.ast {
                AST::Interpolation(i) => i,
                other => panic!("expected Interpolation, got {other:?}"),
            };
            assert_eq!(interp.expressions.len(), 1);
            assert!(matches!(interp.expressions[0], AST::EmptyExpr(_)));
        }

        #[test]
        fn should_parse_conditional_expression() {
            check_interpolation("{{ a < b ? a : b }}");
        }

        #[test]
        fn should_parse_expression_with_newline_characters() {
            check_interpolation_expected(
                "{{ 'foo' +\n 'bar' +\r 'baz' }}",
                "{{ \"foo\" + \"bar\" + \"baz\" }}",
            );
        }

        mod comments {
            use super::*;

            #[test]
            fn should_ignore_comments_in_interpolation_expressions() {
                check_interpolation_expected("{{a //comment}}", "{{ a }}");
            }

            #[test]
            fn should_error_when_interpolation_only_contains_a_comment() {
                expect_error(
                    &parse_interpolation("{{ // foobar  }}").unwrap().errors,
                    "Parser Error: Interpolation expression cannot only contain a comment at column 0 in [{{ // foobar  }}]",
                    None,
                );
            }

            #[test]
            fn should_retain_double_slash_in_single_quote_strings() {
                check_interpolation_expected(
                    "{{ 'http://www.google.com' }}",
                    "{{ \"http://www.google.com\" }}",
                );
            }

            #[test]
            fn should_retain_double_slash_in_double_quote_strings() {
                check_interpolation_expected(
                    "{{ \"http://www.google.com\" }}",
                    "{{ \"http://www.google.com\" }}",
                );
            }

            #[test]
            fn should_ignore_comments_after_string_literals() {
                check_interpolation_expected("{{ \"a//b\" //comment }}", "{{ \"a//b\" }}");
            }

            #[test]
            fn should_retain_double_slash_in_complex_strings() {
                check_interpolation_expected(
                    "{{\"//a'//b`//c`//d'//e\" //comment}}",
                    "{{ \"//a'//b`//c`//d'//e\" }}",
                );
            }

            #[test]
            fn should_retain_double_slash_in_nested_unterminated_strings() {
                check_interpolation_expected("{{ \"a'b`\" //comment}}", "{{ \"a'b`\" }}");
            }

            #[test]
            fn should_ignore_escaped_quotes_when_looking_for_comments() {
                check_interpolation_expected(
                    "{{ 'it\\'s // here' //comment }}",
                    "{{ \"it's // here\" }}",
                );
            }

            #[test]
            fn should_ignore_quotes_inside_a_comment() {
                check_interpolation_expected("\"{{name // \" }}\"", "\"{{ name }}\"");
            }
        }
    }

    mod parse_simple_binding_tests {
        use super::*;

        #[test]
        fn should_parse_a_field_access() {
            let p = parse_simple_binding("name");
            assert_eq!(unparse(&p), "name");
            validate(&p);
        }

        #[test]
        fn should_report_when_encountering_pipes() {
            let p = validate(parse_simple_binding("a | somePipe"));
            expect_error(&p.errors, "Host binding expression cannot contain pipes", None);
        }

        #[test]
        fn should_report_when_encountering_interpolation() {
            let p = validate(parse_simple_binding("{{exp}}"));
            expect_error(
                &p.errors,
                "Got interpolation ({{}}) where expression was expected",
                None,
            );
        }

        #[test]
        fn should_not_report_interpolation_inside_a_string() {
            assert_eq!(parse_simple_binding("\"{{exp}}\"").errors, Vec::new());
            assert_eq!(parse_simple_binding("'{{exp}}'").errors, Vec::new());
            assert_eq!(parse_simple_binding("'{{\\\"}}'").errors, Vec::new());
            assert_eq!(parse_simple_binding("'{{\\'}}'").errors, Vec::new());
        }

        #[test]
        fn should_report_when_encountering_field_write_or_update_operators() {
            expect_error(
                &validate(parse_simple_binding("a = b")).errors,
                "Bindings cannot contain assignments",
                None,
            );
            expect_error(
                &validate(parse_simple_binding("a++")).errors,
                "Bindings cannot contain assignments",
                None,
            );
            expect_error(
                &validate(parse_simple_binding("a--")).errors,
                "Bindings cannot contain assignments",
                None,
            );
            expect_error(
                &validate(parse_simple_binding("++a")).errors,
                "Bindings cannot contain assignments",
                None,
            );
            expect_error(
                &validate(parse_simple_binding("--a")).errors,
                "Bindings cannot contain assignments",
                None,
            );
        }

        #[test]
        fn should_throw_if_a_pipe_is_used_inside_a_conditional() {
            expect_error(
                &validate(parse_simple_binding("(hasId | myPipe) ? \"my-id\" : \"\"")).errors,
                "Host binding expression cannot contain pipes",
                None,
            );
        }

        #[test]
        fn should_throw_if_a_pipe_is_used_inside_a_call() {
            expect_error(
                &validate(parse_simple_binding("getId(true, id | myPipe)")).errors,
                "Host binding expression cannot contain pipes",
                None,
            );
        }

        #[test]
        fn should_throw_if_a_pipe_is_used_inside_a_call_to_a_property_access() {
            expect_error(
                &validate(parse_simple_binding("idService.getId(true, id | myPipe)")).errors,
                "Host binding expression cannot contain pipes",
                None,
            );
        }

        #[test]
        fn should_throw_if_a_pipe_is_used_inside_a_call_to_a_safe_property_access() {
            expect_error(
                &validate(parse_simple_binding("idService?.getId(true, id | myPipe)")).errors,
                "Host binding expression cannot contain pipes",
                None,
            );
        }

        #[test]
        fn should_throw_if_a_pipe_is_used_inside_a_property_access() {
            expect_error(
                &validate(parse_simple_binding("a[id | myPipe]")).errors,
                "Host binding expression cannot contain pipes",
                None,
            );
        }

        #[test]
        fn should_throw_if_a_pipe_is_used_inside_a_keyed_read_expression() {
            expect_error(
                &validate(parse_simple_binding("a[id | myPipe].b")).errors,
                "Host binding expression cannot contain pipes",
                None,
            );
        }

        #[test]
        fn should_throw_if_a_pipe_is_used_inside_a_safe_property_read() {
            expect_error(
                &validate(parse_simple_binding("(id | myPipe)?.id")).errors,
                "Host binding expression cannot contain pipes",
                None,
            );
        }

        #[test]
        fn should_throw_if_a_pipe_is_used_inside_a_non_null_assertion() {
            expect_error(
                &validate(parse_simple_binding("[id | myPipe]!")).errors,
                "Host binding expression cannot contain pipes",
                None,
            );
        }

        #[test]
        fn should_throw_if_a_pipe_is_used_inside_a_prefix_not_expression() {
            expect_error(
                &validate(parse_simple_binding("!(id | myPipe)")).errors,
                "Host binding expression cannot contain pipes",
                None,
            );
        }

        #[test]
        fn should_throw_if_a_pipe_is_used_inside_a_binary_expression() {
            expect_error(
                &validate(parse_simple_binding("(id | myPipe) === true")).errors,
                "Host binding expression cannot contain pipes",
                None,
            );
        }
    }

    mod wrap_literal_primitive_tests {
        use super::*;

        #[test]
        fn should_wrap_a_literal_primitive() {
            assert_eq!(
                unparse(&validate(
                    create_parser().wrap_literal_primitive(Some("foo"), "", 0)
                )),
                "\"foo\""
            );
        }
    }

    mod error_recovery {
        use super::*;

        fn recover(text: &str) {
            recover_expected(text, text);
        }

        fn recover_expected(text: &str, expected: &str) {
            let expr = validate(parse_action(text));
            assert_eq!(unparse(&expr), expected, "for {text:?}");
        }

        #[test]
        fn should_be_able_to_recover_from_an_extra_paren() {
            recover_expected("((a)))", "((a))");
        }

        #[test]
        fn should_be_able_to_recover_from_an_extra_bracket() {
            recover_expected("[[a]]]", "[[a]]");
        }

        #[test]
        fn should_be_able_to_recover_from_a_missing_closing_paren() {
            recover_expected("(a;b", "(a); b;");
        }

        #[test]
        fn should_be_able_to_recover_from_a_missing_closing_bracket() {
            recover_expected("[a,b", "[a, b]");
        }

        #[test]
        fn should_be_able_to_recover_from_a_missing_selector() {
            recover("a.");
        }

        #[test]
        fn should_be_able_to_recover_from_a_missing_selector_in_a_array_literal() {
            recover("[[a.], b, c]");
        }

        #[test]
        fn should_recover_from_parenthesized_as_expressions() {
            recover_expected(
                "foo(($event.target as HTMLElement).value)",
                "foo(($event.target).value)",
            );
            recover_expected(
                "foo(((($event.target as HTMLElement))).value)",
                "foo(((($event.target))).value)",
            );
            recover_expected(
                "foo(((bar as HTMLElement) as Something).value)",
                "foo(((bar)).value)",
            );
        }

        #[test]
        fn should_be_able_to_recover_from_a_broken_expression_in_a_template_literal() {
            recover_expected("`before ${expr.}`", "`before ${expr.}`");
            recover_expected("`${expr.} after`", "`${expr.} after`");
            recover_expected("`before ${expr.} after`", "`before ${expr.} after`");
        }
    }

    mod offsets {
        use super::*;

        #[test]
        fn should_retain_the_offsets_of_an_interpolation() {
            let interpolations = split_interpolation("{{a}}  {{b}}  {{c}}");
            assert_eq!(interpolations.offsets, vec![2, 9, 16]);
        }

        #[test]
        fn should_retain_the_offsets_into_the_expression_ast_of_interpolations() {
            let source = parse_interpolation("{{a}}  {{b}}  {{c}}").unwrap();
            let interpolation = match &source.ast {
                AST::Interpolation(i) => i,
                other => panic!("expected Interpolation, got {other:?}"),
            };
            assert_eq!(
                interpolation
                    .expressions
                    .iter()
                    .map(|e| e.span().start)
                    .collect::<Vec<_>>(),
                vec![2, 9, 16]
            );
        }
    }
}
