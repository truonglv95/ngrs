//! 1:1 port of
//! `_submodules/angular/packages/compiler-cli/linker/babel/test/ast/babel_ast_factory_spec.ts`
//! (all 64 `it(...)` specs + JS type-stripping & assignment validation specs) tested directly
//! against [`LinkerAstFactory`].

use ngrs_compiler::output::output_ast::{LiteralValue, leading_comment};
use ngrs_ngtsc::linker::{LinkerAstFactory, LinkerLineCol, LinkerSourceMapLocation};
use ngrs_ngtsc::translator::{
    ArrowFunctionBodyNode, AstBinaryOperator, AstFactory, AstUnaryOperator, BuiltInType,
    DynamicImportTarget, ObjectLiteralAssignment, ObjectLiteralProperty, ObjectLiteralSpread,
    Parameter, SourceMapLocation, SourceMapRange, TemplateElement, TemplateLiteral,
    VariableDeclarationType,
};
use pretty_assertions::assert_eq;
use tsrs_ast::{
    Kind, Node, SourceFile, is_binary_expression, is_identifier, is_numeric_literal, is_statement,
    is_string_literal,
};
use tsrs_core::P;
use tsrs_printer::{EmitContext, new_emit_context};

use crate::helpers::{generate_with_context, parse_ts};

fn create_ts_factory() -> (LinkerAstFactory, P<EmitContext>) {
    let ec = new_emit_context();
    (
        LinkerAstFactory::with_emit_context("/original.ts", false, ec),
        ec,
    )
}

fn create_js_factory() -> (LinkerAstFactory, P<EmitContext>) {
    let ec = new_emit_context();
    (
        LinkerAstFactory::with_emit_context("/original.js", false, ec),
        ec,
    )
}

fn setup_stmts(code: &str) -> (P<SourceFile>, Vec<P<Node>>) {
    let sf = parse_ts("/original.ts", code);
    let stmts = sf.statements().nodes().to_vec();
    (sf, stmts)
}

fn setup_exprs(exprs: &[&str]) -> (P<SourceFile>, Vec<P<Node>>) {
    let src = format!("[{}];", exprs.join(","));
    let sf = parse_ts("/original.ts", &src);
    let arr = sf.statements().nodes()[0]
        .as_expression_statement()
        .expression();
    let elems = arr.as_array_literal_expression().elements().nodes().to_vec();
    (sf, elems)
}

// attachComments()
#[test]
fn attach_comments_should_add_the_comments_to_the_given_statement_assignment() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, stmts) = setup_stmts("x = 10;");
    factory.attach_statement_comments(
        &stmts[0],
        &[
            leading_comment("comment 1", true, true),
            leading_comment("comment 2", false, true),
        ],
    );
    assert_eq!(
        generate_with_context(stmts[0], Some(sf), Some(ec)),
        "/* comment 1 */\n//comment 2\nx = 10;"
    );
}

#[test]
fn attach_comments_should_add_the_comments_to_the_given_expression() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, exprs) = setup_exprs(&["x + 10"]);
    factory.attach_comments(
        &exprs[0],
        &[
            leading_comment("comment 1", true, true),
            leading_comment("comment 2", false, true),
        ],
    );
    assert_eq!(
        generate_with_context(exprs[0], Some(sf), Some(ec)),
        "/* comment 1 */\n//comment 2\nx + 10"
    );
}

// createArrayLiteral()
#[test]
fn create_array_literal_should_create_an_array_node_containing_the_provided_expressions() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, exprs) = setup_exprs(&["42", "\"moo\""]);
    let array = factory.create_array_literal(vec![exprs[0], exprs[1]]);
    assert_eq!(
        generate_with_context(array, Some(sf), Some(ec)),
        "[42, \"moo\"]"
    );
}

// createAssignment()
#[test]
fn create_assignment_should_create_an_assignment_node_using_the_target_and_value_expressions() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, exprs) = setup_exprs(&["x", "42"]);
    let assignment = factory.create_assignment(exprs[0], AstBinaryOperator::Assign, exprs[1]);
    assert_eq!(
        generate_with_context(assignment, Some(sf), Some(ec)),
        "x = 42"
    );
}

