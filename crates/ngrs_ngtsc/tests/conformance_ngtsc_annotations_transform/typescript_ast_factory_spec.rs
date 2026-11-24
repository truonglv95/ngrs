//! 1:1 port of `_submodules/angular/packages/compiler-cli/src/ngtsc/translator/test/typescript_ast_factory_spec.ts`.

use ngrs_compiler::output::output_ast::{LiteralValue, leading_comment};
use ngrs_ngtsc::translator::{
    ArrowFunctionBodyNode, AstBinaryOperator, AstFactory, AstUnaryOperator, BuiltInType,
    DynamicImportTarget, ObjectLiteralAssignment, ObjectLiteralProperty, ObjectLiteralSpread,
    Parameter, SourceMapLineAndCharacter, SourceMapLocation, SourceMapRange, TemplateElement,
    TemplateLiteral, TypeScriptAstFactory, VariableDeclarationType,
};
use pretty_assertions::assert_eq;
use tsrs_ast::{
    Node, SourceFile, SourceFileParseOptions, is_expression_statement, is_identifier,
    is_numeric_literal, is_prefix_unary_expression, is_string_literal, is_token_kind,
};
use tsrs_core::{NewLineKind, P, ScriptKind};
use tsrs_parser::parse_source_file;
use tsrs_printer::{EmitContext, PrintHandlers, PrinterOptions, new_printer};

struct SetupResult {
    items: Vec<P<Node>>,
    sf: P<SourceFile>,
}

impl SetupResult {
    fn generate(&self, factory: &TypeScriptAstFactory, node: P<Node>) -> String {
        print_with_ctx(factory.emit_context(), self.sf, node)
    }
}

fn print_with_ctx(emit_ctx: P<EmitContext>, sf: P<SourceFile>, node: P<Node>) -> String {
    let opts = PrinterOptions {
        new_line: NewLineKind::LF,
        never_ascii_escape: true,
        terminate_unterminated_literals: true,
        ..PrinterOptions::default()
    };
    let mut printer = new_printer(opts, PrintHandlers::default(), Some(emit_ctx));
    printer.emit(node, Some(sf))
}

fn setup_statements(stmts: &str) -> SetupResult {
    let parse_opts = SourceFileParseOptions {
        file_name: "/test.ts".to_owned(),
        path: tsrs_core::tspath::Path::new("/test.ts"),
        ..Default::default()
    };
    let sf = parse_source_file(parse_opts, stmts, ScriptKind::TS);
    let items = sf.statements().nodes().to_vec();
    SetupResult { items, sf }
}

fn setup_expressions(exprs: &[&str]) -> SetupResult {
    let joined = format!("[{}];", exprs.join(","));
    let base = setup_statements(&joined);
    let array_stmt = base.items[0];
    let expr = array_stmt.as_expression_statement().expression();
    let elements = expr.as_array_literal_expression().elements().nodes().to_vec();
    SetupResult {
        items: elements,
        sf: base.sf,
    }
}

fn new_factory() -> TypeScriptAstFactory {
    TypeScriptAstFactory::with_emit_context(false, tsrs_printer::new_emit_context())
}

// ============================================================================
// describe('attachComments()')
// ============================================================================

#[test]
fn attach_comments_should_add_the_comments_to_the_given_statement() {
    let mut factory = new_factory();
    let setup = setup_statements("x = 10;");
    let stmt = setup.items[0];
    factory.attach_statement_comments(
        &stmt,
        &[
            leading_comment("comment 1", true, true),
            leading_comment("comment 2", false, true),
        ],
    );
    assert_eq!(
        setup.generate(&factory, stmt),
        ["/* comment 1 */", "//comment 2", "x = 10;"].join("\n")
    );
}

#[test]
fn attach_comments_should_add_the_comments_to_the_given_expression() {
    let mut factory = new_factory();
    let setup = setup_expressions(&["x + 10"]);
    let expr = setup.items[0];
    factory.attach_comments(
        &expr,
        &[
            leading_comment("comment 1", true, true),
            leading_comment("comment 2", false, true),
        ],
    );
    assert_eq!(
        setup.generate(&factory, expr),
        ["/* comment 1 */", "//comment 2", "x + 10"].join("\n")
    );
}

// ============================================================================
// describe('createArrayLiteral()')
// ============================================================================

#[test]
fn create_array_literal_should_create_an_array_node_containing_the_provided_expressions() {
    let mut factory = new_factory();
    let setup = setup_expressions(&["42", "\"moo\""]);
    let array = factory.create_array_literal(vec![setup.items[0], setup.items[1]]);
    assert_eq!(setup.generate(&factory, array), "[42, \"moo\"]");
}

