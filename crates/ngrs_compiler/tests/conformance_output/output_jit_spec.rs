//! 1:1 port of `@angular/compiler/test/output/output_jit_spec.ts` plus comprehensive 1:1 JS code
//! generation verification against `JitEmitterVisitor`, `AbstractJsEmitterVisitor`, and
//! `JsEmitter`.

use std::sync::Arc;

use indexmap::IndexMap;
use ngrs_compiler::ConstantPool;
use ngrs_compiler::output::output_ast as o;
use ngrs_compiler::output::{
    AbstractEmitter, AbstractJsEmitterVisitor, EmitterVisitorContext, JitEmitterVisitor,
    JitEvalError, JitEvaluator, JsEmitter, JsEmitterOptions, MAKE_TEMPLATE_OBJECT_POLYFILL,
    R3JitReflector,
};
use ngrs_compiler::util::{ParseLocation, ParseSourceFile, ParseSourceSpan};

use super::abstract_emitter_spec::strip_source_map_and_new_line;
use super::source_map_util::{GenPosition, extract_source_map, original_position_for};

mod output_jit {
    use super::*;

    mod regression {
        use super::*;

        #[test]
        fn should_generate_unique_argument_names() {
            let external_ids: Vec<o::ExternalReference> = (0..10)
                .map(|index| {
                    o::ExternalReference::new(Some("@angular/core"), Some(format!("id_{index}_")))
                })
                .collect();
            let external_ids1: Vec<o::ExternalReference> = (0..10)
                .map(|index| {
                    o::ExternalReference::new(Some("@angular/core"), Some(format!("id_{index}_1")))
                })
                .collect();

            let mut ctx = EmitterVisitorContext::create_root();
            let mut reflector_context: IndexMap<String, String> = IndexMap::new();
            for ext in &external_ids {
                let name = ext.name.as_deref().unwrap().to_string();
                reflector_context.insert(name.clone(), name);
            }
            for ext in &external_ids1 {
                let name = ext.name.as_deref().unwrap().to_string();
                reflector_context.insert(name.clone(), name);
            }

            let mut converter = JitEmitterVisitor::new(R3JitReflector::new(reflector_context));
            let combined_imports: Vec<o::Expression> = external_ids1
                .iter()
                .chain(external_ids.iter())
                .cloned()
                .map(o::import_expr)
                .collect();
            converter.visit_all_statements(&[o::literal_arr(combined_imports).to_stmt()], &mut ctx);

            let args = converter.get_args();
            assert_eq!(args.keys().len(), 20);
            assert_eq!(
                ctx.to_source(),
                "[jit_id_0_1_0, jit_id_1_1_1, jit_id_2_1_2, jit_id_3_1_3, jit_id_4_1_4, jit_id_5_1_5, jit_id_6_1_6, jit_id_7_1_7, jit_id_8_1_8, jit_id_9_1_9, jit_id_0__10, jit_id_1__11, jit_id_2__12, jit_id_3__13, jit_id_4__14, jit_id_5__15, jit_id_6__16, jit_id_7__17, jit_id_8__18, jit_id_9__19];"
            );
        }
    }

    #[test]
    fn should_use_strict_mode() {
        let evaluator = JitEvaluator::new();
        let err = evaluator
            .evaluate_statements(
                "http://angular.io/something.ts",
                &[
                    // Set/reference an undeclared variable
                    // foo = "bar";
                    o::variable("foo").equals(o::literal("bar")).to_stmt(),
                ],
                R3JitReflector::<o::WrappedNode>::default(),
                false,
            )
            .expect_err("evaluating undeclared variable in strict mode must fail");
        assert_eq!(
            err,
            JitEvalError::ReferenceError {
                name: "foo".to_string()
            }
        );

        // Also verify assignment `foo = 'bar';` fails in strict mode and inspect emitted JIT body
        let assign_stmts = [o::variable("foo").set(o::literal("bar")).to_stmt()];
        let assign_err = evaluator
            .evaluate_statements(
                "http://angular.io/something.ts",
                &assign_stmts,
                R3JitReflector::<o::WrappedNode>::default(),
                false,
            )
            .expect_err("assigning undeclared variable in strict mode must fail");
        assert_eq!(
            assign_err,
            JitEvalError::ReferenceError {
                name: "foo".to_string()
            }
        );

        let (_ctx, compiled) = evaluator
            .compile_statements(
                "http://angular.io/something.ts",
                &assign_stmts,
                R3JitReflector::<o::WrappedNode>::default(),
                false,
            )
            .unwrap();
        assert_eq!(
            compiled.fn_body,
            "\"use strict\";'use strict';\n(foo = 'bar');\nreturn {};\n//# sourceURL=http://angular.io/something.ts"
        );
    }