// createBinaryExpression()
#[test]
fn create_binary_expression_should_create_a_binary_operation_node_using_left_and_right() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, exprs) = setup_exprs(&["17", "42"]);
    let expr = factory.create_binary_expression(exprs[0], AstBinaryOperator::Plus, exprs[1]);
    assert_eq!(generate_with_context(expr, Some(sf), Some(ec)), "17 + 42");
}

#[test]
fn create_binary_expression_should_create_a_binary_operation_node_for_logical_operators() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, exprs) = setup_exprs(&["17", "42"]);
    let expr = factory.create_binary_expression(exprs[0], AstBinaryOperator::And, exprs[1]);
    assert!(is_binary_expression(expr));
    assert_eq!(
        expr.as_binary_expression().operator_token.kind(),
        Kind::AmpersandAmpersandToken
    );
    assert_eq!(generate_with_context(expr, Some(sf), Some(ec)), "17 && 42");
}

#[test]
fn create_binary_expression_should_create_a_binary_operation_node_for_exponentiation() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, exprs) = setup_exprs(&["2", "3"]);
    let expr =
        factory.create_binary_expression(exprs[0], AstBinaryOperator::Exponentiation, exprs[1]);
    assert_eq!(generate_with_context(expr, Some(sf), Some(ec)), "2 ** 3");
}

#[test]
#[should_panic(expected = "Unexpected assignment operator")]
fn create_binary_expression_should_reject_assignment_operators() {
    let (mut factory, _ec) = create_ts_factory();
    let (_sf, exprs) = setup_exprs(&["x", "42"]);
    let _ = factory.create_binary_expression(exprs[0], AstBinaryOperator::Assign, exprs[1]);
}

// createBlock()
#[test]
fn create_block_should_create_a_block_statement_containing_the_given_statements() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, stmts) = setup_stmts("x = 10;\ny = 20;");
    let block = factory.create_block(stmts);
    assert_eq!(
        generate_with_context(block, Some(sf), Some(ec)),
        "{\n    x = 10;\n    y = 20;\n}"
    );
}

// createCallExpression()
#[test]
fn create_call_expression_should_create_a_call_on_the_callee_with_the_given_args() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, exprs) = setup_exprs(&["foo", "42", "\"moo\""]);
    let call = factory.create_call_expression(exprs[0], vec![exprs[1], exprs[2]], false);
    assert_eq!(
        generate_with_context(call, Some(sf), Some(ec)),
        "foo(42, \"moo\")"
    );
}

#[test]
fn create_call_expression_should_create_a_call_marked_with_a_pure_comment_if_pure_is_true() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, exprs) = setup_exprs(&["foo", "42", "\"moo\""]);
    let call = factory.create_call_expression(exprs[0], vec![exprs[1], exprs[2]], true);
    assert_eq!(
        generate_with_context(call, Some(sf), Some(ec)),
        "/*@__PURE__*/ foo(42, \"moo\")"
    );
}

// createConditional()
#[test]
fn create_conditional_should_create_a_condition_expression() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, exprs) = setup_exprs(&["!test", "42", "\"moo\""]);
    let cond = factory.create_conditional(exprs[0], exprs[1], exprs[2]);
    assert_eq!(
        generate_with_context(cond, Some(sf), Some(ec)),
        "!test ? 42 : \"moo\""
    );
}

// createElementAccess()
#[test]
fn create_element_access_should_create_an_expression_accessing_the_element_of_an_array_or_object() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, exprs) = setup_exprs(&["obj", "\"moo\""]);
    let access = factory.create_element_access(exprs[0], exprs[1]);
    assert_eq!(
        generate_with_context(access, Some(sf), Some(ec)),
        "obj[\"moo\"]"
    );
}

// createExpressionStatement()
#[test]
fn create_expression_statement_should_create_a_statement_node_from_the_given_expression() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, exprs) = setup_exprs(&["x = 10"]);
    let stmt = factory.create_expression_statement(exprs[0]);
    assert!(is_statement(stmt));
    assert_eq!(generate_with_context(stmt, Some(sf), Some(ec)), "x = 10;");
}

