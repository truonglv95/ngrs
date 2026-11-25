//! 1:1 port of
//! `_submodules/angular/packages/compiler-cli/linker/babel/test/ast/babel_ast_host_spec.ts`
//! (all 49 `it(...)` specs) tested directly against [`TypeScriptAstHost`] on parsed JS/ESM ASTs.

use ngrs_compiler::output::output_ast::LiteralValue;
use ngrs_ngtsc::linker::{AstHost, Range, TypeScriptAstHost};
use ngrs_ngtsc::translator::{AstFactory, TypeScriptAstFactory};
use pretty_assertions::assert_eq;

use crate::helpers::{generate, js_expr, js_rhs, js_stmt, parse_js};

fn block_stmt_node() -> tsrs_core::P<tsrs_ast::Node> {
    js_stmt("{}").1
}

#[test]
fn get_symbol_name_should_return_the_name_of_an_identifier() {
    let host = TypeScriptAstHost::new();
    assert_eq!(
        host.get_symbol_name(js_expr("someIdentifier")).as_deref(),
        Some("someIdentifier")
    );
}

#[test]
fn get_symbol_name_should_return_the_name_of_an_identifier_at_the_end_of_a_property_access_chain() {
    let host = TypeScriptAstHost::new();
    assert_eq!(
        host.get_symbol_name(js_expr("a.b.c.someIdentifier"))
            .as_deref(),
        Some("someIdentifier")
    );
}

#[test]
fn get_symbol_name_should_return_null_if_the_expression_has_no_identifier() {
    let host = TypeScriptAstHost::new();
    assert_eq!(host.get_symbol_name(js_expr("42")), None);
}

#[test]
fn is_string_literal_should_return_true_if_the_expression_is_a_string_literal() {
    let host = TypeScriptAstHost::new();
    assert!(host.is_string_literal(js_expr("\"moo\"")));
    assert!(host.is_string_literal(js_expr("'moo'")));
}

#[test]
fn is_string_literal_should_return_false_if_the_expression_is_not_a_string_literal() {
    let host = TypeScriptAstHost::new();
    assert!(!host.is_string_literal(js_expr("true")));
    assert!(!host.is_string_literal(js_expr("someIdentifier")));
    assert!(!host.is_string_literal(js_expr("42")));
    assert!(!host.is_string_literal(block_stmt_node()));
    assert!(!host.is_string_literal(js_expr("[]")));
    assert!(!host.is_string_literal(js_expr("null")));
    assert!(!host.is_string_literal(js_expr("'a' + 'b'")));
}

#[test]
fn is_string_literal_should_return_false_if_the_expression_is_a_template_string() {
    let host = TypeScriptAstHost::new();
    assert!(!host.is_string_literal(js_expr("`moo`")));
}

#[test]
fn parse_string_literal_should_extract_the_string_value() {
    let host = TypeScriptAstHost::new();
    assert_eq!(host.parse_string_literal(js_expr("\"moo\"")).unwrap(), "moo");
    assert_eq!(host.parse_string_literal(js_expr("'moo'")).unwrap(), "moo");
}

#[test]
fn parse_string_literal_should_error_if_the_value_is_not_a_string_literal() {
    let host = TypeScriptAstHost::new();
    assert_eq!(
        host.parse_string_literal(js_expr("42"))
            .unwrap_err()
            .message,
        "Unsupported syntax, expected a string literal."
    );
}

#[test]
fn is_numeric_literal_should_return_true_if_the_expression_is_a_number_literal() {
    let host = TypeScriptAstHost::new();
    assert!(host.is_numeric_literal(js_expr("42")));
}

#[test]
fn is_numeric_literal_should_return_false_if_the_expression_is_not_a_number_literal() {
    let host = TypeScriptAstHost::new();
    assert!(!host.is_string_literal(js_expr("true")));
    assert!(!host.is_numeric_literal(js_expr("true")));
    assert!(!host.is_numeric_literal(js_expr("\"moo\"")));
    assert!(!host.is_numeric_literal(js_expr("'moo'")));
    assert!(!host.is_numeric_literal(js_expr("someIdentifier")));
    assert!(!host.is_numeric_literal(block_stmt_node()));
    assert!(!host.is_numeric_literal(js_expr("[]")));
    assert!(!host.is_numeric_literal(js_expr("null")));
    assert!(!host.is_numeric_literal(js_expr("'a' + 'b'")));
    assert!(!host.is_numeric_literal(js_expr("`moo`")));
}