    #[test]
    fn should_not_add_more_than_one_strict_mode_statement_if_there_is_already_one_present() {
        let mut converter = JitEmitterVisitor::new(R3JitReflector::<o::WrappedNode>::default());
        let mut ctx = EmitterVisitorContext::create_root();
        converter.visit_all_statements(&[o::literal("use strict").to_stmt()], &mut ctx);
        let source = ctx.to_source();
        let matches: Vec<_> = source.matches("'use strict';").collect();
        assert_eq!(matches.len(), 1);

        // Also verify `JitEvaluator::compile_statements` does not duplicate `'use strict';`
        let evaluator = JitEvaluator::new();
        let (eval_ctx, _compiled) = evaluator
            .compile_statements(
                "http://angular.io/something.ts",
                &[o::literal("use strict").to_stmt()],
                R3JitReflector::<o::WrappedNode>::default(),
                false,
            )
            .unwrap();
        assert_eq!(eval_ctx.to_source().matches("'use strict';").count(), 1);
    }

    // ========================================================================
    // Comprehensive 1:1 JS Code Generation Conformance Cases
    // (`JsEmitter`, `AbstractJsEmitterVisitor`, `JitEmitterVisitor`)
    // ========================================================================

    mod js_codegen {
        use super::*;

        fn emit_abstract_js_stmts(stmts: &[o::Statement]) -> String {
            let mut ctx = EmitterVisitorContext::create_root();
            let mut visitor = AbstractJsEmitterVisitor::new();
            visitor.visit_all_statements(stmts, &mut ctx);
            ctx.to_source()
        }

        fn emit_abstract_js_expr(expr: &o::Expression) -> String {
            let mut ctx = EmitterVisitorContext::create_root();
            let mut visitor = AbstractJsEmitterVisitor::new();
            expr.visit_expression(&mut visitor, &mut ctx);
            ctx.to_source()
        }

        #[test]
        fn should_emit_all_primitive_regex_array_and_object_literals() {
            let emitter = JsEmitter::new();

            assert_eq!(emitter.emit_expression(&o::literal(0)), "0");
            assert_eq!(emitter.emit_expression(&o::literal(42)), "42");
            assert_eq!(emitter.emit_expression(&o::literal(-7)), "-7");
            assert_eq!(emitter.emit_expression(&o::literal(3.25)), "3.25");
            assert_eq!(emitter.emit_expression(&o::literal(true)), "true");
            assert_eq!(emitter.emit_expression(&o::literal(false)), "false");
            assert_eq!(emitter.emit_expression(&o::NULL_EXPR), "null");
            assert_eq!(
                emitter.emit_expression(&o::literal(o::LiteralValue::Undefined)),
                "undefined"
            );
            assert_eq!(
                emitter.emit_expression(&o::literal("a'b\\c\nd\re")),
                "'a\\'b\\\\c\\nd\\re'"
            );

            let regex_plain = o::Expression::RegularExpressionLiteral(
                o::RegularExpressionLiteralExpr::new("^abc$", None, None),
            );
            let regex_flags = o::Expression::RegularExpressionLiteral(
                o::RegularExpressionLiteralExpr::new("a\\/b", Some("gim".to_string()), None),
            );
            assert_eq!(emitter.emit_expression(&regex_plain), "/^abc$/");
            assert_eq!(emitter.emit_expression(&regex_flags), "/a\\/b/gim");

            let arr = o::literal_arr(vec![
                o::literal(1),
                o::literal("two"),
                o::Expression::SpreadElement(o::SpreadElementExpr::new(o::variable("items"), None)),
            ]);
            assert_eq!(emitter.emit_expression(&arr), "[1, 'two', ...items]");

            let map = o::Expression::LiteralMap(o::LiteralMapExpr::new(
                vec![
                    o::LiteralMapEntry::property("a", o::literal(1), false),
                    o::LiteralMapEntry::property("b-c", o::literal(2), false),
                    o::LiteralMapEntry::property("quoted", o::literal(3), true),
                    o::LiteralMapEntry::spread(o::variable("extra")),
                ],
                None,
                None,
            ));
            assert_eq!(
                emitter.emit_expression(&map),
                "{a: 1, 'b-c': 2, 'quoted': 3, ...extra}"
            );
        }