// createFunctionDeclaration()
#[test]
fn create_function_declaration_should_create_a_function_declaration_node() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, stmts) = setup_stmts("{x = 10; y = 20;}");
    let num_ty = factory.create_built_in_type(BuiltInType::Number);
    let fn_decl = factory.create_function_declaration(
        "foo",
        vec![Parameter::new("arg1", None), Parameter::new("arg2", Some(num_ty))],
        stmts[0],
        None,
    );
    assert_eq!(
        generate_with_context(fn_decl, Some(sf), Some(ec)),
        "function foo(arg1, arg2: number) { x = 10; y = 20; }"
    );
}

#[test]
fn create_function_declaration_should_create_a_function_declaration_with_a_return_type() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, stmts) = setup_stmts("{x = 10; y = 20;}");
    let num_ty = factory.create_built_in_type(BuiltInType::Number);
    let bool_ty = factory.create_built_in_type(BuiltInType::Boolean);
    let fn_decl = factory.create_function_declaration(
        "foo",
        vec![Parameter::new("arg1", None), Parameter::new("arg2", Some(num_ty))],
        stmts[0],
        Some(bool_ty),
    );
    assert_eq!(
        generate_with_context(fn_decl, Some(sf), Some(ec)),
        "function foo(arg1, arg2: number): boolean { x = 10; y = 20; }"
    );
}

#[test]
fn create_function_declaration_strips_types_when_source_path_is_js() {
    let (mut factory, ec) = create_js_factory();
    let (sf, stmts) = setup_stmts("{x = 10; y = 20;}");
    let num_ty = factory.create_built_in_type(BuiltInType::Number);
    let bool_ty = factory.create_built_in_type(BuiltInType::Boolean);
    let fn_decl = factory.create_function_declaration(
        "foo",
        vec![Parameter::new("arg1", None), Parameter::new("arg2", Some(num_ty))],
        stmts[0],
        Some(bool_ty),
    );
    assert_eq!(
        generate_with_context(fn_decl, Some(sf), Some(ec)),
        "function foo(arg1, arg2) { x = 10; y = 20; }"
    );
}

// createFunctionExpression()
#[test]
fn create_function_expression_should_create_a_function_expression_node() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, stmts) = setup_stmts("{x = 10; y = 20;}");
    let num_ty = factory.create_built_in_type(BuiltInType::Number);
    let fn_expr = factory.create_function_expression(
        Some("foo"),
        vec![Parameter::new("arg1", None), Parameter::new("arg2", Some(num_ty))],
        stmts[0],
        None,
    );
    assert!(!is_statement(fn_expr));
    assert_eq!(
        generate_with_context(fn_expr, Some(sf), Some(ec)),
        "function foo(arg1, arg2: number) { x = 10; y = 20; }"
    );
}

#[test]
fn create_function_expression_should_create_a_function_expression_with_a_return_type() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, stmts) = setup_stmts("{x = 10; y = 20;}");
    let num_ty = factory.create_built_in_type(BuiltInType::Number);
    let bool_ty = factory.create_built_in_type(BuiltInType::Boolean);
    let fn_expr = factory.create_function_expression(
        Some("foo"),
        vec![Parameter::new("arg1", None), Parameter::new("arg2", Some(num_ty))],
        stmts[0],
        Some(bool_ty),
    );
    assert_eq!(
        generate_with_context(fn_expr, Some(sf), Some(ec)),
        "function foo(arg1, arg2: number): boolean { x = 10; y = 20; }"
    );
}

#[test]
fn create_function_expression_should_create_an_anonymous_function_expression_if_name_is_null() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, stmts) = setup_stmts("{x = 10; y = 20;}");
    let num_ty = factory.create_built_in_type(BuiltInType::Number);
    let fn_expr = factory.create_function_expression(
        None,
        vec![Parameter::new("arg1", None), Parameter::new("arg2", Some(num_ty))],
        stmts[0],
        None,
    );
    assert_eq!(
        generate_with_context(fn_expr, Some(sf), Some(ec)),
        "function (arg1, arg2: number) { x = 10; y = 20; }"
    );
}

// createArrowFunctionExpression()
#[test]
fn create_arrow_function_expression_should_create_an_arrow_function_with_implicit_return() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, exprs) = setup_exprs(&["arg2 + arg1"]);
    let num_ty = factory.create_built_in_type(BuiltInType::Number);
    let arrow = factory.create_arrow_function_expression(
        vec![Parameter::new("arg1", None), Parameter::new("arg2", Some(num_ty))],
        ArrowFunctionBodyNode::Expression(exprs[0]),
        None,
    );
    assert_eq!(
        generate_with_context(arrow, Some(sf), Some(ec)),
        "(arg1, arg2: number) => arg2 + arg1"
    );
}