#[test]
fn parse_numeric_literal_should_extract_the_number_value() {
    let host = TypeScriptAstHost::new();
    assert!(
        (host.parse_numeric_literal(js_expr("42")).unwrap() - 42.0).abs() < f64::EPSILON
    );
}

#[test]
fn parse_numeric_literal_should_error_if_the_value_is_not_a_numeric_literal() {
    let host = TypeScriptAstHost::new();
    assert_eq!(
        host.parse_numeric_literal(js_expr("\"moo\""))
            .unwrap_err()
            .message,
        "Unsupported syntax, expected a numeric literal."
    );
}

#[test]
fn is_boolean_literal_should_return_true_if_the_expression_is_a_boolean_literal() {
    let host = TypeScriptAstHost::new();
    assert!(host.is_boolean_literal(js_expr("true")));
    assert!(host.is_boolean_literal(js_expr("false")));
}

#[test]
fn is_boolean_literal_should_return_true_if_the_expression_is_a_minified_boolean_literal() {
    let host = TypeScriptAstHost::new();
    assert!(host.is_boolean_literal(js_expr("!0")));
    assert!(host.is_boolean_literal(js_expr("!1")));
}

#[test]
fn is_boolean_literal_should_return_false_if_the_expression_is_not_a_boolean_literal() {
    let host = TypeScriptAstHost::new();
    assert!(!host.is_boolean_literal(js_expr("\"moo\"")));
    assert!(!host.is_boolean_literal(js_expr("'moo'")));
    assert!(!host.is_boolean_literal(js_expr("someIdentifier")));
    assert!(!host.is_boolean_literal(js_expr("42")));
    assert!(!host.is_boolean_literal(block_stmt_node()));
    assert!(!host.is_boolean_literal(js_expr("[]")));
    assert!(!host.is_boolean_literal(js_expr("null")));
    assert!(!host.is_boolean_literal(js_expr("'a' + 'b'")));
    assert!(!host.is_boolean_literal(js_expr("`moo`")));
    assert!(!host.is_boolean_literal(js_expr("!2")));
    assert!(!host.is_boolean_literal(js_expr("~1")));
}

#[test]
fn parse_boolean_literal_should_extract_the_boolean_value() {
    let host = TypeScriptAstHost::new();
    assert!(host.parse_boolean_literal(js_expr("true")).unwrap());
    assert!(!host.parse_boolean_literal(js_expr("false")).unwrap());
}

#[test]
fn parse_boolean_literal_should_extract_a_minified_boolean_value() {
    let host = TypeScriptAstHost::new();
    assert!(host.parse_boolean_literal(js_expr("!0")).unwrap());
    assert!(!host.parse_boolean_literal(js_expr("!1")).unwrap());
}

#[test]
fn parse_boolean_literal_should_error_if_the_value_is_not_a_boolean_literal() {
    let host = TypeScriptAstHost::new();
    assert_eq!(
        host.parse_boolean_literal(js_expr("\"moo\""))
            .unwrap_err()
            .message,
        "Unsupported syntax, expected a boolean literal."
    );
}

#[test]
fn is_array_literal_should_return_true_if_the_expression_is_an_array_literal() {
    let host = TypeScriptAstHost::new();
    assert!(host.is_array_literal(js_expr("[]")));
    assert!(host.is_array_literal(js_expr("[1, 2, 3]")));
    assert!(host.is_array_literal(js_expr("[[], []]")));
}

