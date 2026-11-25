//! 1:1 port of
//! `_submodules/angular/packages/compiler-cli/linker/test/ast/typescript/typescript_ast_host_spec.ts`
//! (all 48 `it(...)` specs).

use ngrs_compiler::output::output_ast::LiteralValue;
use ngrs_ngtsc::linker::{AstHost, Range, TypeScriptAstHost};
use ngrs_ngtsc::translator::{AstFactory, TypeScriptAstFactory};
use pretty_assertions::assert_eq;
use tsrs_ast::Kind;

use crate::helpers::{ts_expr, ts_rhs};

#[test]
fn get_symbol_name_should_return_the_name_of_an_identifier() {
    let host = TypeScriptAstHost::new();
    assert_eq!(
        host.get_symbol_name(ts_expr("someIdentifier")).as_deref(),
        Some("someIdentifier")
    );
}

#[test]
fn get_symbol_name_should_return_the_name_of_an_identifier_at_the_end_of_a_property_access_chain() {
    let host = TypeScriptAstHost::new();
    assert_eq!(
        host.get_symbol_name(ts_expr("a.b.c.someIdentifier"))
            .as_deref(),
        Some("someIdentifier")
    );
}

#[test]
fn get_symbol_name_should_return_null_if_the_expression_has_no_identifier() {
    let host = TypeScriptAstHost::new();
    assert_eq!(host.get_symbol_name(ts_expr("42")), None);
}

#[test]
fn is_string_literal_should_return_true_if_the_expression_is_a_string_literal() {
    let host = TypeScriptAstHost::new();
    assert!(host.is_string_literal(ts_expr("\"moo\"")));
    assert!(host.is_string_literal(ts_expr("'moo'")));
}

#[test]
fn is_string_literal_should_return_false_if_the_expression_is_not_a_string_literal() {
    let host = TypeScriptAstHost::new();
    assert!(!host.is_string_literal(ts_expr("true")));
    assert!(!host.is_string_literal(ts_expr("someIdentifier")));
    assert!(!host.is_string_literal(ts_expr("42")));
    assert!(!host.is_string_literal(ts_rhs("x = {}")));
    assert!(!host.is_string_literal(ts_expr("[]")));
    assert!(!host.is_string_literal(ts_expr("null")));
    assert!(!host.is_string_literal(ts_expr("'a' + 'b'")));
}

#[test]
fn is_string_literal_should_return_false_if_the_expression_is_a_template_string() {
    let host = TypeScriptAstHost::new();
    assert!(!host.is_string_literal(ts_expr("`moo`")));
}

#[test]
fn parse_string_literal_should_extract_the_string_value() {
    let host = TypeScriptAstHost::new();
    assert_eq!(host.parse_string_literal(ts_expr("\"moo\"")).unwrap(), "moo");
    assert_eq!(host.parse_string_literal(ts_expr("'moo'")).unwrap(), "moo");
}

#[test]
fn parse_string_literal_should_error_if_the_value_is_not_a_string_literal() {
    let host = TypeScriptAstHost::new();
    assert_eq!(
        host.parse_string_literal(ts_expr("42"))
            .unwrap_err()
            .message,
        "Unsupported syntax, expected a string literal."
    );
}

#[test]
fn is_numeric_literal_should_return_true_if_the_expression_is_a_number_literal() {
    let host = TypeScriptAstHost::new();
    assert!(host.is_numeric_literal(ts_expr("42")));
}

#[test]
fn is_numeric_literal_should_return_false_if_the_expression_is_not_a_number_literal() {
    let host = TypeScriptAstHost::new();
    assert!(!host.is_string_literal(ts_expr("true")));
    assert!(!host.is_numeric_literal(ts_expr("true")));
    assert!(!host.is_numeric_literal(ts_expr("\"moo\"")));
    assert!(!host.is_numeric_literal(ts_expr("'moo'")));
    assert!(!host.is_numeric_literal(ts_expr("someIdentifier")));
    assert!(!host.is_numeric_literal(ts_rhs("x = {}")));
    assert!(!host.is_numeric_literal(ts_expr("[]")));
    assert!(!host.is_numeric_literal(ts_expr("null")));
    assert!(!host.is_numeric_literal(ts_expr("'a' + 'b'")));
    assert!(!host.is_numeric_literal(ts_expr("`moo`")));
}