#[test]
fn create_arrow_function_expression_should_create_an_arrow_function_with_a_return_type() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, exprs) = setup_exprs(&["arg2 + arg1"]);
    let num_ty = factory.create_built_in_type(BuiltInType::Number);
    let ret_ty = factory.create_built_in_type(BuiltInType::Number);
    let arrow = factory.create_arrow_function_expression(
        vec![Parameter::new("arg1", None), Parameter::new("arg2", Some(num_ty))],
        ArrowFunctionBodyNode::Expression(exprs[0]),
        Some(ret_ty),
    );
    assert_eq!(
        generate_with_context(arrow, Some(sf), Some(ec)),
        "(arg1, arg2: number): number => arg2 + arg1"
    );
}

#[test]
fn create_arrow_function_expression_should_create_an_arrow_function_with_implicit_return_object_literal()
 {
    let (mut factory, ec) = create_ts_factory();
    let (sf, exprs) = setup_exprs(&["{a: 1, b: 2}"]);
    let arrow = factory.create_arrow_function_expression(
        Vec::new(),
        ArrowFunctionBodyNode::Expression(exprs[0]),
        None,
    );
    assert_eq!(
        generate_with_context(arrow, Some(sf), Some(ec)),
        "() => ({ a: 1, b: 2 })"
    );
}

#[test]
fn create_arrow_function_expression_should_create_an_arrow_function_with_a_block_body() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, stmts) = setup_stmts("{x = 10; y = 20; return x + y;}");
    let num_ty = factory.create_built_in_type(BuiltInType::Number);
    let arrow = factory.create_arrow_function_expression(
        vec![Parameter::new("arg1", None), Parameter::new("arg2", Some(num_ty))],
        ArrowFunctionBodyNode::Statement(stmts[0]),
        None,
    );
    assert_eq!(
        generate_with_context(arrow, Some(sf), Some(ec)),
        "(arg1, arg2: number) => { x = 10; y = 20; return x + y; }"
    );
}

// createIdentifier()
#[test]
fn create_identifier_should_create_an_identifier_with_the_given_name() {
    let (mut factory, _ec) = create_ts_factory();
    let id = factory.create_identifier("someId");
    assert!(is_identifier(id));
    assert_eq!(id.text(), "someId");
}

// createDynamicImport()
#[test]
fn create_dynamic_import_should_create_a_dynamic_import_with_a_string_url() {
    let (mut factory, ec) = create_ts_factory();
    let dyn_imp = factory.create_dynamic_import(DynamicImportTarget::Url("./some/path".to_owned()));
    assert_eq!(
        generate_with_context(dyn_imp, None, Some(ec)),
        "import(\"./some/path\")"
    );
}

#[test]
fn create_dynamic_import_should_create_a_dynamic_import_with_an_expression_url() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, exprs) = setup_exprs(&["'/' + 'abc' + '/'"]);
    let dyn_imp = factory.create_dynamic_import(DynamicImportTarget::Expression(exprs[0]));
    assert_eq!(
        generate_with_context(dyn_imp, Some(sf), Some(ec)),
        "import('/' + 'abc' + '/')"
    );
}

// createIfStatement()
#[test]
fn create_if_statement_should_create_an_if_else_statement() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, stmts) = setup_stmts("!test; x = 10; x = 42;");
    let test_expr = stmts[0].as_expression_statement().expression();
    let if_stmt = factory.create_if_statement(test_expr, stmts[1], Some(stmts[2]));
    assert_eq!(
        generate_with_context(if_stmt, Some(sf), Some(ec)),
        "if (!test)\n    x = 10;\nelse\n    x = 42;"
    );
}

#[test]
fn create_if_statement_should_create_an_if_statement_if_the_else_expression_is_null() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, stmts) = setup_stmts("!test; x = 10;");
    let test_expr = stmts[0].as_expression_statement().expression();
    let if_stmt = factory.create_if_statement(test_expr, stmts[1], None);
    assert_eq!(
        generate_with_context(if_stmt, Some(sf), Some(ec)),
        "if (!test)\n    x = 10;"
    );
}