// ============================================================================
// describe('createAssignment()')
// ============================================================================

#[test]
fn create_assignment_should_create_an_assignment_node_using_the_target_and_value_expressions() {
    let mut factory = new_factory();
    let setup = setup_expressions(&["x", "42"]);
    let assignment =
        factory.create_assignment(setup.items[0], AstBinaryOperator::Assign, setup.items[1]);
    assert_eq!(setup.generate(&factory, assignment), "x = 42");
}

// ============================================================================
// describe('createBinaryExpression()')
// ============================================================================

#[test]
fn create_binary_expression_should_create_a_binary_operation_node_using_the_left_and_right_expressions()
{
    let mut factory = new_factory();
    let setup = setup_expressions(&["17", "42"]);
    let bin =
        factory.create_binary_expression(setup.items[0], AstBinaryOperator::Plus, setup.items[1]);
    assert_eq!(setup.generate(&factory, bin), "17 + 42");
}

#[test]
fn create_binary_expression_should_create_a_binary_operation_node_for_exponentiation() {
    let mut factory = new_factory();
    let setup = setup_expressions(&["2", "3"]);
    let bin = factory.create_binary_expression(
        setup.items[0],
        AstBinaryOperator::Exponentiation,
        setup.items[1],
    );
    assert_eq!(setup.generate(&factory, bin), "2 ** 3");
}

// ============================================================================
// describe('createDynamicImport()')
// ============================================================================

#[test]
fn create_dynamic_import_should_create_a_dynamic_import_expression_from_a_string_url() {
    let mut factory = new_factory();
    let setup = setup_expressions(&[""]);
    let url = "./some/path";
    let imp = factory.create_dynamic_import(DynamicImportTarget::Url(url.to_owned()));
    assert_eq!(setup.generate(&factory, imp), format!("import(\"{url}\")"));
}

#[test]
fn create_dynamic_import_should_create_a_dynamic_import_expression_from_an_expression_url() {
    let mut factory = new_factory();
    let setup = setup_expressions(&["'/' + 'abc' + '/'"]);
    let imp = factory.create_dynamic_import(DynamicImportTarget::Expression(setup.items[0]));
    assert_eq!(setup.generate(&factory, imp), "import('/' + 'abc' + '/')");
}

// ============================================================================
// describe('createBlock()')
// ============================================================================

#[test]
fn create_block_should_create_a_block_statement_containing_the_given_statements() {
    let mut factory = new_factory();
    let setup = setup_statements("x = 10; y = 20;");
    let block = factory.create_block(setup.items.clone());
    assert_eq!(
        setup.generate(&factory, block),
        ["{", "    x = 10;", "    y = 20;", "}"].join("\n")
    );
}

// ============================================================================
// describe('createCallExpression()')
// ============================================================================

#[test]
fn create_call_expression_should_create_a_call_on_the_callee_with_the_given_args() {
    let mut factory = new_factory();
    let setup = setup_expressions(&["foo", "42", "\"moo\""]);
    let call =
        factory.create_call_expression(setup.items[0], vec![setup.items[1], setup.items[2]], false);
    assert_eq!(setup.generate(&factory, call), "foo(42, \"moo\")");
}

#[test]
fn create_call_expression_should_create_a_call_marked_with_a_pure_comment_if_pure_is_true() {
    let mut factory = new_factory();
    let setup = setup_expressions(&["foo", "42", "\"moo\""]);
    let call =
        factory.create_call_expression(setup.items[0], vec![setup.items[1], setup.items[2]], true);
    assert_eq!(
        setup.generate(&factory, call),
        "/*@__PURE__*/ foo(42, \"moo\")"
    );
}

#[test]
fn create_call_expression_should_create_a_call_marked_with_a_closure_style_pure_comment_if_pure_is_true()
{
    let mut factory = TypeScriptAstFactory::with_emit_context(true, tsrs_printer::new_emit_context());
    let setup = setup_expressions(&["foo", "42", "\"moo\""]);
    let call =
        factory.create_call_expression(setup.items[0], vec![setup.items[1], setup.items[2]], true);
    assert_eq!(
        setup.generate(&factory, call),
        "/** @pureOrBreakMyCode */ foo(42, \"moo\")"
    );
}

// ============================================================================
// describe('createConditional()')
// ============================================================================

#[test]
fn create_conditional_should_create_a_condition_expression() {
    let mut factory = new_factory();
    let setup = setup_expressions(&["!test", "42", "\"moo\""]);
    let cond = factory.create_conditional(setup.items[0], setup.items[1], setup.items[2]);
    assert_eq!(setup.generate(&factory, cond), "!test ? 42 : \"moo\"");
}