#[test]
fn parse_numeric_literal_should_extract_the_number_value() {
    let host = TypeScriptAstHost::new();
    assert!(
        (host.parse_numeric_literal(ts_expr("42")).unwrap() - 42.0).abs() < f64::EPSILON
    );
}

#[test]
fn parse_numeric_literal_should_error_if_the_value_is_not_a_numeric_literal() {
    let host = TypeScriptAstHost::new();
    assert_eq!(
        host.parse_numeric_literal(ts_expr("\"moo\""))
            .unwrap_err()
            .message,
        "Unsupported syntax, expected a numeric literal."
    );
}

#[test]
fn is_boolean_literal_should_return_true_if_the_expression_is_a_boolean_literal() {
    let host = TypeScriptAstHost::new();
    assert!(host.is_boolean_literal(ts_expr("true")));
    assert!(host.is_boolean_literal(ts_expr("false")));
}

#[test]
fn is_boolean_literal_should_return_true_if_the_expression_is_a_minified_boolean_literal() {
    let host = TypeScriptAstHost::new();
    assert!(host.is_boolean_literal(ts_expr("!0")));
    assert!(host.is_boolean_literal(ts_expr("!1")));
}

#[test]
fn is_boolean_literal_should_return_false_if_the_expression_is_not_a_boolean_literal() {
    let host = TypeScriptAstHost::new();
    assert!(!host.is_boolean_literal(ts_expr("\"moo\"")));
    assert!(!host.is_boolean_literal(ts_expr("'moo'")));
    assert!(!host.is_boolean_literal(ts_expr("someIdentifier")));
    assert!(!host.is_boolean_literal(ts_expr("42")));
    assert!(!host.is_boolean_literal(ts_rhs("x = {}")));
    assert!(!host.is_boolean_literal(ts_expr("[]")));
    assert!(!host.is_boolean_literal(ts_expr("null")));
    assert!(!host.is_boolean_literal(ts_expr("'a' + 'b'")));
    assert!(!host.is_boolean_literal(ts_expr("`moo`")));
    assert!(!host.is_boolean_literal(ts_expr("!2")));
    assert!(!host.is_boolean_literal(ts_expr("~1")));
}

#[test]
fn parse_boolean_literal_should_extract_the_boolean_value() {
    let host = TypeScriptAstHost::new();
    assert!(host.parse_boolean_literal(ts_expr("true")).unwrap());
    assert!(!host.parse_boolean_literal(ts_expr("false")).unwrap());
}

#[test]
fn parse_boolean_literal_should_extract_a_minified_boolean_value() {
    let host = TypeScriptAstHost::new();
    assert!(host.parse_boolean_literal(ts_expr("!0")).unwrap());
    assert!(!host.parse_boolean_literal(ts_expr("!1")).unwrap());
}

#[test]
fn parse_boolean_literal_should_error_if_the_value_is_not_a_boolean_literal() {
    let host = TypeScriptAstHost::new();
    assert_eq!(
        host.parse_boolean_literal(ts_expr("\"moo\""))
            .unwrap_err()
            .message,
        "Unsupported syntax, expected a boolean literal."
    );
}

#[test]
fn is_array_literal_should_return_true_if_the_expression_is_an_array_literal() {
    let host = TypeScriptAstHost::new();
    assert!(host.is_array_literal(ts_expr("[]")));
    assert!(host.is_array_literal(ts_expr("[1, 2, 3]")));
    assert!(host.is_array_literal(ts_expr("[[], []]")));
}