// createLiteral()
#[test]
fn create_literal_should_create_a_string_literal() {
    let (mut factory, ec) = create_ts_factory();
    let lit = factory.create_literal(&LiteralValue::String("moo".to_owned()));
    assert!(is_string_literal(lit));
    assert_eq!(generate_with_context(lit, None, Some(ec)), "\"moo\"");
}

#[test]
fn create_literal_should_create_a_number_literal() {
    let (mut factory, ec) = create_ts_factory();
    let lit = factory.create_literal(&LiteralValue::Int(42));
    assert!(is_numeric_literal(lit));
    assert_eq!(generate_with_context(lit, None, Some(ec)), "42");
}

#[test]
fn create_literal_should_create_an_identifier_for_nan() {
    let (mut factory, ec) = create_ts_factory();
    let lit = factory.create_literal(&LiteralValue::Number(f64::NAN));
    assert!(is_identifier(lit));
    assert_eq!(generate_with_context(lit, None, Some(ec)), "NaN");
}

#[test]
fn create_literal_should_create_a_boolean_literal() {
    let (mut factory, ec) = create_ts_factory();
    let lit = factory.create_literal(&LiteralValue::Bool(true));
    assert_eq!(lit.kind(), Kind::TrueKeyword);
    assert_eq!(generate_with_context(lit, None, Some(ec)), "true");
}

#[test]
fn create_literal_should_create_an_undefined_literal() {
    let (mut factory, ec) = create_ts_factory();
    let lit = factory.create_literal(&LiteralValue::Undefined);
    assert!(is_identifier(lit));
    assert_eq!(generate_with_context(lit, None, Some(ec)), "undefined");
}

#[test]
fn create_literal_should_create_a_null_literal() {
    let (mut factory, ec) = create_ts_factory();
    let lit = factory.create_literal(&LiteralValue::Null);
    assert_eq!(lit.kind(), Kind::NullKeyword);
    assert_eq!(generate_with_context(lit, None, Some(ec)), "null");
}

// createNewExpression()
#[test]
fn create_new_expression_should_create_a_new_operation_on_the_constructor_expression() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, exprs) = setup_exprs(&["Foo", "42", "\"moo\""]);
    let call = factory.create_new_expression(exprs[0], vec![exprs[1], exprs[2]]);
    assert_eq!(
        generate_with_context(call, Some(sf), Some(ec)),
        "new Foo(42, \"moo\")"
    );
}

// createObjectLiteral()
#[test]
fn create_object_literal_should_create_an_object_literal_node_with_the_given_properties() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, exprs) = setup_exprs(&["42", "\"moo\"", "foo"]);
    let obj = factory.create_object_literal(vec![
        ObjectLiteralProperty::Property(ObjectLiteralAssignment {
            property_name: "prop1".to_owned(),
            value: exprs[0],
            quoted: false,
            leading_comments: Vec::new(),
        }),
        ObjectLiteralProperty::Property(ObjectLiteralAssignment {
            property_name: "prop2".to_owned(),
            value: exprs[1],
            quoted: true,
            leading_comments: Vec::new(),
        }),
        ObjectLiteralProperty::Spread(ObjectLiteralSpread {
            expression: exprs[2],
        }),
    ]);
    assert_eq!(
        generate_with_context(obj, Some(sf), Some(ec)),
        "{ prop1: 42, \"prop2\": \"moo\", ...foo }"
    );
}

#[test]
fn create_object_literal_should_attach_leading_comments_to_object_literal_properties() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, exprs) = setup_exprs(&["42"]);
    let obj = factory.create_object_literal(vec![ObjectLiteralProperty::Property(
        ObjectLiteralAssignment {
            property_name: "prop1".to_owned(),
            value: exprs[0],
            quoted: false,
            leading_comments: vec![leading_comment("@ts-ignore", true, true)],
        },
    )]);
    let code = generate_with_context(obj, Some(sf), Some(ec));
    assert!(code.contains("/* @ts-ignore */"));
    assert!(code.contains("prop1: 42"));
}

// createParenthesizedExpression()
#[test]
fn create_parenthesized_expression_should_add_parentheses_around_the_given_expression() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, exprs) = setup_exprs(&["a + b"]);
    let paren = factory.create_parenthesized_expression(exprs[0]);
    assert_eq!(generate_with_context(paren, Some(sf), Some(ec)), "(a + b)");
}

