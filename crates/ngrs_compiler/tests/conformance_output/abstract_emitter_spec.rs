//! 1:1 port of `@angular/compiler/test/output/abstract_emitter_spec.ts`

use ngrs_compiler::output::output_ast as o;
use ngrs_compiler::output::{
    AbstractJsEmitterVisitor, EmitterVisitorContext, escape_identifier,
};

/// Mirrors `TestJsEmitter extends AbstractJsEmitterVisitor` in `abstract_emitter_spec.ts`.
fn create_test_js_emitter(print_comments: bool) -> AbstractJsEmitterVisitor {
    AbstractJsEmitterVisitor::with_comments(print_comments)
}

fn emit_expr(expr: &o::Expression, print_comments: bool) -> String {
    let mut ctx = EmitterVisitorContext::create_root();
    let mut visitor = create_test_js_emitter(print_comments);
    expr.visit_expression(&mut visitor, &mut ctx);
    ctx.to_source()
}

pub fn strip_source_map_and_new_line(source: &str) -> &str {
    let source = source.strip_suffix('\n').unwrap_or(source);
    match source.rfind("\n//#") {
        Some(smi) => &source[..smi],
        None => source,
    }
}

mod abstract_emitter {
    use super::*;

    mod escape_identifier_spec {
        use super::*;

        #[test]
        fn should_escape_single_quotes() {
            assert_eq!(escape_identifier("'", true, false), "'\\''");
        }

        #[test]
        fn should_escape_backslash() {
            assert_eq!(escape_identifier("\\", true, false), "'\\\\'");
        }

        #[test]
        fn should_escape_newlines() {
            assert_eq!(escape_identifier("\n", true, false), "'\\n'");
        }

        #[test]
        fn should_escape_carriage_returns() {
            assert_eq!(escape_identifier("\r", true, false), "'\\r'");
        }

        #[test]
        fn should_add_quotes_for_non_identifiers() {
            assert_eq!(escape_identifier("==", false, false), "'=='");
        }

        #[test]
        fn does_not_escape_class_but_it_probably_should() {
            assert_eq!(escape_identifier("class", false, false), "class");
        }

        #[test]
        fn should_escape_non_ascii_and_control_characters_when_escape_non_ascii_is_true() {
            assert_eq!(
                escape_identifier("Jos\u{00e9} & \u{1f60a}", true, true),
                "'Jos\\u00E9 & \\uD83D\\uDE0A'"
            );
            assert_eq!(
                escape_identifier("\u{fffd}0\u{fffd}", true, true),
                "'\\uFFFD0\\uFFFD'"
            );
            assert_eq!(
                escape_identifier("a\tb\0c\x009", true, true),
                "'a\\tb\\0c\\x009'"
            );
        }

        #[test]
        fn should_not_escape_unquoted_legal_identifiers_when_escape_non_ascii_is_true() {
            assert_eq!(escape_identifier("fooBar", false, true), "fooBar");
            assert_eq!(
                escape_identifier("foo-bar\u{00e9}", false, true),
                "'foo-bar\\u00E9'"
            );
        }
    }

    mod visit_literal_map_expr {
        use super::*;

        #[test]
        fn should_emit_leading_comments_on_the_first_property_assignment_on_its_own_line() {
            let expr = o::Expression::LiteralMap(o::LiteralMapExpr::new(
                vec![
                    o::LiteralMapEntry::Property(o::LiteralMapPropertyAssignment::with_comments(
                        "a",
                        o::literal(1),
                        false,
                        vec![o::leading_comment("comment", false, true)],
                    )),
                    o::LiteralMapEntry::Property(o::LiteralMapPropertyAssignment::new(
                        "b",
                        o::literal(2),
                        false,
                    )),
                ],
                None,
                None,
            ));

            assert_eq!(emit_expr(&expr, true), "{\n// comment\na: 1, b: 2}");
        }

        #[test]
        fn should_emit_leading_comments_on_subsequent_property_assignments_after_the_comma() {
            let expr = o::Expression::LiteralMap(o::LiteralMapExpr::new(
                vec![
                    o::LiteralMapEntry::Property(o::LiteralMapPropertyAssignment::new(
                        "a",
                        o::literal(1),
                        false,
                    )),
                    o::LiteralMapEntry::Property(o::LiteralMapPropertyAssignment::with_comments(
                        "b",
                        o::literal(2),
                        false,
                        vec![o::leading_comment("comment", false, true)],
                    )),
                ],
                None,
                None,
            ));

            assert_eq!(emit_expr(&expr, true), "{a: 1,\n// comment\nb: 2}");
        }