// ============================================================================
// describe('createElementAccess()')
// ============================================================================

#[test]
fn create_element_access_should_create_an_expression_accessing_the_element_of_an_array_object() {
    let mut factory = new_factory();
    let setup = setup_expressions(&["obj", "\"moo\""]);
    let access = factory.create_element_access(setup.items[0], setup.items[1]);
    assert_eq!(setup.generate(&factory, access), "obj[\"moo\"]");
}

// ============================================================================
// describe('createExpressionStatement()')
// ============================================================================

#[test]
fn create_expression_statement_should_create_a_statement_node_from_the_given_expression() {
    let mut factory = new_factory();
    let setup = setup_expressions(&["x = 10"]);
    let stmt = factory.create_expression_statement(setup.items[0]);
    assert!(is_expression_statement(stmt));
    assert_eq!(setup.generate(&factory, stmt), "x = 10;");
}

// ============================================================================
// describe('createFunctionDeclaration()')
// ============================================================================

#[test]
fn create_function_declaration_should_create_a_function_declaration_node_with_the_given_name_parameters_and_body_statements()
{
    let mut factory = new_factory();
    let setup = setup_statements("{x = 10; y = 20;}");
    let num_type = factory.create_built_in_type(BuiltInType::Number);
    let func = factory.create_function_declaration(
        "foo",
        vec![
            Parameter {
                name: "arg1".to_owned(),
                r#type: None,
            },
            Parameter {
                name: "arg2".to_owned(),
                r#type: Some(num_type),
            },
        ],
        setup.items[0],
        None,
    );
    assert_eq!(
        setup.generate(&factory, func),
        "function foo(arg1, arg2: number) { x = 10; y = 20; }"
    );
}

#[test]
fn create_function_declaration_should_create_a_function_declaration_with_a_return_type() {
    let mut factory = new_factory();
    let setup = setup_statements("{x = 10; y = 20;}");
    let num_type = factory.create_built_in_type(BuiltInType::Number);
    let bool_type = factory.create_built_in_type(BuiltInType::Boolean);
    let func = factory.create_function_declaration(
        "foo",
        vec![
            Parameter {
                name: "arg1".to_owned(),
                r#type: None,
            },
            Parameter {
                name: "arg2".to_owned(),
                r#type: Some(num_type),
            },
        ],
        setup.items[0],
        Some(bool_type),
    );
    assert_eq!(
        setup.generate(&factory, func),
        "function foo(arg1, arg2: number): boolean { x = 10; y = 20; }"
    );
}

// ============================================================================
// describe('createFunctionExpression()')
// ============================================================================

#[test]
fn create_function_expression_should_create_a_function_expression_node_with_the_given_name_parameters_and_body_statements()
{
    let mut factory = new_factory();
    let setup = setup_statements("{x = 10; y = 20;}");
    let num_type = factory.create_built_in_type(BuiltInType::Number);
    let func = factory.create_function_expression(
        Some("foo"),
        vec![
            Parameter {
                name: "arg1".to_owned(),
                r#type: None,
            },
            Parameter {
                name: "arg2".to_owned(),
                r#type: Some(num_type),
            },
        ],
        setup.items[0],
        None,
    );
    assert!(!is_expression_statement(func));
    assert_eq!(
        setup.generate(&factory, func),
        "function foo(arg1, arg2: number) { x = 10; y = 20; }"
    );
}

#[test]
fn create_function_expression_should_create_a_function_expression_with_a_return_type() {
    let mut factory = new_factory();
    let setup = setup_statements("{x = 10; y = 20;}");
    let num_type = factory.create_built_in_type(BuiltInType::Number);
    let bool_type = factory.create_built_in_type(BuiltInType::Boolean);
    let func = factory.create_function_expression(
        Some("foo"),
        vec![
            Parameter {
                name: "arg1".to_owned(),
                r#type: None,
            },
            Parameter {
                name: "arg2".to_owned(),
                r#type: Some(num_type),
            },
        ],
        setup.items[0],
        Some(bool_type),
    );
    assert_eq!(
        setup.generate(&factory, func),
        "function foo(arg1, arg2: number): boolean { x = 10; y = 20; }"
    );
}