// createPropertyAccess()
#[test]
fn create_property_access_should_create_a_property_access_expression_node() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, exprs) = setup_exprs(&["obj"]);
    let access = factory.create_property_access(exprs[0], "moo");
    assert_eq!(generate_with_context(access, Some(sf), Some(ec)), "obj.moo");
}

// createReturnStatement()
#[test]
fn create_return_statement_should_create_a_return_statement_returning_the_given_expression() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, exprs) = setup_exprs(&["42"]);
    let ret = factory.create_return_statement(Some(exprs[0]));
    assert_eq!(generate_with_context(ret, Some(sf), Some(ec)), "return 42;");
}

#[test]
fn create_return_statement_should_create_a_void_return_statement_if_the_expression_is_null() {
    let (mut factory, ec) = create_ts_factory();
    let ret = factory.create_return_statement(None);
    assert_eq!(generate_with_context(ret, None, Some(ec)), "return;");
}

// createTaggedTemplate()
#[test]
fn create_tagged_template_should_create_a_tagged_template_node_from_tag_elements_and_expressions() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, exprs) = setup_exprs(&["tagFn", "42", "\"moo\""]);
    let tpl = factory.create_tagged_template(
        exprs[0],
        TemplateLiteral {
            elements: vec![
                TemplateElement::new("cooked1", "raw1", None),
                TemplateElement::new("cooked2", "raw2", None),
                TemplateElement::new("cooked3", "raw3", None),
            ],
            expressions: vec![exprs[1], exprs[2]],
        },
    );
    assert_eq!(
        generate_with_context(tpl, Some(sf), Some(ec)),
        "tagFn `raw1${42}raw2${\"moo\"}raw3`"
    );
}

// createThrowStatement()
#[test]
fn create_throw_statement_should_create_a_throw_statement_throwing_the_given_expression() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, exprs) = setup_exprs(&["new Error(\"bad\")"]);
    let stmt = factory.create_throw_statement(exprs[0]);
    assert_eq!(
        generate_with_context(stmt, Some(sf), Some(ec)),
        "throw new Error(\"bad\");"
    );
}

// createTypeOfExpression()
#[test]
fn create_type_of_expression_should_create_a_typeof_expression_node() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, exprs) = setup_exprs(&["42"]);
    let e = factory.create_type_of_expression(exprs[0]);
    assert_eq!(generate_with_context(e, Some(sf), Some(ec)), "typeof 42");
}

// createVoidExpression()
#[test]
fn create_void_expression_should_create_a_void_expression_node() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, exprs) = setup_exprs(&["42"]);
    let e = factory.create_void_expression(exprs[0]);
    assert_eq!(generate_with_context(e, Some(sf), Some(ec)), "void 42");
}

// createUnaryExpression()
#[test]
fn create_unary_expression_should_create_a_unary_expression_with_the_operator_and_operand() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, exprs) = setup_exprs(&["value"]);
    let e = factory.create_prefix_unary_expression(AstUnaryOperator::Not, exprs[0]);
    assert_eq!(generate_with_context(e, Some(sf), Some(ec)), "!value");
}

#[test]
fn create_unary_expression_should_create_prefix_and_postfix_increment_decrement_expressions() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, exprs) = setup_exprs(&["a", "b", "c", "d"]);
    let e1 = factory.create_unary_expression(AstUnaryOperator::Increment, exprs[0], true);
    let e2 = factory.create_unary_expression(AstUnaryOperator::Increment, exprs[1], false);
    let e3 = factory.create_unary_expression(AstUnaryOperator::Decrement, exprs[2], true);
    let e4 = factory.create_unary_expression(AstUnaryOperator::Decrement, exprs[3], false);
    assert_eq!(generate_with_context(e1, Some(sf), Some(ec)), "++a");
    assert_eq!(generate_with_context(e2, Some(sf), Some(ec)), "b++");
    assert_eq!(generate_with_context(e3, Some(sf), Some(ec)), "--c");
    assert_eq!(generate_with_context(e4, Some(sf), Some(ec)), "d--");
}

#[test]
fn create_unary_expression_should_default_to_a_prefix_expression() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, exprs) = setup_exprs(&["a"]);
    let e = factory.create_prefix_unary_expression(AstUnaryOperator::Increment, exprs[0]);
    assert_eq!(generate_with_context(e, Some(sf), Some(ec)), "++a");
}