        #[test]
        fn should_omit_leading_comments_on_property_assignments_when_print_comments_is_false() {
            let expr = o::Expression::LiteralMap(o::LiteralMapExpr::new(
                vec![
                    o::LiteralMapEntry::Property(o::LiteralMapPropertyAssignment::with_comments(
                        "a",
                        o::literal(1),
                        false,
                        vec![o::leading_comment("comment", false, true)],
                    )),
                    o::LiteralMapEntry::Property(o::LiteralMapPropertyAssignment::new(
                        "b",
                        o::literal(2),
                        false,
                    )),
                ],
                None,
                None,
            ));

            assert_eq!(emit_expr(&expr, false), "{a: 1, b: 2}");
        }

        #[test]
        fn should_handle_spread_assignments_alongside_commented_property_assignments() {
            let expr = o::Expression::LiteralMap(o::LiteralMapExpr::new(
                vec![
                    o::LiteralMapEntry::Spread(o::LiteralMapSpreadAssignment::new(o::variable(
                        "rest",
                    ))),
                    o::LiteralMapEntry::Property(o::LiteralMapPropertyAssignment::with_comments(
                        "a",
                        o::literal(1),
                        false,
                        vec![o::leading_comment("comment", false, true)],
                    )),
                ],
                None,
                None,
            ));

            assert_eq!(emit_expr(&expr, true), "{...rest,\n// comment\na: 1}");
        }
    }

    mod visit_parenthesized_expr {
        use super::*;

        fn a() -> o::Expression {
            o::variable("a")
        }
        fn b() -> o::Expression {
            o::variable("b")
        }
        fn f() -> o::Expression {
            o::variable("f")
        }
        fn x() -> o::Expression {
            o::variable("x")
        }
        fn paren(expr: o::Expression) -> o::Expression {
            o::Expression::Parenthesized(o::ParenthesizedExpr::new(expr))
        }

        #[test]
        fn should_parenthesize_a_double_negation_before_a_method_call() {
            let expr = paren(o::not(o::not(a().prop("b"))))
                .prop("toString")
                .call_fn(vec![]);
            assert_eq!(emit_expr(&expr, true), "(!!a.b).toString()");
        }

        #[test]
        fn should_parenthesize_a_negation_before_a_property_read() {
            assert_eq!(emit_expr(&paren(o::not(a())).prop("b"), true), "(!a).b");
        }

        #[test]
        fn should_parenthesize_a_negation_before_a_keyed_read() {
            assert_eq!(
                emit_expr(&paren(o::not(a())).key(o::variable("k")), true),
                "(!a)[k]"
            );
        }

        #[test]
        fn should_parenthesize_a_negation_before_a_call() {
            assert_eq!(
                emit_expr(&paren(o::not(f())).call_fn(vec![]), true),
                "(!f)()"
            );
        }

        #[test]
        fn should_parenthesize_a_typeof_expression_before_a_property_read() {
            assert_eq!(
                emit_expr(&paren(o::typeof_expr(a())).prop("length"), true),
                "(typeof a).length"
            );
        }

        #[test]
        fn should_parenthesize_a_void_expression_before_a_property_read() {
            assert_eq!(
                emit_expr(
                    &paren(o::Expression::Void(o::VoidExpr::new(a()))).prop("b"),
                    true
                ),
                "(void a).b"
            );
        }

        #[test]
        fn should_parenthesize_a_negation_on_the_left_side_of_an_exponentiation() {
            assert_eq!(
                emit_expr(&paren(o::not(a())).power(o::literal(2)), true),
                "((!a) ** 2)"
            );
        }

        #[test]
        fn should_parenthesize_a_typeof_expression_on_the_left_side_of_an_exponentiation() {
            assert_eq!(
                emit_expr(&paren(o::typeof_expr(a())).power(o::literal(2)), true),
                "((typeof a) ** 2)"
            );
        }

        #[test]
        fn should_parenthesize_a_number_literal_before_a_method_call() {
            assert_eq!(
                emit_expr(&paren(o::literal(1)).prop("toString").call_fn(vec![]), true),
                "(1).toString()"
            );
        }