#[test]
fn create_function_expression_should_create_an_anonymous_function_expression_node_if_the_name_is_null()
{
    let mut factory = new_factory();
    let setup = setup_statements("{x = 10; y = 20;}");
    let num_type = factory.create_built_in_type(BuiltInType::Number);
    let func = factory.create_function_expression(
        None,
        vec![
            Parameter {
                name: "arg1".to_owned(),
                r#type: None,
            },
            Parameter {
                name: "arg2".to_owned(),
                r#type: Some(num_type),
            },
        ],
        setup.items[0],
        None,
    );
    assert_eq!(
        setup.generate(&factory, func),
        "function (arg1, arg2: number) { x = 10; y = 20; }"
    );
}

// ============================================================================
// describe('createIdentifier()')
// ============================================================================

#[test]
fn create_identifier_should_create_an_identifier_with_the_given_name() {
    let mut factory = new_factory();
    let id = factory.create_identifier("someId");
    assert!(is_identifier(id));
    assert_eq!(id.text(), "someId");
}

// ============================================================================
// describe('createIfStatement()')
// ============================================================================

#[test]
fn create_if_statement_should_create_an_if_else_statement() {
    let mut factory = new_factory();
    let setup = setup_statements("!test;x = 10;x = 42;");
    let test = setup.items[0].as_expression_statement().expression();
    let if_stmt = factory.create_if_statement(test, setup.items[1], Some(setup.items[2]));
    assert_eq!(
        setup.generate(&factory, if_stmt),
        ["if (!test)", "    x = 10;", "else", "    x = 42;"].join("\n")
    );
}

#[test]
fn create_if_statement_should_create_an_if_statement_if_the_else_expression_is_null() {
    let mut factory = new_factory();
    let setup = setup_statements("!test;x = 10;");
    let test = setup.items[0].as_expression_statement().expression();
    let if_stmt = factory.create_if_statement(test, setup.items[1], None);
    assert_eq!(
        setup.generate(&factory, if_stmt),
        ["if (!test)", "    x = 10;"].join("\n")
    );
}

// ============================================================================
// describe('createArrowFunctionExpression()')
// ============================================================================

#[test]
fn create_arrow_function_expression_should_create_an_arrow_function_with_an_implicit_return_if_a_single_statement_is_provided()
{
    let mut factory = new_factory();
    let setup = setup_expressions(&["arg2 + arg1"]);
    let num_type = factory.create_built_in_type(BuiltInType::Number);
    let func = factory.create_arrow_function_expression(
        vec![
            Parameter {
                name: "arg1".to_owned(),
                r#type: None,
            },
            Parameter {
                name: "arg2".to_owned(),
                r#type: Some(num_type),
            },
        ],
        ArrowFunctionBodyNode::Expression(setup.items[0]),
        None,
    );
    assert_eq!(
        setup.generate(&factory, func),
        "(arg1, arg2: number) => arg2 + arg1"
    );
}

#[test]
fn create_arrow_function_expression_should_create_an_arrow_function_with_a_return_type() {
    let mut factory = new_factory();
    let setup = setup_expressions(&["arg2 + arg1"]);
    let num_type = factory.create_built_in_type(BuiltInType::Number);
    let ret_type = factory.create_built_in_type(BuiltInType::Number);
    let func = factory.create_arrow_function_expression(
        vec![
            Parameter {
                name: "arg1".to_owned(),
                r#type: None,
            },
            Parameter {
                name: "arg2".to_owned(),
                r#type: Some(num_type),
            },
        ],
        ArrowFunctionBodyNode::Expression(setup.items[0]),
        Some(ret_type),
    );
    assert_eq!(
        setup.generate(&factory, func),
        "(arg1, arg2: number): number => arg2 + arg1"
    );
}

#[test]
fn create_arrow_function_expression_should_create_an_arrow_function_with_an_implicit_return_object_literal()
{
    let mut factory = new_factory();
    let setup = setup_expressions(&["{a: 1, b: 2}"]);
    let func = factory.create_arrow_function_expression(
        Vec::new(),
        ArrowFunctionBodyNode::Expression(setup.items[0]),
        None,
    );
    assert_eq!(setup.generate(&factory, func), "() => ({ a: 1, b: 2 })");
}

#[test]
fn create_arrow_function_expression_should_create_an_arrow_function_with_a_body_when_an_array_of_statements_is_provided()
{
    let mut factory = new_factory();
    let setup = setup_statements("{x = 10; y = 20; return x + y;}");
    let num_type = factory.create_built_in_type(BuiltInType::Number);
    let func = factory.create_arrow_function_expression(
        vec![
            Parameter {
                name: "arg1".to_owned(),
                r#type: None,
            },
            Parameter {
                name: "arg2".to_owned(),
                r#type: Some(num_type),
            },
        ],
        ArrowFunctionBodyNode::Statement(setup.items[0]),
        None,
    );
    assert_eq!(
        setup.generate(&factory, func),
        "(arg1, arg2: number) => { x = 10; y = 20; return x + y; }"
    );
}