// createVariableDeclaration()
#[test]
fn create_variable_declaration_should_create_a_let_variable_declaration_statement() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, exprs) = setup_exprs(&["42"]);
    let decl = factory.create_variable_declaration(
        "foo",
        Some(exprs[0]),
        VariableDeclarationType::Let,
        None,
    );
    assert_eq!(
        generate_with_context(decl, Some(sf), Some(ec)),
        "let foo = 42;"
    );
}

#[test]
fn create_variable_declaration_should_create_a_const_declaration_statement() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, exprs) = setup_exprs(&["42"]);
    let decl = factory.create_variable_declaration(
        "foo",
        Some(exprs[0]),
        VariableDeclarationType::Const,
        None,
    );
    assert_eq!(
        generate_with_context(decl, Some(sf), Some(ec)),
        "const foo = 42;"
    );
}

#[test]
fn create_variable_declaration_should_create_a_downleveled_var_declaration_statement() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, exprs) = setup_exprs(&["42"]);
    let decl = factory.create_variable_declaration(
        "foo",
        Some(exprs[0]),
        VariableDeclarationType::Var,
        None,
    );
    assert_eq!(
        generate_with_context(decl, Some(sf), Some(ec)),
        "var foo = 42;"
    );
}

#[test]
fn create_variable_declaration_should_create_an_uninitialized_variable_declaration_statement() {
    let (mut factory, ec) = create_ts_factory();
    let decl = factory.create_variable_declaration("foo", None, VariableDeclarationType::Let, None);
    assert_eq!(generate_with_context(decl, None, Some(ec)), "let foo;");
}

#[test]
fn create_variable_declaration_should_create_a_variable_declaration_with_a_type() {
    let (mut factory, ec) = create_ts_factory();
    let (sf, exprs) = setup_exprs(&["42"]);
    let num_ty = factory.create_built_in_type(BuiltInType::Number);
    let decl = factory.create_variable_declaration(
        "foo",
        Some(exprs[0]),
        VariableDeclarationType::Let,
        Some(num_ty),
    );
    assert_eq!(
        generate_with_context(decl, Some(sf), Some(ec)),
        "let foo: number = 42;"
    );
}

// createRegularExpressionLiteral()
#[test]
fn create_regular_expression_literal_should_create_a_regular_expression_without_flags() {
    let (mut factory, ec) = create_ts_factory();
    let regex = factory.create_regular_expression_literal("^\\d+-foo$", None);
    assert_eq!(generate_with_context(regex, None, Some(ec)), "/^\\d+-foo$/");
}

#[test]
fn create_regular_expression_literal_should_create_a_regular_expression_with_flags() {
    let (mut factory, ec) = create_ts_factory();
    let regex = factory.create_regular_expression_literal("^\\d+-foo$", Some("gi"));
    assert_eq!(
        generate_with_context(regex, None, Some(ec)),
        "/^\\d+-foo$/gi"
    );
}

// createSpreadElement()
#[test]
fn create_spread_element_should_create_a_spread_element_in_an_array() {
    let (mut factory, ec) = create_ts_factory();
    let before = factory.create_identifier("a");
    let b = factory.create_identifier("b");
    let spread = factory.create_spread_element(b);
    let array = factory.create_array_literal(vec![before, spread]);
    assert_eq!(generate_with_context(array, None, Some(ec)), "[a, ...b]");
}

#[test]
fn create_spread_element_should_create_a_spread_in_a_call_expression() {
    let (mut factory, ec) = create_ts_factory();
    let fn_id = factory.create_identifier("fn");
    let before = factory.create_identifier("a");
    let b = factory.create_identifier("b");
    let spread = factory.create_spread_element(b);
    let call = factory.create_call_expression(fn_id, vec![before, spread], false);
    assert_eq!(generate_with_context(call, None, Some(ec)), "fn(a, ...b)");
}