        #[test]
        fn should_emit_all_unary_and_binary_operators_with_exact_precedence_and_syntax() {
            let a = || o::variable("a");
            let b = || o::variable("b");

            // Prefix & postfix unary operators
            let prefix_plus = o::unary(o::UnaryOperator::Plus, a());
            let prefix_minus = o::unary(o::UnaryOperator::Minus, a());
            let prefix_inc = o::unary(o::UnaryOperator::Increment, a());
            let prefix_dec = o::unary(o::UnaryOperator::Decrement, a());
            let postfix_inc = o::Expression::UnaryOperator(o::UnaryOperatorExpr::new(
                o::UnaryOperator::Increment,
                a(),
                None,
                None,
                true,
                Vec::new(),
                false,
            ));
            let postfix_dec = o::Expression::UnaryOperator(o::UnaryOperatorExpr::new(
                o::UnaryOperator::Decrement,
                a(),
                None,
                None,
                true,
                Vec::new(),
                false,
            ));
            assert_eq!(emit_abstract_js_expr(&prefix_plus), "(+a)");
            assert_eq!(emit_abstract_js_expr(&prefix_minus), "(-a)");
            assert_eq!(emit_abstract_js_expr(&prefix_inc), "(++a)");
            assert_eq!(emit_abstract_js_expr(&prefix_dec), "(--a)");
            assert_eq!(emit_abstract_js_expr(&postfix_inc), "(a++)");
            assert_eq!(emit_abstract_js_expr(&postfix_dec), "(a--)");
            assert_eq!(emit_abstract_js_expr(&o::not(a())), "!a");
            assert_eq!(emit_abstract_js_expr(&o::typeof_expr(a())), "typeof a");
            assert_eq!(emit_abstract_js_expr(&o::void_expr(a())), "void a");

            // Every BinaryOperator variant in Angular's BINARY_OPERATORS map
            let cases = [
                (o::BinaryOperator::And, "(a && b)"),
                (o::BinaryOperator::Bigger, "(a > b)"),
                (o::BinaryOperator::BiggerEquals, "(a >= b)"),
                (o::BinaryOperator::BitwiseOr, "(a | b)"),
                (o::BinaryOperator::BitwiseAnd, "(a & b)"),
                (o::BinaryOperator::Divide, "(a / b)"),
                (o::BinaryOperator::Assign, "(a = b)"),
                (o::BinaryOperator::Equals, "(a == b)"),
                (o::BinaryOperator::Identical, "(a === b)"),
                (o::BinaryOperator::Lower, "(a < b)"),
                (o::BinaryOperator::LowerEquals, "(a <= b)"),
                (o::BinaryOperator::Minus, "(a - b)"),
                (o::BinaryOperator::Modulo, "(a % b)"),
                (o::BinaryOperator::Exponentiation, "(a ** b)"),
                (o::BinaryOperator::Multiply, "(a * b)"),
                (o::BinaryOperator::NotEquals, "(a != b)"),
                (o::BinaryOperator::NotIdentical, "(a !== b)"),
                (o::BinaryOperator::NullishCoalesce, "(a ?? b)"),
                (o::BinaryOperator::Or, "(a || b)"),
                (o::BinaryOperator::Plus, "(a + b)"),
                (o::BinaryOperator::In, "(a in b)"),
                (o::BinaryOperator::InstanceOf, "(a instanceof b)"),
                (o::BinaryOperator::AdditionAssignment, "(a += b)"),
                (o::BinaryOperator::SubtractionAssignment, "(a -= b)"),
                (o::BinaryOperator::MultiplicationAssignment, "(a *= b)"),
                (o::BinaryOperator::DivisionAssignment, "(a /= b)"),
                (o::BinaryOperator::RemainderAssignment, "(a %= b)"),
                (o::BinaryOperator::ExponentiationAssignment, "(a **= b)"),
                (o::BinaryOperator::AndAssignment, "(a &&= b)"),
                (o::BinaryOperator::OrAssignment, "(a ||= b)"),
                (o::BinaryOperator::NullishCoalesceAssignment, "(a ??= b)"),
            ];
            for (op, expected) in cases {
                let expr = o::Expression::BinaryOperator(o::BinaryOperatorExpr::new(
                    op,
                    a(),
                    b(),
                    None,
                    None,
                    Vec::new(),
                ));
                assert_eq!(emit_abstract_js_expr(&expr), expected);
            }

            // Nested binary expressions preserve precedence unambiguously
            let nested = a().plus(b()).multiply(o::variable("c").minus(o::literal(1)));
            assert_eq!(emit_abstract_js_expr(&nested), "((a + b) * (c - 1))");

            // Comma & conditional expressions
            let comma = o::Expression::Comma(o::CommaExpr::new(
                vec![a(), b(), o::literal(3)],
                None,
            ));
            assert_eq!(emit_abstract_js_expr(&comma), "(a, b, 3)");
            assert_eq!(
                emit_abstract_js_expr(&a().conditional(b(), Some(o::literal(0)))),
                "(a ? b : 0)"
            );
            assert_eq!(emit_abstract_js_expr(&a().is_blank()), "(a == null)");
        }