#[test]
fn is_array_literal_should_return_false_if_the_expression_is_not_an_array_literal() {
    let host = TypeScriptAstHost::new();
    assert!(!host.is_array_literal(js_expr("\"moo\"")));
    assert!(!host.is_array_literal(js_expr("'moo'")));
    assert!(!host.is_array_literal(js_expr("someIdentifier")));
    assert!(!host.is_array_literal(js_expr("42")));
    assert!(!host.is_array_literal(block_stmt_node()));
    assert!(!host.is_array_literal(js_expr("null")));
    assert!(!host.is_array_literal(js_expr("'a' + 'b'")));
    assert!(!host.is_array_literal(js_expr("`moo`")));
}

#[test]
fn parse_array_literal_should_extract_the_expressions_in_the_array() {
    let host = TypeScriptAstHost::new();
    assert!(host.parse_array_literal(js_expr("[]")).unwrap().is_empty());
    let arr = host.parse_array_literal(js_expr("['moo']")).unwrap();
    assert_eq!(arr.len(), 1);
    assert_eq!(host.parse_string_literal(arr[0]).unwrap(), "moo");
}

#[test]
fn parse_array_literal_should_error_if_there_is_an_empty_item() {
    let host = TypeScriptAstHost::new();
    assert_eq!(
        host.parse_array_literal(js_expr("[,]"))
            .unwrap_err()
            .message,
        "Unsupported syntax, expected element in array not to be empty."
    );
}

#[test]
fn parse_array_literal_should_error_if_there_is_a_spread_element() {
    let host = TypeScriptAstHost::new();
    assert_eq!(
        host.parse_array_literal(js_expr("[...[0,1]]"))
            .unwrap_err()
            .message,
        "Unsupported syntax, expected element in array not to use spread syntax."
    );
}

#[test]
fn is_object_literal_should_return_true_if_the_expression_is_an_object_literal() {
    let host = TypeScriptAstHost::new();
    assert!(host.is_object_literal(js_rhs("x = {}")));
    assert!(host.is_object_literal(js_rhs("x = { foo: 'bar' }")));
}

#[test]
fn is_object_literal_should_return_false_if_the_expression_is_not_an_object_literal() {
    let host = TypeScriptAstHost::new();
    assert!(!host.is_object_literal(js_rhs("x = \"moo\"")));
    assert!(!host.is_object_literal(js_rhs("x = 'moo'")));
    assert!(!host.is_object_literal(js_rhs("x = someIdentifier")));
    assert!(!host.is_object_literal(js_rhs("x = 42")));
    assert!(!host.is_object_literal(js_rhs("x = []")));
    assert!(!host.is_object_literal(js_rhs("x = null")));
    assert!(!host.is_object_literal(js_rhs("x = 'a' + 'b'")));
    assert!(!host.is_object_literal(js_rhs("x = `moo`")));
}

#[test]
fn parse_object_literal_should_extract_the_properties_from_the_object() {
    let host = TypeScriptAstHost::new();
    assert!(host.parse_object_literal(js_rhs("x = {}")).unwrap().is_empty());
    let map = host
        .parse_object_literal(js_rhs("x = {a: 'moo'}"))
        .unwrap();
    assert_eq!(map.len(), 1);
    assert_eq!(host.parse_string_literal(map["a"]).unwrap(), "moo");
}

#[test]
fn parse_object_literal_should_error_if_there_is_a_method() {
    let host = TypeScriptAstHost::new();
    assert_eq!(
        host.parse_object_literal(js_rhs("x = { foo() {} }"))
            .unwrap_err()
            .message,
        "Unsupported syntax, expected a property assignment."
    );
}

#[test]
fn parse_object_literal_should_error_if_there_is_a_spread_element() {
    let host = TypeScriptAstHost::new();
    assert_eq!(
        host.parse_object_literal(js_rhs("x = {...{a:'moo'}}"))
            .unwrap_err()
            .message,
        "Unsupported syntax, expected a property assignment."
    );
}

#[test]
fn is_function_expression_should_return_true_if_the_expression_is_a_function() {
    let host = TypeScriptAstHost::new();
    assert!(host.is_function_expression(js_rhs("x = function() {}")));
    assert!(host.is_function_expression(js_rhs("x = function foo() {}")));
    assert!(host.is_function_expression(js_rhs("x = () => {}")));
    assert!(host.is_function_expression(js_rhs("x = () => true")));
}