// ============================================================================
// describe('createLiteral()')
// ============================================================================

#[test]
fn create_literal_should_create_a_string_literal() {
    let mut factory = new_factory();
    let setup = setup_statements("");
    let lit = factory.create_literal(&LiteralValue::String("moo".to_owned()));
    assert!(is_string_literal(lit));
    assert_eq!(setup.generate(&factory, lit), "\"moo\"");
}

#[test]
fn create_literal_should_create_a_number_literal() {
    let mut factory = new_factory();
    let setup = setup_statements("");
    let lit = factory.create_literal(&LiteralValue::Int(42));
    assert!(is_numeric_literal(lit));
    assert_eq!(setup.generate(&factory, lit), "42");
}

#[test]
fn create_literal_should_create_a_negative_number_literal() {
    let mut factory = new_factory();
    let setup = setup_statements("");
    let lit = factory.create_literal(&LiteralValue::Int(-42));
    assert!(is_prefix_unary_expression(lit));
    assert_eq!(setup.generate(&factory, lit), "-42");
}

#[test]
fn create_literal_should_create_a_number_literal_for_nan() {
    let mut factory = new_factory();
    let setup = setup_statements("");
    let lit = factory.create_literal(&LiteralValue::Number(f64::NAN));
    assert!(is_numeric_literal(lit));
    assert_eq!(setup.generate(&factory, lit), "NaN");
}

#[test]
fn create_literal_should_create_a_boolean_literal() {
    let mut factory = new_factory();
    let setup = setup_statements("");
    let lit = factory.create_literal(&LiteralValue::Bool(true));
    assert!(is_token_kind(lit.kind()));
    assert_eq!(setup.generate(&factory, lit), "true");
}

#[test]
fn create_literal_should_create_an_undefined_literal() {
    let mut factory = new_factory();
    let setup = setup_statements("");
    let lit = factory.create_literal(&LiteralValue::Undefined);
    assert!(is_identifier(lit));
    assert_eq!(setup.generate(&factory, lit), "undefined");
}

#[test]
fn create_literal_should_create_a_null_literal() {
    let mut factory = new_factory();
    let setup = setup_statements("");
    let lit = factory.create_literal(&LiteralValue::Null);
    assert!(is_token_kind(lit.kind()));
    assert_eq!(setup.generate(&factory, lit), "null");
}

// ============================================================================
// describe('createNewExpression()')
// ============================================================================

#[test]
fn create_new_expression_should_create_a_new_operation_on_the_constructor_expression_with_the_given_args()
{
    let mut factory = new_factory();
    let setup = setup_expressions(&["Foo", "42", "\"moo\""]);
    let call = factory.create_new_expression(setup.items[0], vec![setup.items[1], setup.items[2]]);
    assert_eq!(setup.generate(&factory, call), "new Foo(42, \"moo\")");
}

// ============================================================================
// describe('createObjectLiteral()')
// ============================================================================

#[test]
fn create_object_literal_should_create_an_object_literal_node_with_the_given_properties() {
    let mut factory = new_factory();
    let setup = setup_expressions(&["42", "\"moo\"", "foo"]);
    let obj = factory.create_object_literal(vec![
        ObjectLiteralProperty::Property(ObjectLiteralAssignment {
            property_name: "prop1".to_owned(),
            value: setup.items[0],
            quoted: false,
            leading_comments: Vec::new(),
        }),
        ObjectLiteralProperty::Property(ObjectLiteralAssignment {
            property_name: "prop2".to_owned(),
            value: setup.items[1],
            quoted: true,
            leading_comments: Vec::new(),
        }),
        ObjectLiteralProperty::Spread(ObjectLiteralSpread {
            expression: setup.items[2],
        }),
    ]);
    assert_eq!(
        setup.generate(&factory, obj),
        "{ prop1: 42, \"prop2\": \"moo\", ...foo }"
    );
}

#[test]
fn create_object_literal_should_attach_leading_comments_to_object_literal_properties() {
    let mut factory = new_factory();
    let setup = setup_expressions(&["42"]);
    let obj = factory.create_object_literal(vec![ObjectLiteralProperty::Property(
        ObjectLiteralAssignment {
            property_name: "prop1".to_owned(),
            value: setup.items[0],
            quoted: false,
            leading_comments: vec![leading_comment("@ts-ignore", true, true)],
        },
    )]);
    assert_eq!(
        setup.generate(&factory, obj),
        "{ /* @ts-ignore */\n    prop1: 42 }"
    );
}