        #[test]
        fn should_emit_reads_optional_chains_writes_calls_and_instantiations() {
            let emitter = JsEmitter::new();

            // Standard and optional property/key reads & calls
            let mut opt_prop = o::ReadPropExpr::new(o::variable("obj"), "prop", None, None);
            opt_prop.is_optional = true;
            let mut opt_key =
                o::ReadKeyExpr::new(o::Expression::ReadProp(opt_prop), o::literal(0), None, None);
            opt_key.is_optional = true;
            let mut opt_call = o::InvokeFunctionExpr::new(
                o::Expression::ReadKey(opt_key),
                vec![o::variable("arg1"), o::literal(2)],
                None,
                None,
                false,
            );
            opt_call.is_optional = true;
            assert_eq!(
                emitter.emit_expression(&o::Expression::InvokeFunction(opt_call)),
                "obj?.prop?.[0]?.(arg1,2)"
            );

            // Top-level writes vs nested writes (parenthesized when line is non-empty)
            let w_var = o::Expression::WriteVar(o::WriteVarExpr::new(
                "x",
                o::literal(1),
                None,
                None,
            ));
            let w_prop = o::Expression::WriteProp(o::WritePropExpr::new(
                o::variable("obj"),
                "y",
                o::literal(2),
                None,
                None,
            ));
            let w_key = o::Expression::WriteKey(o::WriteKeyExpr::new(
                o::variable("arr"),
                o::literal(0),
                o::literal(3),
                None,
                None,
            ));
            assert_eq!(
                emitter.emit_statements(&[
                    w_var.clone().to_stmt(),
                    w_prop.clone().to_stmt(),
                    w_key.clone().to_stmt(),
                ]),
                "x = 1;\nobj.y = 2;\narr[0] = 3;"
            );
            assert_eq!(
                emitter.emit_expression(&o::literal_arr(vec![w_var, w_prop, w_key])),
                "[(x = 1), (obj.y = 2), (arr[0] = 3)]"
            );

            // Constructor / prototype class pattern in JS + instantiation
            let ctor = o::Statement::DeclareFunction(o::DeclareFunctionStmt::new(
                "Person",
                vec![o::FnParam::new("name", None)],
                vec![
                    o::Expression::WriteProp(o::WritePropExpr::new(
                        o::variable("this"),
                        "name",
                        o::variable("name"),
                        None,
                        None,
                    ))
                    .to_stmt(),
                ],
                None,
                o::StmtModifier::None,
                None,
                Vec::new(),
            ));
            let proto_method = o::Expression::WriteProp(o::WritePropExpr::new(
                o::variable("Person").prop("prototype"),
                "greet",
                o::fn_expr(
                    vec![],
                    vec![o::Statement::Return(o::ReturnStmt::new(
                        o::literal("Hi ").plus(o::variable("this").prop("name")),
                        None,
                        Vec::new(),
                    ))],
                ),
                None,
                None,
            ))
            .to_stmt();
            let instantiate = o::Statement::DeclareVar(o::DeclareVarStmt::new(
                "p",
                Some(o::variable("Person").instantiate(vec![o::literal("Ada")])),
                None,
                o::StmtModifier::Final,
                None,
                Vec::new(),
            ));
            assert_eq!(
                emitter.emit_statements(&[ctor, proto_method, instantiate]),
                "function Person(name) {\n  this.name = name;\n}\nPerson.prototype.greet = function() {\n  return ('Hi ' + this.name);\n};\nconst p = new Person('Ada');"
            );
        }