#[test]
fn is_function_expression_should_return_false_if_the_expression_is_a_function_declaration() {
    let host = TypeScriptAstHost::new();
    let (_sf, fn_decl) = js_stmt("function foo() {}");
    assert!(!host.is_function_expression(fn_decl));
}

#[test]
fn is_function_expression_should_return_false_if_the_expression_is_not_a_function_expression() {
    let host = TypeScriptAstHost::new();
    assert!(!host.is_function_expression(js_expr("[]")));
    assert!(!host.is_function_expression(js_expr("\"moo\"")));
    assert!(!host.is_function_expression(js_expr("'moo'")));
    assert!(!host.is_function_expression(js_expr("someIdentifier")));
    assert!(!host.is_function_expression(js_expr("42")));
    assert!(!host.is_function_expression(block_stmt_node()));
    assert!(!host.is_function_expression(js_expr("null")));
    assert!(!host.is_function_expression(js_expr("'a' + 'b'")));
    assert!(!host.is_function_expression(js_expr("`moo`")));
}

#[test]
fn parse_return_value_should_extract_the_return_value_of_a_function() {
    let host = TypeScriptAstHost::new();
    let ret = host
        .parse_return_value(js_rhs("x = function() { return 'moo'; }"))
        .unwrap();
    assert_eq!(host.parse_string_literal(ret).unwrap(), "moo");
}

#[test]
fn parse_return_value_should_extract_the_value_of_a_simple_arrow_function() {
    let host = TypeScriptAstHost::new();
    let ret = host.parse_return_value(js_rhs("x = () => 'moo'")).unwrap();
    assert_eq!(host.parse_string_literal(ret).unwrap(), "moo");
}

#[test]
fn parse_return_value_should_extract_the_return_value_of_an_arrow_function() {
    let host = TypeScriptAstHost::new();
    let ret = host
        .parse_return_value(js_rhs("x = () => { return 'moo' }"))
        .unwrap();
    assert_eq!(host.parse_string_literal(ret).unwrap(), "moo");
}

#[test]
fn parse_return_value_should_error_if_the_body_has_0_statements() {
    let host = TypeScriptAstHost::new();
    for code in ["x = function () { }", "x = () => { }"] {
        assert_eq!(
            host.parse_return_value(js_rhs(code)).unwrap_err().message,
            "Unsupported syntax, expected a function body with a single return statement."
        );
    }
}

#[test]
fn parse_return_value_should_error_if_the_body_has_more_than_1_statement() {
    let host = TypeScriptAstHost::new();
    for code in [
        "x = function () { const x = 10; return x; }",
        "x = () => { const x = 10; return x; }",
    ] {
        assert_eq!(
            host.parse_return_value(js_rhs(code)).unwrap_err().message,
            "Unsupported syntax, expected a function body with a single return statement."
        );
    }
}

#[test]
fn parse_return_value_should_error_if_the_single_statement_is_not_a_return_statement() {
    let host = TypeScriptAstHost::new();
    for code in [
        "x = function () { const x = 10; }",
        "x = () => { const x = 10; }",
    ] {
        assert_eq!(
            host.parse_return_value(js_rhs(code)).unwrap_err().message,
            "Unsupported syntax, expected a function body with a single return statement."
        );
    }
}

#[test]
fn parse_parameters_should_return_the_parameters_as_an_array_of_expressions() {
    let host = TypeScriptAstHost::new();
    for code in ["x = function(a, b) {}", "x = (a, b) => {}"] {
        let params = host.parse_parameters(js_rhs(code)).unwrap();
        let names: Vec<&str> = params.iter().map(|n| n.text()).collect();
        assert_eq!(names, vec!["a", "b"]);
    }
}

#[test]
fn parse_parameters_should_error_if_the_node_is_not_a_function_declaration_or_arrow_function() {
    let host = TypeScriptAstHost::new();
    assert_eq!(
        host.parse_parameters(js_expr("[]")).unwrap_err().message,
        "Unsupported syntax, expected a function."
    );
}