// ============================================================================
// describe('createParenthesizedExpression()')
// ============================================================================

#[test]
fn create_parenthesized_expression_should_add_parentheses_around_the_given_expression() {
    let mut factory = new_factory();
    let setup = setup_expressions(&["a + b"]);
    let paren = factory.create_parenthesized_expression(setup.items[0]);
    assert_eq!(setup.generate(&factory, paren), "(a + b)");
}

// ============================================================================
// describe('createPropertyAccess()')
// ============================================================================

#[test]
fn create_property_access_should_create_a_property_access_expression_node() {
    let mut factory = new_factory();
    let setup = setup_expressions(&["obj"]);
    let access = factory.create_property_access(setup.items[0], "moo");
    assert_eq!(setup.generate(&factory, access), "obj.moo");
}

// ============================================================================
// describe('createReturnStatement()')
// ============================================================================

#[test]
fn create_return_statement_should_create_a_return_statement_returning_the_given_expression() {
    let mut factory = new_factory();
    let setup = setup_expressions(&["42"]);
    let ret = factory.create_return_statement(Some(setup.items[0]));
    assert_eq!(setup.generate(&factory, ret), "return 42;");
}

#[test]
fn create_return_statement_should_create_a_void_return_statement_if_the_expression_is_null() {
    let mut factory = new_factory();
    let setup = setup_statements("");
    let ret = factory.create_return_statement(None);
    assert_eq!(setup.generate(&factory, ret), "return;");
}

// ============================================================================
// describe('createTaggedTemplate()')
// ============================================================================

#[test]
fn create_tagged_template_should_create_a_tagged_template_node_from_the_tag_elements_and_expressions()
{
    let mut factory = new_factory();
    let elements = vec![
        TemplateElement {
            raw: "raw\\n1".to_owned(),
            cooked: "raw\n1".to_owned(),
            range: None,
        },
        TemplateElement {
            raw: "raw\\n2".to_owned(),
            cooked: "raw\n2".to_owned(),
            range: None,
        },
        TemplateElement {
            raw: "raw\\n3".to_owned(),
            cooked: "raw\n3".to_owned(),
            range: None,
        },
    ];
    let setup = setup_expressions(&["tagFn", "42", "\"moo\""]);
    let tpl = factory.create_tagged_template(
        setup.items[0],
        TemplateLiteral {
            elements,
            expressions: vec![setup.items[1], setup.items[2]],
        },
    );
    assert_eq!(
        setup.generate(&factory, tpl),
        "tagFn `raw\\n1${42}raw\\n2${\"moo\"}raw\\n3`"
    );
}

// ============================================================================
// describe('createThrowStatement()')
// ============================================================================

#[test]
fn create_throw_statement_should_create_a_throw_statement_throwing_the_given_expression() {
    let mut factory = new_factory();
    let setup = setup_expressions(&["new Error(\"bad\")"]);
    let throw_stmt = factory.create_throw_statement(setup.items[0]);
    assert_eq!(
        setup.generate(&factory, throw_stmt),
        "throw new Error(\"bad\");"
    );
}

// ============================================================================
// describe('createTypeOfExpression()')
// ============================================================================

#[test]
fn create_type_of_expression_should_create_a_typeof_expression_node() {
    let mut factory = new_factory();
    let setup = setup_expressions(&["42"]);
    let typeof_expr = factory.create_type_of_expression(setup.items[0]);
    assert_eq!(setup.generate(&factory, typeof_expr), "typeof 42");
}

// ============================================================================
// describe('createVoidExpression()')
// ============================================================================

#[test]
fn create_void_expression_should_create_a_void_expression_node() {
    let mut factory = new_factory();
    let setup = setup_expressions(&["42"]);
    let void_expr = factory.create_void_expression(setup.items[0]);
    assert_eq!(setup.generate(&factory, void_expr), "void 42");
}

// ============================================================================
// describe('createUnaryExpression()')
// ============================================================================

#[test]
fn create_unary_expression_should_create_a_unary_expression_with_the_operator_and_operand() {
    let mut factory = new_factory();
    let setup = setup_expressions(&["value"]);
    let unary = factory.create_unary_expression(AstUnaryOperator::Not, setup.items[0], true);
    assert_eq!(setup.generate(&factory, unary), "!value");
}