        #[test]
        fn should_emit_statements_functions_arrows_iifes_and_if_branches() {
            // 1. If statements: empty trueCase, 1-stmt trueCase, multi-stmt trueCase, if/else,
            //    and condition paren elision for binary & unary conditions.
            let empty_if = o::if_stmt(o::variable("flag"), vec![], vec![]);
            assert_eq!(emit_abstract_js_stmts(&[empty_if]), "if (flag) {  }");

            let single_if = o::if_stmt(
                o::variable("a").identical(o::literal(1)),
                vec![o::variable("doWork").call_fn(vec![]).to_stmt()],
                vec![],
            );
            assert_eq!(
                emit_abstract_js_stmts(&[single_if]),
                "if (a === 1) { doWork(); }"
            );

            let unary_cond_if = o::if_stmt(
                o::unary(o::UnaryOperator::Decrement, o::variable("n")),
                vec![
                    o::variable("step1").call_fn(vec![]).to_stmt(),
                    o::variable("step2").call_fn(vec![]).to_stmt(),
                ],
                vec![],
            );
            assert_eq!(
                emit_abstract_js_stmts(&[unary_cond_if]),
                "if (--n) {\n  step1();\n  step2();\n}"
            );

            let if_else = o::if_stmt(
                o::variable("ok"),
                vec![o::Statement::Return(o::ReturnStmt::new(
                    o::literal(true),
                    None,
                    Vec::new(),
                ))],
                vec![o::Statement::Return(o::ReturnStmt::new(
                    o::literal(false),
                    None,
                    Vec::new(),
                ))],
            );
            assert_eq!(
                emit_abstract_js_stmts(&[if_else]),
                "if (ok) {\n  return true;\n} else {\n  return false;\n}"
            );

            // 2. Arrow functions & IIFEs
            let emitter = JsEmitter::new();
            let block_arrow = o::arrow_fn(
                vec![o::FnParam::new("a", None), o::FnParam::new("b", None)],
                vec![o::Statement::Return(o::ReturnStmt::new(
                    o::variable("a").plus(o::variable("b")),
                    None,
                    Vec::new(),
                ))],
            );
            assert_eq!(
                emitter.emit_expression(&block_arrow),
                "(a, b) => {\n  return (a + b);\n}"
            );

            let fn_iife = o::fn_expr(
                vec![],
                vec![o::Statement::Return(o::ReturnStmt::new(
                    o::literal(99),
                    None,
                    Vec::new(),
                ))],
            )
            .call_fn(vec![]);
            assert_eq!(
                emitter.emit_expression(&fn_iife),
                "(function() {\n  return 99;\n})()"
            );

            // 3. Downlevel `var` vs modern `let`/`const`
            let var_decl = o::Statement::DeclareVar(o::DeclareVarStmt::new(
                "uninitialized",
                None,
                None,
                o::StmtModifier::None,
                None,
                vec![o::leading_comment("ignored in downlevel", false, true)],
            ));
            assert_eq!(
                emit_abstract_js_stmts(std::slice::from_ref(&var_decl)),
                "var uninitialized;"
            );
            assert_eq!(
                emitter.emit_statements(&[var_decl]),
                "// ignored in downlevel\nlet uninitialized;"
            );
        }