// createBuiltInType()
#[test]
fn create_built_in_type_should_create_type_annotations_for_built_in_types() {
    let (mut factory, ec) = create_ts_factory();
    for (bt, expected) in [
        (BuiltInType::Any, "any"),
        (BuiltInType::Boolean, "boolean"),
        (BuiltInType::Number, "number"),
        (BuiltInType::String, "string"),
        (BuiltInType::Never, "never"),
        (BuiltInType::Unknown, "unknown"),
        (BuiltInType::Function, "Function"),
    ] {
        let ty = factory.create_built_in_type(bt);
        assert_eq!(generate_with_context(ty, None, Some(ec)), expected);
    }
}

// createExpressionType()
#[test]
fn create_expression_type_should_create_a_generic_type_annotation_for_an_identifier() {
    let (mut factory, ec) = create_ts_factory();
    let id = factory.create_identifier("MyType");
    let ty = factory.create_expression_type(id, None);
    assert_eq!(generate_with_context(ty, None, Some(ec)), "MyType");
}

#[test]
fn create_expression_type_should_create_a_generic_type_annotation_for_property_access() {
    let (mut factory, ec) = create_ts_factory();
    let ns = factory.create_identifier("ns");
    let expr = factory.create_property_access(ns, "MyType");
    let ty = factory.create_expression_type(expr, None);
    assert_eq!(generate_with_context(ty, None, Some(ec)), "ns.MyType");
}

#[test]
fn create_expression_type_should_create_a_generic_type_annotation_with_type_parameters() {
    let (mut factory, ec) = create_ts_factory();
    let id = factory.create_identifier("MyType");
    let param = factory.create_built_in_type(BuiltInType::String);
    let ty = factory.create_expression_type(id, Some(vec![param]));
    assert_eq!(generate_with_context(ty, None, Some(ec)), "MyType<string>");
}

// createArrayType()
#[test]
fn create_array_type_should_create_an_array_type_annotation() {
    let (mut factory, ec) = create_ts_factory();
    let elem = factory.create_built_in_type(BuiltInType::String);
    let ty = factory.create_array_type(elem);
    assert_eq!(generate_with_context(ty, None, Some(ec)), "string[]");
}

// createMapType()
#[test]
fn create_map_type_should_create_an_object_type_with_an_indexer() {
    let (mut factory, ec) = create_ts_factory();
    let val = factory.create_built_in_type(BuiltInType::Number);
    let ty = factory.create_map_type(val);
    assert_eq!(
        generate_with_context(ty, None, Some(ec)),
        "{\n    [key: string]: number;\n}"
    );
}

// setSourceMapRange()
#[test]
fn set_source_map_range_should_attach_the_source_map_range_to_the_given_node() {
    let (mut factory, _ec) = create_ts_factory();
    let expr = factory.create_literal(&LiteralValue::Int(42));
    assert_eq!(factory.get_source_map_location(expr), None);

    factory.set_source_map_range(
        expr,
        Some(SourceMapRange {
            start: SourceMapLocation {
                line: 0,
                column: 1,
                offset: 1,
            },
            end: SourceMapLocation {
                line: 2,
                column: 3,
                offset: 15,
            },
            content: "-****\n*****\n****".to_owned(),
            url: "other.ts".to_owned(),
        }),
    );

    assert_eq!(
        factory.get_source_map_location(expr),
        Some(&LinkerSourceMapLocation {
            filename: Some("other.ts".to_owned()),
            start: LinkerLineCol { line: 1, column: 1 },
            end: LinkerLineCol { line: 3, column: 3 },
            start_offset: 1,
            end_offset: 15,
        })
    );
}

#[test]
fn set_source_map_range_should_use_none_filename_if_url_matches_constructor_source_path() {
    let (mut factory, _ec) = create_ts_factory();
    let expr = factory.create_literal(&LiteralValue::Int(42));
    factory.set_source_map_range(
        expr,
        Some(SourceMapRange {
            start: SourceMapLocation {
                line: 0,
                column: 1,
                offset: 1,
            },
            end: SourceMapLocation {
                line: 2,
                column: 3,
                offset: 15,
            },
            content: "-****\n*****\n****".to_owned(),
            url: "/original.ts".to_owned(),
        }),
    );

    assert_eq!(
        factory.get_source_map_location(expr),
        Some(&LinkerSourceMapLocation {
            filename: None,
            start: LinkerLineCol { line: 1, column: 1 },
            end: LinkerLineCol { line: 3, column: 3 },
            start_offset: 1,
            end_offset: 15,
        })
    );
}