#[test]
fn create_unary_expression_should_create_prefix_and_postfix_increment_decrement_expressions() {
    let mut factory = new_factory();
    let setup = setup_expressions(&["a; b; c; d;"]);
    let p_inc = factory.create_unary_expression(AstUnaryOperator::Increment, setup.items[0], true);
    let s_inc = factory.create_unary_expression(AstUnaryOperator::Increment, setup.items[1], false);
    let p_dec = factory.create_unary_expression(AstUnaryOperator::Decrement, setup.items[2], true);
    let s_dec =
        factory.create_unary_expression(AstUnaryOperator::Decrement, setup.items[3], false);
    assert_eq!(setup.generate(&factory, p_inc), "++a");
    assert_eq!(setup.generate(&factory, s_inc), "b++");
    assert_eq!(setup.generate(&factory, p_dec), "--c");
    assert_eq!(setup.generate(&factory, s_dec), "d--");
}

// ============================================================================
// describe('createVariableDeclaration()')
// ============================================================================

#[test]
fn create_variable_declaration_should_create_a_variable_declaration_statement_node_for_the_given_variable_name_and_initializer()
{
    let mut factory = new_factory();
    let setup = setup_expressions(&["42"]);
    let decl = factory.create_variable_declaration(
        "foo",
        Some(setup.items[0]),
        VariableDeclarationType::Let,
        None,
    );
    assert_eq!(setup.generate(&factory, decl), "let foo = 42;");
}

#[test]
fn create_variable_declaration_should_create_a_constant_declaration_statement_node_for_the_given_variable_name_and_initializer()
{
    let mut factory = new_factory();
    let setup = setup_expressions(&["42"]);
    let decl = factory.create_variable_declaration(
        "foo",
        Some(setup.items[0]),
        VariableDeclarationType::Const,
        None,
    );
    assert_eq!(setup.generate(&factory, decl), "const foo = 42;");
}

#[test]
fn create_variable_declaration_should_create_a_downleveled_declaration_statement_node_for_the_given_variable_name_and_initializer()
{
    let mut factory = new_factory();
    let setup = setup_expressions(&["42"]);
    let decl = factory.create_variable_declaration(
        "foo",
        Some(setup.items[0]),
        VariableDeclarationType::Var,
        None,
    );
    assert_eq!(setup.generate(&factory, decl), "var foo = 42;");
}

#[test]
fn create_variable_declaration_should_create_an_uninitialized_variable_declaration_statement_node_for_the_given_variable_name_and_a_null_initializer()
{
    let mut factory = new_factory();
    let setup = setup_statements("");
    let decl =
        factory.create_variable_declaration("foo", None, VariableDeclarationType::Let, None);
    assert_eq!(setup.generate(&factory, decl), "let foo;");
}

#[test]
fn create_variable_declaration_should_create_a_variable_declaration_with_a_type() {
    let mut factory = new_factory();
    let setup = setup_expressions(&["42"]);
    let num_type = factory.create_built_in_type(BuiltInType::Number);
    let decl = factory.create_variable_declaration(
        "foo",
        Some(setup.items[0]),
        VariableDeclarationType::Let,
        Some(num_type),
    );
    assert_eq!(setup.generate(&factory, decl), "let foo: number = 42;");
}

// ============================================================================
// describe('createRegularExpressionLiteral()')
// ============================================================================

#[test]
fn create_regular_expression_literal_should_create_a_regular_expressions_without_flags() {
    let mut factory = new_factory();
    let setup = setup_statements("");
    let regex = factory.create_regular_expression_literal("^\\d+-foo$", None);
    assert_eq!(setup.generate(&factory, regex), "/^\\d+-foo$/");
}

#[test]
fn create_regular_expression_literal_should_create_a_regular_expressions_with_flags() {
    let mut factory = new_factory();
    let setup = setup_statements("");
    let regex = factory.create_regular_expression_literal("^\\d+-foo$", Some("gi"));
    assert_eq!(setup.generate(&factory, regex), "/^\\d+-foo$/gi");
}

// ============================================================================
// describe('createSpreadElement()')
// ============================================================================

#[test]
fn create_spread_element_should_create_a_spread_element_in_an_array() {
    let mut factory = new_factory();
    let setup = setup_statements("");
    let before = factory.create_identifier("a");
    let id_b = factory.create_identifier("b");
    let spread = factory.create_spread_element(id_b);
    let arr = factory.create_array_literal(vec![before, spread]);
    assert_eq!(setup.generate(&factory, arr), "[a, ...b]");
}

#[test]
fn create_spread_element_should_create_a_spread_in_a_call_expression() {
    let mut factory = new_factory();
    let setup = setup_statements("");
    let func = factory.create_identifier("fn");
    let before = factory.create_identifier("a");
    let id_b = factory.create_identifier("b");
    let spread = factory.create_spread_element(id_b);
    let call = factory.create_call_expression(func, vec![before, spread], false);
    assert_eq!(setup.generate(&factory, call), "fn(a, ...b)");
}