#[test]
fn is_array_literal_should_return_false_if_the_expression_is_not_an_array_literal() {
    let host = TypeScriptAstHost::new();
    assert!(!host.is_array_literal(ts_expr("\"moo\"")));
    assert!(!host.is_array_literal(ts_expr("'moo'")));
    assert!(!host.is_array_literal(ts_expr("someIdentifier")));
    assert!(!host.is_array_literal(ts_expr("42")));
    assert!(!host.is_array_literal(ts_rhs("x = {}")));
    assert!(!host.is_array_literal(ts_expr("null")));
    assert!(!host.is_array_literal(ts_expr("'a' + 'b'")));
    assert!(!host.is_array_literal(ts_expr("`moo`")));
}

#[test]
fn parse_array_literal_should_extract_the_expressions_in_the_array() {
    let host = TypeScriptAstHost::new();
    assert!(host.parse_array_literal(ts_expr("[]")).unwrap().is_empty());
    let elems = host.parse_array_literal(ts_expr("['moo']")).unwrap();
    assert_eq!(elems.len(), 1);
    assert_eq!(elems[0].kind(), Kind::StringLiteral);
    assert_eq!(elems[0].text(), "moo");
}

#[test]
fn parse_array_literal_should_error_if_there_is_an_empty_item() {
    let host = TypeScriptAstHost::new();
    assert_eq!(
        host.parse_array_literal(ts_expr("[,]"))
            .unwrap_err()
            .message,
        "Unsupported syntax, expected element in array not to be empty."
    );
}

#[test]
fn parse_array_literal_should_error_if_there_is_a_spread_element() {
    let host = TypeScriptAstHost::new();
    assert_eq!(
        host.parse_array_literal(ts_expr("[...[0,1]]"))
            .unwrap_err()
            .message,
        "Unsupported syntax, expected element in array not to use spread syntax."
    );
}

#[test]
fn is_object_literal_should_return_true_if_the_expression_is_an_object_literal() {
    let host = TypeScriptAstHost::new();
    assert!(host.is_object_literal(ts_rhs("x = {}")));
    assert!(host.is_object_literal(ts_rhs("x = { foo: 'bar' }")));
}

#[test]
fn is_object_literal_should_return_false_if_the_expression_is_not_an_object_literal() {
    let host = TypeScriptAstHost::new();
    assert!(!host.is_object_literal(ts_rhs("x = \"moo\"")));
    assert!(!host.is_object_literal(ts_rhs("x = 'moo'")));
    assert!(!host.is_object_literal(ts_rhs("x = someIdentifier")));
    assert!(!host.is_object_literal(ts_rhs("x = 42")));
    assert!(!host.is_object_literal(ts_rhs("x = []")));
    assert!(!host.is_object_literal(ts_rhs("x = null")));
    assert!(!host.is_object_literal(ts_rhs("x = 'a' + 'b'")));
    assert!(!host.is_object_literal(ts_rhs("x = `moo`")));
}

#[test]
fn parse_object_literal_should_extract_the_properties_from_the_object() {
    let host = TypeScriptAstHost::new();
    assert!(host.parse_object_literal(ts_rhs("x = {}")).unwrap().is_empty());
    let props = host
        .parse_object_literal(ts_rhs("x = {a: 'moo'}"))
        .unwrap();
    assert_eq!(props.len(), 1);
    assert_eq!(props["a"].kind(), Kind::StringLiteral);
    assert_eq!(props["a"].text(), "moo");
}

#[test]
fn parse_object_literal_should_error_if_there_is_a_method() {
    let host = TypeScriptAstHost::new();
    assert_eq!(
        host.parse_object_literal(ts_rhs("x = { foo() {} }"))
            .unwrap_err()
            .message,
        "Unsupported syntax, expected a property assignment."
    );
}

#[test]
fn parse_object_literal_should_error_if_there_is_a_spread_element() {
    let host = TypeScriptAstHost::new();
    assert_eq!(
        host.parse_object_literal(ts_rhs("x = {...{ a: 'moo' }}"))
            .unwrap_err()
            .message,
        "Unsupported syntax, expected a property assignment."
    );
}