        #[test]
        fn should_parenthesize_an_arrow_function_before_a_property_read() {
            assert_eq!(
                emit_expr(&paren(o::arrow_fn(vec![], x())).prop("name"), true),
                "(() => x).name"
            );
        }

        #[test]
        fn should_parenthesize_an_arrow_function_in_a_binary_expression() {
            assert_eq!(
                emit_expr(&paren(o::arrow_fn(vec![], x())).or(b()), true),
                "((() => x) || b)"
            );
        }

        #[test]
        fn should_parenthesize_a_call_used_as_the_class_of_an_instantiation() {
            let expr = o::Expression::Instantiate(o::InstantiateExpr::new(
                paren(f().call_fn(vec![])),
                vec![],
                None,
                None,
            ));
            assert_eq!(emit_expr(&expr, true), "new (f())()");
        }

        #[test]
        fn should_not_double_parenthesize_expressions_that_parenthesize_themselves() {
            assert_eq!(emit_expr(&paren(a().or(b())).prop("c"), true), "(a || b).c");
            assert_eq!(
                emit_expr(
                    &paren(o::Expression::Conditional(o::ConditionalExpr::new(
                        a(),
                        b(),
                        Some(x()),
                        None,
                        None,
                    )))
                    .prop("c"),
                    true
                ),
                "(a ? b : x).c"
            );
            assert_eq!(
                emit_expr(&paren(paren(o::not(a()))).prop("b"), true),
                "(!a).b"
            );
        }

        #[test]
        fn should_parenthesize_a_negative_number_before_a_method_call() {
            let unary_minus = o::unary(o::UnaryOperator::Minus, o::literal(1));
            assert_eq!(
                emit_expr(
                    &paren(unary_minus.clone()).prop("toString").call_fn(vec![]),
                    true
                ),
                "(-1).toString()"
            );
            assert_eq!(
                emit_expr(&unary_minus.prop("toString").call_fn(vec![]), true),
                "(-1).toString()"
            );
            assert_eq!(
                emit_expr(
                    &paren(o::literal(-1)).prop("toString").call_fn(vec![]),
                    true
                ),
                "(-1).toString()"
            );

            // Also verify `UnaryOperatorExpr` constructed with `parens = false` still parenthesizes
            // in `AbstractEmitterVisitor` (matching `const parens = ast !== this.lastIfCondition`)
            let unary_minus_parens_false = o::Expression::UnaryOperator(o::UnaryOperatorExpr::new(
                o::UnaryOperator::Minus,
                o::literal(1),
                None,
                None,
                false,
                Vec::new(),
                true,
            ));
            assert_eq!(
                emit_expr(
                    &paren(unary_minus_parens_false)
                        .prop("toString")
                        .call_fn(vec![]),
                    true
                ),
                "(-1).toString()"
            );
        }

        #[test]
        fn should_parenthesize_a_conditional_expression_before_a_method_call() {
            let conditional = o::Expression::Conditional(o::ConditionalExpr::new(
                a(),
                b(),
                Some(x()),
                None,
                None,
            ));
            assert_eq!(
                emit_expr(
                    &paren(conditional.clone()).prop("toString").call_fn(vec![]),
                    true
                ),
                "(a ? b : x).toString()"
            );
            assert_eq!(
                emit_expr(&conditional.prop("toString").call_fn(vec![]), true),
                "(a ? b : x).toString()"
            );
        }

        #[test]
        fn should_parenthesize_a_binary_expression_before_a_method_call() {
            let sum = a().plus(b());
            assert_eq!(
                emit_expr(&paren(sum.clone()).prop("toString").call_fn(vec![]), true),
                "(a + b).toString()"
            );
            assert_eq!(
                emit_expr(&sum.prop("toString").call_fn(vec![]), true),
                "(a + b).toString()"
            );
        }

        #[test]
        fn should_not_add_redundant_parentheses_around_an_if_statement_condition() {
            let mut ctx = EmitterVisitorContext::create_root();
            let mut emitter = create_test_js_emitter(false);
            let stmt = o::Statement::If(o::IfStmt::new(
                paren(a().or(b())),
                vec![o::Statement::Expression(o::ExpressionStatement::new(
                    x(),
                    None,
                    Vec::new(),
                ))],
                Vec::new(),
                None,
                Vec::new(),
            ));
            stmt.visit_statement(&mut emitter, &mut ctx);
            assert_eq!(ctx.to_source(), "if (a || b) { x; }");
        }
    }
}