        #[test]
        fn should_emit_templates_localize_dynamic_imports_jsdoc_and_jit_exports() {
            let modern = JsEmitter::new();
            let no_comments = JsEmitter::with_options(JsEmitterOptions {
                print_comments: false,
                auto_imports: true,
                emit_exports: true,
                downlevel: false,
            });

            // Dynamic import with expression URL
            let dyn_expr_import = o::Expression::DynamicImport(o::DynamicImportExpr::new(
                o::variable("chunkPath"),
                None,
                None,
            ));
            assert_eq!(modern.emit_expression(&dyn_expr_import), "import(chunkPath)");

            // JSDoc pure / desc annotation on statement
            let mut annotated_stmt = o::Statement::DeclareVar(o::DeclareVarStmt::new(
                "PURE_VAL",
                Some(o::literal(1)),
                None,
                o::StmtModifier::Final,
                None,
                Vec::new(),
            ));
            annotated_stmt.add_leading_comment(o::js_doc_comment(vec![o::JSDocTag::with_tag(
                o::JSDocTagName::Desc,
                Some("greeting"),
            )]));
            assert_eq!(
                modern.emit_statements(std::slice::from_ref(&annotated_stmt)),
                "/**\n * @desc greeting\n */\nconst PURE_VAL = 1;"
            );
            assert_eq!(no_comments.emit_statements(&[annotated_stmt]), "const PURE_VAL = 1;");

            // Downlevel tagged template with escape characters in cooked vs raw
            let tpl = o::TemplateLiteralExpr::new(
                vec![
                    o::TemplateLiteralElementExpr::new(
                        "line1\n",
                        None,
                        Some("line1\\n".to_string()),
                    ),
                    o::TemplateLiteralElementExpr::new("end", None, Some("end".to_string())),
                ],
                vec![o::variable("v")],
            );
            let tagged = o::tagged_template(o::variable("tag"), tpl.clone());
            assert_eq!(
                modern.emit_expression(&o::Expression::TemplateLiteral(tpl)),
                "`line1\\n${v}end`"
            );
            assert_eq!(
                emit_abstract_js_expr(&tagged),
                format!(
                    "tag({MAKE_TEMPLATE_OBJECT_POLYFILL}(['line1\\n', 'end'], ['line1\\\\n', 'end']), v)"
                )
            );

            // JitEvaluator with exported var, exported function, WrappedNodeExpr, and inline source map
            let file = Arc::new(ParseSourceFile::new("export const answer = 42;", "mod.ts"));
            let span = ParseSourceSpan::new(
                ParseLocation::new(Arc::clone(&file), 0, 0, 0),
                ParseLocation::new(Arc::clone(&file), 25, 0, 25),
            );
            let mut reflector_map = IndexMap::new();
            reflector_map.insert(
                "ɵɵdefineComponent".to_string(),
                o::WrappedNode::new("ɵɵdefineComponent"),
            );
            let stmts = vec![
                o::Statement::DeclareVar(o::DeclareVarStmt::new(
                    "answer",
                    Some(
                        o::import_expr(o::ExternalReference::new(
                            Some("@angular/core"),
                            Some("ɵɵdefineComponent"),
                        ))
                        .call_fn(vec![o::Expression::WrappedNode(o::WrappedNodeExpr::new(
                            "HostClass",
                        ))]),
                    ),
                    None,
                    o::StmtModifier::Exported,
                    Some(span),
                    Vec::new(),
                )),
                o::Statement::DeclareFunction(o::DeclareFunctionStmt::new(
                    "helper",
                    vec![],
                    vec![o::Statement::Return(o::ReturnStmt::new(
                        o::variable("answer"),
                        None,
                        Vec::new(),
                    ))],
                    None,
                    o::StmtModifier::Exported,
                    None,
                    Vec::new(),
                )),
            ];

            let evaluator = JitEvaluator::new();
            let compiled = evaluator
                .evaluate_statements(
                    "ng:///AppModule/mod.js",
                    &stmts,
                    R3JitReflector::new(reflector_map),
                    true,
                )
                .expect("valid JIT statements should evaluate cleanly");

            assert_eq!(
                compiled.arg_names,
                vec!["jit___defineComponent_0", "jit_HostClass_1"]
            );
            assert_eq!(compiled.exported_vars, vec!["answer", "helper"]);
            assert!(compiled.fn_body.contains("return {answer: answer, helper: helper};"));

            // Verify `extract_source_map` and `strip_source_map_and_new_line` on emitted output
            let extracted_sm =
                extract_source_map(&compiled.fn_body).expect("inline source map should be present");
            assert_eq!(extracted_sm.file, "ng:///AppModule/mod.js");
            assert!(extracted_sm.sources.contains(&"mod.ts".to_string()));
            // Header = 2 lines, line 0 of ctx is `'use strict';` (line 3, 1-based), line 1 of ctx is
            // `var answer = ...` (line 4, 1-based) mapped to `mod.ts` line 1 col 0!
            let mapped = original_position_for(
                &extracted_sm,
                GenPosition {
                    line: 4,
                    column: 0,
                },
            );
            assert_eq!(mapped.source.as_deref(), Some("mod.ts"));
            assert_eq!(mapped.line, Some(1));
            assert_eq!(mapped.column, Some(0));

            let stripped = strip_source_map_and_new_line(&compiled.fn_body);
            assert!(!stripped.contains("sourceMappingURL="));

            // ConstantPool integration check with JsEmitter
            let mut pool = ConstantPool::default();
            let c1 = pool.get_const_literal(o::literal_arr(vec![o::literal(1), o::literal(2)]), false);
            let c2 = pool.get_const_literal(o::literal_arr(vec![o::literal(1), o::literal(2)]), false);
            let mut all_stmts = pool.statements;
            all_stmts.push(o::literal_arr(vec![c1, c2]).to_stmt());
            assert_eq!(
                modern.emit_statements(&all_stmts),
                "const _c0 = [1, 2];\n[_c0, _c0];"
            );
        }
    }
}