#[test]
fn is_function_expression_should_return_true_if_the_expression_is_a_function() {
    let host = TypeScriptAstHost::new();
    assert!(host.is_function_expression(ts_rhs("x = function() {}")));
    assert!(host.is_function_expression(ts_rhs("x = function foo() {}")));
    assert!(host.is_function_expression(ts_rhs("x = () => {}")));
    assert!(host.is_function_expression(ts_rhs("x = () => true")));
}

#[test]
fn is_function_expression_should_return_false_if_the_expression_is_not_a_function() {
    let host = TypeScriptAstHost::new();
    assert!(!host.is_function_expression(ts_expr("[]")));
    assert!(!host.is_function_expression(ts_expr("\"moo\"")));
    assert!(!host.is_function_expression(ts_expr("'moo'")));
    assert!(!host.is_function_expression(ts_expr("someIdentifier")));
    assert!(!host.is_function_expression(ts_expr("42")));
    assert!(!host.is_function_expression(ts_rhs("x = {}")));
    assert!(!host.is_function_expression(ts_expr("null")));
    assert!(!host.is_function_expression(ts_expr("'a' + 'b'")));
    assert!(!host.is_function_expression(ts_expr("`moo`")));
}

#[test]
fn parse_return_value_should_extract_the_return_value_of_a_function() {
    let host = TypeScriptAstHost::new();
    let r = host
        .parse_return_value(ts_rhs("x = function() { return 'moo'; }"))
        .unwrap();
    assert_eq!(r.kind(), Kind::StringLiteral);
    assert_eq!(r.text(), "moo");
}

#[test]
fn parse_return_value_should_extract_the_value_of_a_simple_arrow_function() {
    let host = TypeScriptAstHost::new();
    let r = host.parse_return_value(ts_rhs("x = () => 'moo'")).unwrap();
    assert_eq!(r.kind(), Kind::StringLiteral);
    assert_eq!(r.text(), "moo");
}

#[test]
fn parse_return_value_should_extract_the_return_value_of_an_arrow_function() {
    let host = TypeScriptAstHost::new();
    let r = host
        .parse_return_value(ts_rhs("x = () => { return 'moo' }"))
        .unwrap();
    assert_eq!(r.kind(), Kind::StringLiteral);
    assert_eq!(r.text(), "moo");
}

#[test]
fn parse_return_value_should_error_if_the_body_has_0_statements() {
    let host = TypeScriptAstHost::new();
    for code in ["x = function () { }", "x = () => { }"] {
        assert_eq!(
            host.parse_return_value(ts_rhs(code)).unwrap_err().message,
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
            host.parse_return_value(ts_rhs(code)).unwrap_err().message,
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
            host.parse_return_value(ts_rhs(code)).unwrap_err().message,
            "Unsupported syntax, expected a function body with a single return statement."
        );
    }
}

#[test]
fn parse_parameters_should_return_the_parameters_as_an_array_of_expressions() {
    let host = TypeScriptAstHost::new();
    for code in ["x = function (a, b) {}", "x = (a, b) => {}"] {
        let params = host.parse_parameters(ts_rhs(code)).unwrap();
        assert_eq!(params.len(), 2);
        assert_eq!(params[0].kind(), Kind::Identifier);
        assert_eq!(params[0].text(), "a");
        assert_eq!(params[1].kind(), Kind::Identifier);
        assert_eq!(params[1].text(), "b");
    }
}

#[test]
fn parse_parameters_should_error_if_the_node_is_not_a_function_declaration_or_arrow_function() {
    let host = TypeScriptAstHost::new();
    assert_eq!(
        host.parse_parameters(ts_expr("[]")).unwrap_err().message,
        "Unsupported syntax, expected a function."
    );
}

#[test]
fn parse_parameters_should_error_if_a_parameter_uses_spread_syntax() {
    let host = TypeScriptAstHost::new();
    assert_eq!(
        host.parse_parameters(ts_rhs("x = function(a, ...other) {}"))
            .unwrap_err()
            .message,
        "Unsupported syntax, expected an identifier."
    );
}