// ============================================================================
// describe('createBuiltInType()')
// ============================================================================

#[test]
fn create_built_in_type_should_create_keyword_type_nodes_for_simple_types() {
    let mut factory = new_factory();
    let setup = setup_statements("");
    let t_any = factory.create_built_in_type(BuiltInType::Any);
    let t_bool = factory.create_built_in_type(BuiltInType::Boolean);
    let t_num = factory.create_built_in_type(BuiltInType::Number);
    let t_str = factory.create_built_in_type(BuiltInType::String);
    let t_never = factory.create_built_in_type(BuiltInType::Never);
    let t_unk = factory.create_built_in_type(BuiltInType::Unknown);
    assert_eq!(setup.generate(&factory, t_any), "any");
    assert_eq!(setup.generate(&factory, t_bool), "boolean");
    assert_eq!(setup.generate(&factory, t_num), "number");
    assert_eq!(setup.generate(&factory, t_str), "string");
    assert_eq!(setup.generate(&factory, t_never), "never");
    assert_eq!(setup.generate(&factory, t_unk), "unknown");
}

#[test]
fn create_built_in_type_should_create_a_type_reference_for_function() {
    let mut factory = new_factory();
    let setup = setup_statements("");
    let t_fn = factory.create_built_in_type(BuiltInType::Function);
    assert_eq!(setup.generate(&factory, t_fn), "Function");
}

// ============================================================================
// describe('createExpressionType()')
// ============================================================================

#[test]
fn create_expression_type_should_create_a_type_reference_for_an_identifier() {
    let mut factory = new_factory();
    let setup = setup_expressions(&["MyType"]);
    let ty = factory.create_expression_type(setup.items[0], None);
    assert_eq!(setup.generate(&factory, ty), "MyType");
}

#[test]
fn create_expression_type_should_create_a_type_reference_for_a_property_access() {
    let mut factory = new_factory();
    let setup = setup_expressions(&["ns.MyType"]);
    let ty = factory.create_expression_type(setup.items[0], None);
    assert_eq!(setup.generate(&factory, ty), "ns.MyType");
}

#[test]
fn create_expression_type_should_create_a_type_reference_with_type_parameters() {
    let mut factory = new_factory();
    let setup = setup_expressions(&["MyType"]);
    let type_param = factory.create_built_in_type(BuiltInType::String);
    let ty = factory.create_expression_type(setup.items[0], Some(vec![type_param]));
    assert_eq!(setup.generate(&factory, ty), "MyType<string>");
}

// ============================================================================
// describe('createArrayType()')
// ============================================================================

#[test]
fn create_array_type_should_create_an_array_type_node() {
    let mut factory = new_factory();
    let setup = setup_statements("");
    let elem_ty = factory.create_built_in_type(BuiltInType::String);
    let ty = factory.create_array_type(elem_ty);
    assert_eq!(setup.generate(&factory, ty), "string[]");
}

// ============================================================================
// describe('createMapType()')
// ============================================================================

#[test]
fn create_map_type_should_create_a_type_literal_with_an_index_signature() {
    let mut factory = new_factory();
    let setup = setup_statements("");
    let val_ty = factory.create_built_in_type(BuiltInType::Number);
    let ty = factory.create_map_type(val_ty);
    assert_eq!(
        setup.generate(&factory, ty),
        "{\n    [key: string]: number;\n}"
    );
}

// ============================================================================
// describe('setSourceMapRange()')
// ============================================================================

#[test]
fn set_source_map_range_should_attach_the_source_map_range_to_the_given_node() {
    let mut factory = new_factory();
    let setup = setup_expressions(&["42"]);
    let expr = setup.items[0];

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
            url: "original.ts".to_owned(),
        }),
    );

    let range = factory
        .get_source_map_range(expr)
        .expect("expected attached sourceMapRange");
    assert_eq!(range.pos, 1);
    assert_eq!(range.end, 15);
    assert_eq!(
        range
            .source
            .as_ref()
            .map(|s| s.get_line_and_character_of_position(range.pos)),
        Some(SourceMapLineAndCharacter {
            line: 0,
            character: 1,
        })
    );
    assert_eq!(
        range
            .source
            .as_ref()
            .map(|s| s.get_line_and_character_of_position(range.end)),
        Some(SourceMapLineAndCharacter {
            line: 2,
            character: 3,
        })
    );
}