#[test]
fn parse_parameters_should_error_if_a_parameter_uses_spread_syntax() {
    let host = TypeScriptAstHost::new();
    assert_eq!(
        host.parse_parameters(js_rhs("x = function(a, ...other) {}"))
            .unwrap_err()
            .message,
        "Unsupported syntax, expected an identifier."
    );
}

#[test]
fn is_call_expression_should_return_true_if_the_expression_is_a_call_expression() {
    let host = TypeScriptAstHost::new();
    assert!(host.is_call_expression(js_expr("foo()")));
    assert!(host.is_call_expression(js_expr("foo.bar()")));
    assert!(host.is_call_expression(js_expr("(foo)(1)")));
}

#[test]
fn is_call_expression_should_return_false_if_the_expression_is_not_a_call_expression() {
    let host = TypeScriptAstHost::new();
    assert!(!host.is_call_expression(js_expr("[]")));
    assert!(!host.is_call_expression(js_expr("\"moo\"")));
    assert!(!host.is_call_expression(js_expr("'moo'")));
    assert!(!host.is_call_expression(js_expr("someIdentifier")));
    assert!(!host.is_call_expression(js_expr("42")));
    assert!(!host.is_call_expression(block_stmt_node()));
    assert!(!host.is_call_expression(js_expr("null")));
    assert!(!host.is_call_expression(js_expr("'a' + 'b'")));
    assert!(!host.is_call_expression(js_expr("`moo`")));
}

#[test]
fn parse_callee_should_return_the_callee_expression() {
    let host = TypeScriptAstHost::new();
    assert_eq!(generate(host.parse_callee(js_expr("foo()")).unwrap()), "foo");
    assert_eq!(
        generate(host.parse_callee(js_expr("foo.bar()")).unwrap()),
        "foo.bar"
    );
}

#[test]
fn parse_callee_should_error_if_the_node_is_not_a_call_expression() {
    let host = TypeScriptAstHost::new();
    assert_eq!(
        host.parse_callee(js_expr("[]")).unwrap_err().message,
        "Unsupported syntax, expected a call expression."
    );
}

#[test]
fn parse_arguments_should_return_the_arguments_as_an_array_of_expressions() {
    let host = TypeScriptAstHost::new();
    let args = host.parse_arguments(js_expr("foo(12, [])")).unwrap();
    let rendered: Vec<String> = args.into_iter().map(generate).collect();
    assert_eq!(rendered, vec!["12", "[]"]);
    assert!(host.parse_arguments(js_expr("foo.bar()")).unwrap().is_empty());
}

#[test]
fn parse_arguments_should_error_if_the_node_is_not_a_call_expression() {
    let host = TypeScriptAstHost::new();
    assert_eq!(
        host.parse_arguments(js_expr("[]")).unwrap_err().message,
        "Unsupported syntax, expected a call expression."
    );
}

#[test]
fn parse_arguments_should_error_if_an_argument_uses_spread_syntax() {
    let host = TypeScriptAstHost::new();
    assert_eq!(
        host.parse_arguments(js_expr("foo(1, ...[])"))
            .unwrap_err()
            .message,
        "Unsupported syntax, expected argument not to use spread syntax."
    );
}

#[test]
fn get_range_should_extract_the_range_from_the_expression() {
    let host = TypeScriptAstHost::new();
    let sf = parse_js("test.js", "// preamble\nx = 'moo';");
    let stmt = sf.statements().nodes()[0];
    let right = stmt
        .as_expression_statement()
        .expression()
        .as_binary_expression()
        .right
        .get();
    assert_eq!(
        host.get_range(right).unwrap(),
        Range {
            start_line: 1,
            start_col: 4,
            start_pos: 16,
            end_pos: 21,
        }
    );
}

#[test]
fn get_range_should_error_if_there_is_no_range_information() {
    let host = TypeScriptAstHost::new();
    let mut synth = TypeScriptAstFactory::new(false);
    let moo = synth.create_literal(&LiteralValue::String("moo".to_owned()));
    assert_eq!(
        host.get_range(moo).unwrap_err().message,
        "Unable to read range for node - it is missing parent information."
    );
}