#[test]
fn is_call_expression_should_return_true_if_the_expression_is_a_call_expression() {
    let host = TypeScriptAstHost::new();
    assert!(host.is_call_expression(ts_expr("foo()")));
    assert!(host.is_call_expression(ts_expr("foo.bar()")));
    assert!(host.is_call_expression(ts_expr("(foo)(1)")));
}

#[test]
fn is_call_expression_should_return_false_if_the_expression_is_not_a_call_expression() {
    let host = TypeScriptAstHost::new();
    assert!(!host.is_call_expression(ts_expr("[]")));
    assert!(!host.is_call_expression(ts_expr("\"moo\"")));
    assert!(!host.is_call_expression(ts_expr("'moo'")));
    assert!(!host.is_call_expression(ts_expr("someIdentifier")));
    assert!(!host.is_call_expression(ts_expr("42")));
    assert!(!host.is_call_expression(ts_rhs("x = {}")));
    assert!(!host.is_call_expression(ts_expr("null")));
    assert!(!host.is_call_expression(ts_expr("'a' + 'b'")));
    assert!(!host.is_call_expression(ts_expr("`moo`")));
}

#[test]
fn parse_callee_should_return_the_callee_expression() {
    let host = TypeScriptAstHost::new();
    let foo = host.parse_callee(ts_expr("foo()")).unwrap();
    assert_eq!(foo.kind(), Kind::Identifier);
    assert_eq!(foo.text(), "foo");

    let bar = host.parse_callee(ts_expr("foo.bar()")).unwrap();
    assert_eq!(bar.kind(), Kind::PropertyAccessExpression);
}

#[test]
fn parse_callee_should_error_if_the_node_is_not_a_call_expression() {
    let host = TypeScriptAstHost::new();
    assert_eq!(
        host.parse_callee(ts_expr("[]")).unwrap_err().message,
        "Unsupported syntax, expected a call expression."
    );
}

#[test]
fn parse_arguments_should_return_the_arguments_as_an_array_of_expressions() {
    let host = TypeScriptAstHost::new();
    let args = host.parse_arguments(ts_expr("foo(12, [])")).unwrap();
    assert_eq!(args.len(), 2);
    assert_eq!(args[0].kind(), Kind::NumericLiteral);
    assert_eq!(args[0].text(), "12");
    assert_eq!(args[1].kind(), Kind::ArrayLiteralExpression);
    assert!(host.parse_arguments(ts_expr("foo.bar()")).unwrap().is_empty());
}

#[test]
fn parse_arguments_should_error_if_the_node_is_not_a_call_expression() {
    let host = TypeScriptAstHost::new();
    assert_eq!(
        host.parse_arguments(ts_expr("[]")).unwrap_err().message,
        "Unsupported syntax, expected a call expression."
    );
}

#[test]
fn parse_arguments_should_error_if_an_argument_uses_spread_syntax() {
    let host = TypeScriptAstHost::new();
    assert_eq!(
        host.parse_arguments(ts_expr("foo(1, ...[])"))
            .unwrap_err()
            .message,
        "Unsupported syntax, expected argument not to use spread syntax."
    );
}

#[test]
fn get_range_should_extract_the_range_from_the_expression() {
    let host = TypeScriptAstHost::new();
    let moo = ts_rhs("// preamble\nx = 'moo';");
    assert_eq!(
        host.get_range(moo).unwrap(),
        Range {
            start_line: 1,
            start_col: 4,
            start_pos: 16,
            end_pos: 21,
        }
    );
}

#[test]
fn get_range_should_error_if_the_nodes_do_not_have_attached_parents() {
    let host = TypeScriptAstHost::new();
    let mut factory = TypeScriptAstFactory::new(false);
    let moo = factory.create_literal(&LiteralValue::String("moo".to_owned()));
    assert_eq!(
        host.get_range(moo).unwrap_err().message,
        "Unable to read range for node - it is missing parent information."
    );
}
