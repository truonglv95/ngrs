//! 1:1 port of `_submodules/angular/packages/compiler-cli/linker/test/ast/ast_value_spec.ts`
//! (all 57 `it(...)` specs).

use indexmap::IndexMap;
use ngrs_compiler::output::output_ast::{Expression, LiteralValue};
use ngrs_ngtsc::linker::{AstObject, AstValue, Range, TypeScriptAstHost};
use ngrs_ngtsc::translator::{
    AstFactory, ObjectLiteralAssignment, ObjectLiteralProperty, Parameter, TypeScriptAstFactory,
};
use pretty_assertions::assert_eq;
use tsrs_ast::Node;
use tsrs_core::P;

use crate::helpers::{generate, parse_ts};

struct Fixture {
    host: TypeScriptAstHost,
    factory: TypeScriptAstFactory,
    lit_42: P<Node>,
    nested_obj: P<Node>,
    nested_array: P<Node>,
    root_node: P<Node>,
}

impl Fixture {
    fn new() -> Self {
        let host = TypeScriptAstHost::new();
        let mut factory = TypeScriptAstFactory::new(false);

        let nested_x = factory.create_literal(&LiteralValue::Int(42));
        let nested_y = factory.create_literal(&LiteralValue::String("X".to_owned()));
        let nested_obj = factory.create_object_literal(vec![
            ObjectLiteralProperty::Property(ObjectLiteralAssignment {
                property_name: "x".to_owned(),
                quoted: false,
                value: nested_x,
                leading_comments: Vec::new(),
            }),
            ObjectLiteralProperty::Property(ObjectLiteralAssignment {
                property_name: "y".to_owned(),
                quoted: false,
                value: nested_y,
                leading_comments: Vec::new(),
            }),
        ]);

        let arr_1 = factory.create_literal(&LiteralValue::Int(1));
        let arr_2 = factory.create_literal(&LiteralValue::Int(2));
        let nested_array = factory.create_array_literal(vec![arr_1, arr_2]);

        let lit_42 = factory.create_literal(&LiteralValue::Int(42));
        let lit_x = factory.create_literal(&LiteralValue::String("X".to_owned()));
        let lit_true = factory.create_literal(&LiteralValue::Bool(true));

        let root_node = factory.create_object_literal(vec![
            ObjectLiteralProperty::Property(ObjectLiteralAssignment {
                property_name: "a".to_owned(),
                quoted: false,
                value: lit_42,
                leading_comments: Vec::new(),
            }),
            ObjectLiteralProperty::Property(ObjectLiteralAssignment {
                property_name: "b".to_owned(),
                quoted: false,
                value: lit_x,
                leading_comments: Vec::new(),
            }),
            ObjectLiteralProperty::Property(ObjectLiteralAssignment {
                property_name: "c".to_owned(),
                quoted: false,
                value: lit_true,
                leading_comments: Vec::new(),
            }),
            ObjectLiteralProperty::Property(ObjectLiteralAssignment {
                property_name: "d".to_owned(),
                quoted: false,
                value: nested_obj,
                leading_comments: Vec::new(),
            }),
            ObjectLiteralProperty::Property(ObjectLiteralAssignment {
                property_name: "e".to_owned(),
                quoted: false,
                value: nested_array,
                leading_comments: Vec::new(),
            }),
        ]);

        Self {
            host,
            factory,
            lit_42,
            nested_obj,
            nested_array,
            root_node,
        }
    }

    fn obj(&self) -> AstObject<'_, P<Node>> {
        AstObject::parse(self.root_node, &self.host).unwrap()
    }
}

// ============================================================================
// AstObject (19 specs)
// ============================================================================

#[test]
fn ast_object_has_should_return_true_if_the_property_exists_on_the_object() {
    let f = Fixture::new();
    let obj = f.obj();
    assert!(obj.has("a"));
    assert!(obj.has("b"));
    assert!(!obj.has("missing"));
    assert!(!obj.has("x"));
}

#[test]
fn ast_object_get_number_should_return_the_number_value_of_the_property() {
    let f = Fixture::new();
    assert!((f.obj().get_number("a").unwrap() - 42.0).abs() < f64::EPSILON);
}

#[test]
fn ast_object_get_number_should_throw_an_error_if_the_property_is_not_a_number() {
    let f = Fixture::new();
    assert_eq!(
        f.obj().get_number("b").unwrap_err().message,
        "Unsupported syntax, expected a numeric literal."
    );
}

#[test]
fn ast_object_get_string_should_return_the_string_value_of_the_property() {
    let f = Fixture::new();
    assert_eq!(f.obj().get_string("b").unwrap(), "X");
}

#[test]
fn ast_object_get_string_should_throw_an_error_if_the_property_is_not_a_string() {
    let f = Fixture::new();
    assert_eq!(
        f.obj().get_string("a").unwrap_err().message,
        "Unsupported syntax, expected a string literal."
    );
}

#[test]
fn ast_object_get_boolean_should_return_the_boolean_value_of_the_property() {
    let f = Fixture::new();
    assert!(f.obj().get_boolean("c").unwrap());
}

#[test]
fn ast_object_get_boolean_should_throw_an_error_if_the_property_is_not_a_boolean() {
    let f = Fixture::new();
    assert_eq!(
        f.obj().get_boolean("b").unwrap_err().message,
        "Unsupported syntax, expected a boolean literal."
    );
}

#[test]
fn ast_object_get_object_should_return_an_ast_object_instance_parsed_from_the_value_of_the_property()
{
    let f = Fixture::new();
    assert_eq!(
        f.obj().get_object("d").unwrap(),
        AstObject::parse(f.nested_obj, &f.host).unwrap()
    );
}

#[test]
fn ast_object_get_object_should_throw_an_error_if_the_property_is_not_an_object_expression() {
    let f = Fixture::new();
    assert_eq!(
        f.obj().get_object("b").unwrap_err().message,
        "Unsupported syntax, expected an object literal."
    );
}

#[test]
fn ast_object_get_array_should_return_an_array_of_ast_value_instances_parsed_from_the_value_of_the_property()
 {
    let mut f = Fixture::new();
    let e1 = generate(f.factory.create_literal(&LiteralValue::Int(1)));
    let e2 = generate(f.factory.create_literal(&LiteralValue::Int(2)));
    let arr = f.obj().get_array("e").unwrap();
    let got: Vec<String> = arr.iter().map(|v| generate(v.expression)).collect();
    assert_eq!(got, vec![e1, e2]);
}

#[test]
fn ast_object_get_array_should_throw_an_error_if_the_property_is_not_an_array_of_expressions() {
    let f = Fixture::new();
    assert_eq!(
        f.obj().get_array("b").unwrap_err().message,
        "Unsupported syntax, expected an array literal."
    );
}

#[test]
fn ast_object_get_opaque_should_return_the_expression_value_of_the_property_wrapped_in_a_wrapped_node_expr()
 {
    let f = Fixture::new();
    let obj = f.obj();
    assert!(matches!(obj.get_opaque("d").unwrap(), Expression::WrappedNode(_)));
    assert_eq!(
        format!("{:?}", obj.get_wrapped_node("d").unwrap().node),
        format!("{:?}", obj.get_node("d").unwrap())
    );
}

#[test]
fn ast_object_get_opaque_should_throw_an_error_if_the_property_does_not_exist() {
    let f = Fixture::new();
    let obj = f.obj();
    assert_eq!(
        obj.get_opaque("missing").unwrap_err().message,
        "Expected property 'missing' to be present."
    );
    assert_eq!(
        obj.get_opaque("x").unwrap_err().message,
        "Expected property 'x' to be present."
    );
}

#[test]
fn ast_object_get_node_should_return_the_original_expression_value_of_the_property() {
    let f = Fixture::new();
    assert_eq!(f.obj().get_node("a").unwrap(), f.lit_42);
}

#[test]
fn ast_object_get_node_should_throw_an_error_if_the_property_does_not_exist() {
    let f = Fixture::new();
    let obj = f.obj();
    assert_eq!(
        obj.get_node("missing").unwrap_err().message,
        "Expected property 'missing' to be present."
    );
    assert_eq!(
        obj.get_node("x").unwrap_err().message,
        "Expected property 'x' to be present."
    );
}

#[test]
fn ast_object_get_value_should_return_the_expression_value_of_the_property_wrapped_in_an_ast_value()
{
    let f = Fixture::new();
    let val = f.obj().get_value("a").unwrap();
    assert!((val.get_number().unwrap() - 42.0).abs() < f64::EPSILON);
}

#[test]
fn ast_object_get_value_should_throw_an_error_if_the_property_does_not_exist() {
    let f = Fixture::new();
    let obj = f.obj();
    assert_eq!(
        obj.get_value("missing").unwrap_err().message,
        "Expected property 'missing' to be present."
    );
    assert_eq!(
        obj.get_value("x").unwrap_err().message,
        "Expected property 'x' to be present."
    );
}

#[test]
fn ast_object_to_literal_should_convert_the_ast_object_to_a_raw_object_with_each_property_mapped() {
    let f = Fixture::new();
    let obj = f.obj();
    let mapped = obj
        .to_literal(|value, _key| Ok(format!("{:?}", value.get_opaque())))
        .unwrap();
    let expected = IndexMap::from([
        ("a".to_owned(), format!("{:?}", obj.get_opaque("a").unwrap())),
        ("b".to_owned(), format!("{:?}", obj.get_opaque("b").unwrap())),
        ("c".to_owned(), format!("{:?}", obj.get_opaque("c").unwrap())),
        ("d".to_owned(), format!("{:?}", obj.get_opaque("d").unwrap())),
        ("e".to_owned(), format!("{:?}", obj.get_opaque("e").unwrap())),
    ]);
    assert_eq!(mapped, expected);
}

#[test]
fn ast_object_to_map_should_convert_the_ast_object_to_a_map_with_each_property_mapped() {
    let f = Fixture::new();
    let obj = f.obj();
    let mapped = obj
        .to_map(|value| Ok(format!("{:?}", value.get_opaque())))
        .unwrap();
    let expected = IndexMap::from([
        ("a".to_owned(), format!("{:?}", obj.get_opaque("a").unwrap())),
        ("b".to_owned(), format!("{:?}", obj.get_opaque("b").unwrap())),
        ("c".to_owned(), format!("{:?}", obj.get_opaque("c").unwrap())),
        ("d".to_owned(), format!("{:?}", obj.get_opaque("d").unwrap())),
        ("e".to_owned(), format!("{:?}", obj.get_opaque("e").unwrap())),
    ]);
    assert_eq!(mapped, expected);
}

// ============================================================================
// AstValue (38 specs)
// ============================================================================

#[test]
fn ast_value_get_symbol_name_should_return_the_name_of_an_identifier() {
    let f = Fixture::new();
    let mut factory = TypeScriptAstFactory::new(false);
    let id = factory.create_identifier("Foo");
    assert_eq!(
        AstValue::new(id, &f.host).get_symbol_name().as_deref(),
        Some("Foo")
    );
}

#[test]
fn ast_value_get_symbol_name_should_return_the_name_of_a_property_access() {
    let f = Fixture::new();
    let mut factory = TypeScriptAstFactory::new(false);
    let foo = factory.create_identifier("Foo");
    let pa = factory.create_property_access(foo, "Bar");
    assert_eq!(
        AstValue::new(pa, &f.host).get_symbol_name().as_deref(),
        Some("Bar")
    );
}

#[test]
fn ast_value_get_symbol_name_should_return_null_if_no_symbol_name_is_available() {
    let f = Fixture::new();
    let mut factory = TypeScriptAstFactory::new(false);
    let lit = factory.create_literal(&LiteralValue::String("a".to_owned()));
    assert_eq!(AstValue::new(lit, &f.host).get_symbol_name(), None);
}

#[test]
fn ast_value_is_number_should_return_true_if_the_value_is_a_number() {
    let f = Fixture::new();
    let mut factory = TypeScriptAstFactory::new(false);
    let n = factory.create_literal(&LiteralValue::Int(42));
    assert!(AstValue::new(n, &f.host).is_number());
}

#[test]
fn ast_value_is_number_should_return_false_if_the_value_is_not_a_number() {
    let f = Fixture::new();
    let mut factory = TypeScriptAstFactory::new(false);
    let s = factory.create_literal(&LiteralValue::String("a".to_owned()));
    assert!(!AstValue::new(s, &f.host).is_number());
}

#[test]
fn ast_value_get_number_should_return_the_number_value_of_the_ast_value() {
    let f = Fixture::new();
    let mut factory = TypeScriptAstFactory::new(false);
    let n = factory.create_literal(&LiteralValue::Int(42));
    assert!((AstValue::new(n, &f.host).get_number().unwrap() - 42.0).abs() < f64::EPSILON);
}

#[test]
fn ast_value_get_number_should_throw_an_error_if_the_property_is_not_a_number() {
    let f = Fixture::new();
    let mut factory = TypeScriptAstFactory::new(false);
    let s = factory.create_literal(&LiteralValue::String("a".to_owned()));
    assert_eq!(
        AstValue::new(s, &f.host).get_number().unwrap_err().message,
        "Unsupported syntax, expected a numeric literal."
    );
}

#[test]
fn ast_value_is_string_should_return_true_if_the_value_is_a_string() {
    let f = Fixture::new();
    let mut factory = TypeScriptAstFactory::new(false);
    let s = factory.create_literal(&LiteralValue::String("a".to_owned()));
    assert!(AstValue::new(s, &f.host).is_string());
}

#[test]
fn ast_value_is_string_should_return_false_if_the_value_is_not_a_string() {
    let f = Fixture::new();
    let mut factory = TypeScriptAstFactory::new(false);
    let n = factory.create_literal(&LiteralValue::Int(42));
    assert!(!AstValue::new(n, &f.host).is_string());
}

#[test]
fn ast_value_get_string_should_return_the_string_value_of_the_ast_value() {
    let f = Fixture::new();
    let mut factory = TypeScriptAstFactory::new(false);
    let s = factory.create_literal(&LiteralValue::String("X".to_owned()));
    assert_eq!(AstValue::new(s, &f.host).get_string().unwrap(), "X");
}

#[test]
fn ast_value_get_string_should_throw_an_error_if_the_property_is_not_a_string() {
    let f = Fixture::new();
    let mut factory = TypeScriptAstFactory::new(false);
    let n = factory.create_literal(&LiteralValue::Int(42));
    assert_eq!(
        AstValue::new(n, &f.host).get_string().unwrap_err().message,
        "Unsupported syntax, expected a string literal."
    );
}

#[test]
fn ast_value_is_boolean_should_return_true_if_the_value_is_a_boolean() {
    let f = Fixture::new();
    let mut factory = TypeScriptAstFactory::new(false);
    let b = factory.create_literal(&LiteralValue::Bool(true));
    assert!(AstValue::new(b, &f.host).is_boolean());
}

#[test]
fn ast_value_is_boolean_should_return_false_if_the_value_is_not_a_boolean() {
    let f = Fixture::new();
    let mut factory = TypeScriptAstFactory::new(false);
    let n = factory.create_literal(&LiteralValue::Int(42));
    assert!(!AstValue::new(n, &f.host).is_boolean());
}

#[test]
fn ast_value_get_boolean_should_return_the_boolean_value_of_the_ast_value() {
    let f = Fixture::new();
    let mut factory = TypeScriptAstFactory::new(false);
    let b = factory.create_literal(&LiteralValue::Bool(true));
    assert!(AstValue::new(b, &f.host).get_boolean().unwrap());
}

#[test]
fn ast_value_get_boolean_should_throw_an_error_if_the_property_is_not_a_boolean() {
    let f = Fixture::new();
    let mut factory = TypeScriptAstFactory::new(false);
    let n = factory.create_literal(&LiteralValue::Int(42));
    assert_eq!(
        AstValue::new(n, &f.host).get_boolean().unwrap_err().message,
        "Unsupported syntax, expected a boolean literal."
    );
}

#[test]
fn ast_value_is_object_should_return_true_if_the_value_is_an_object_literal() {
    let f = Fixture::new();
    assert!(AstValue::new(f.nested_obj, &f.host).is_object());
}

#[test]
fn ast_value_is_object_should_return_false_if_the_value_is_not_an_object_literal() {
    let f = Fixture::new();
    let mut factory = TypeScriptAstFactory::new(false);
    let n = factory.create_literal(&LiteralValue::Int(42));
    assert!(!AstValue::new(n, &f.host).is_object());
}

#[test]
fn ast_value_get_object_should_return_the_ast_object_value_of_the_ast_value() {
    let f = Fixture::new();
    assert_eq!(
        AstValue::new(f.nested_obj, &f.host).get_object().unwrap(),
        AstObject::parse(f.nested_obj, &f.host).unwrap()
    );
}

#[test]
fn ast_value_get_object_should_throw_an_error_if_the_property_is_not_an_object_literal() {
    let f = Fixture::new();
    let mut factory = TypeScriptAstFactory::new(false);
    let n = factory.create_literal(&LiteralValue::Int(42));
    assert_eq!(
        AstValue::new(n, &f.host).get_object().unwrap_err().message,
        "Unsupported syntax, expected an object literal."
    );
}

#[test]
fn ast_value_is_array_should_return_true_if_the_value_is_an_array_literal() {
    let f = Fixture::new();
    assert!(AstValue::new(f.nested_array, &f.host).is_array());
}

#[test]
fn ast_value_is_array_should_return_false_if_the_value_is_not_an_array_literal() {
    let f = Fixture::new();
    let mut factory = TypeScriptAstFactory::new(false);
    let n = factory.create_literal(&LiteralValue::Int(42));
    assert!(!AstValue::new(n, &f.host).is_array());
}

#[test]
fn ast_value_get_array_should_return_an_array_of_ast_value_objects_from_the_ast_value() {
    let f = Fixture::new();
    let parsed = AstValue::new(f.nested_array, &f.host).get_array().unwrap();
    let texts: Vec<String> = parsed.iter().map(|v| generate(v.expression)).collect();
    assert_eq!(texts, vec!["1", "2"]);
}

#[test]
fn ast_value_get_array_should_throw_an_error_if_the_property_is_not_an_array() {
    let f = Fixture::new();
    let mut factory = TypeScriptAstFactory::new(false);
    let n = factory.create_literal(&LiteralValue::Int(42));
    assert_eq!(
        AstValue::new(n, &f.host).get_array().unwrap_err().message,
        "Unsupported syntax, expected an array literal."
    );
}

#[test]
fn ast_value_is_function_should_return_true_if_the_value_is_a_function_expression() {
    let f = Fixture::new();
    let mut factory = TypeScriptAstFactory::new(false);
    let ret = factory.create_literal(&LiteralValue::Int(42));
    let ret_stmt = factory.create_return_statement(Some(ret));
    let blk = factory.create_block(vec![ret_stmt]);
    let fn_expr = factory.create_function_expression(Some("foo"), Vec::new(), blk, None);
    assert!(AstValue::new(fn_expr, &f.host).is_function());
}

#[test]
fn ast_value_is_function_should_return_false_if_the_value_is_not_a_function_expression() {
    let f = Fixture::new();
    let mut factory = TypeScriptAstFactory::new(false);
    let n = factory.create_literal(&LiteralValue::Int(42));
    assert!(!AstValue::new(n, &f.host).is_function());
}

#[test]
fn ast_value_get_function_return_value_should_return_the_return_value_of_the_function_expression() {
    let f = Fixture::new();
    let mut factory = TypeScriptAstFactory::new(false);
    let ret = factory.create_literal(&LiteralValue::Int(42));
    let ret_stmt = factory.create_return_statement(Some(ret));
    let blk = factory.create_block(vec![ret_stmt]);
    let fn_expr = factory.create_function_expression(Some("foo"), Vec::new(), blk, None);
    assert_eq!(
        AstValue::new(fn_expr, &f.host)
            .get_function_return_value()
            .unwrap(),
        AstValue::new(ret, &f.host)
    );
}

#[test]
fn ast_value_get_function_return_value_should_throw_an_error_if_not_a_function_expression() {
    let f = Fixture::new();
    let mut factory = TypeScriptAstFactory::new(false);
    let n = factory.create_literal(&LiteralValue::Int(42));
    assert_eq!(
        AstValue::new(n, &f.host)
            .get_function_return_value()
            .unwrap_err()
            .message,
        "Unsupported syntax, expected a function."
    );
}

#[test]
fn ast_value_get_function_return_value_should_throw_an_error_if_function_has_no_return_value() {
    let f = Fixture::new();
    let mut factory = TypeScriptAstFactory::new(false);
    let noop = factory.create_literal(&LiteralValue::String("do nothing".to_owned()));
    let stmt = factory.create_expression_statement(noop);
    let blk = factory.create_block(vec![stmt]);
    let fn_expr = factory.create_function_expression(Some("foo"), Vec::new(), blk, None);
    assert_eq!(
        AstValue::new(fn_expr, &f.host)
            .get_function_return_value()
            .unwrap_err()
            .message,
        "Unsupported syntax, expected a function body with a single return statement."
    );
}

#[test]
fn ast_value_get_function_parameters_should_return_the_parameters_of_a_function_expression() {
    let f = Fixture::new();
    let mut factory = TypeScriptAstFactory::new(false);
    let blk = factory.create_block(Vec::new());
    let fn_expr = factory.create_function_expression(
        Some("foo"),
        vec![Parameter::new("a", None), Parameter::new("b", None)],
        blk,
        None,
    );
    let params = AstValue::new(fn_expr, &f.host)
        .get_function_parameters()
        .unwrap();
    let names: Vec<Option<String>> = params.iter().map(AstValue::get_symbol_name).collect();
    assert_eq!(names, vec![Some("a".to_owned()), Some("b".to_owned())]);
}

#[test]
fn ast_value_get_function_parameters_should_throw_an_error_if_not_a_function_declaration() {
    let f = Fixture::new();
    let mut factory = TypeScriptAstFactory::new(false);
    let n = factory.create_literal(&LiteralValue::Int(42));
    assert_eq!(
        AstValue::new(n, &f.host)
            .get_function_parameters()
            .unwrap_err()
            .message,
        "Unsupported syntax, expected a function."
    );
}

#[test]
fn ast_value_is_call_expression_should_return_true_if_the_value_represents_a_call_expression() {
    let f = Fixture::new();
    let mut factory = TypeScriptAstFactory::new(false);
    let foo = factory.create_identifier("foo");
    let call = factory.create_call_expression(foo, Vec::new(), false);
    assert!(AstValue::new(call, &f.host).is_call_expression());
}

#[test]
fn ast_value_is_call_expression_should_return_false_if_the_value_does_not_represent_a_call_expression()
 {
    let f = Fixture::new();
    let mut factory = TypeScriptAstFactory::new(false);
    let foo = factory.create_identifier("foo");
    assert!(!AstValue::new(foo, &f.host).is_call_expression());
}

#[test]
fn ast_value_get_callee_should_return_the_callee_expression_as_a_value() {
    let f = Fixture::new();
    let mut factory = TypeScriptAstFactory::new(false);
    let foo = factory.create_identifier("foo");
    let call = factory.create_call_expression(foo, Vec::new(), false);
    assert_eq!(
        AstValue::new(call, &f.host).get_callee().unwrap(),
        AstValue::new(foo, &f.host)
    );
}

#[test]
fn ast_value_get_callee_should_throw_an_error_if_the_value_is_not_a_call_expression() {
    let f = Fixture::new();
    let mut factory = TypeScriptAstFactory::new(false);
    let n = factory.create_literal(&LiteralValue::Int(42));
    assert_eq!(
        AstValue::new(n, &f.host).get_callee().unwrap_err().message,
        "Unsupported syntax, expected a call expression."
    );
}

#[test]
fn ast_value_get_arguments_should_return_the_arguments_as_an_array_of_values() {
    let f = Fixture::new();
    let mut factory = TypeScriptAstFactory::new(false);
    let foo = factory.create_identifier("foo");
    let a1 = factory.create_literal(&LiteralValue::Int(1));
    let a2 = factory.create_literal(&LiteralValue::Int(2));
    let call = factory.create_call_expression(foo, vec![a1, a2], false);
    assert_eq!(
        AstValue::new(call, &f.host).get_arguments().unwrap(),
        vec![AstValue::new(a1, &f.host), AstValue::new(a2, &f.host)]
    );
}

#[test]
fn ast_value_get_arguments_should_throw_an_error_if_the_value_is_not_a_call_expression() {
    let f = Fixture::new();
    let mut factory = TypeScriptAstFactory::new(false);
    let n = factory.create_literal(&LiteralValue::Int(42));
    assert_eq!(
        AstValue::new(n, &f.host)
            .get_arguments()
            .unwrap_err()
            .message,
        "Unsupported syntax, expected a call expression."
    );
}

#[test]
fn ast_value_get_opaque_should_return_the_value_wrapped_in_a_wrapped_node_expr() {
    let f = Fixture::new();
    let mut factory = TypeScriptAstFactory::new(false);
    let n = factory.create_literal(&LiteralValue::Int(42));
    let val = AstValue::new(n, &f.host);
    assert!(matches!(val.get_opaque(), Expression::WrappedNode(_)));
    assert_eq!(
        format!("{:?}", val.get_wrapped_node().node),
        format!("{:?}", n)
    );
}

#[test]
fn ast_value_get_range_should_return_the_source_range_of_the_ast_node() {
    let f = Fixture::new();
    let sf = parse_ts("test.ts", "// preamble\nx = 'moo';");
    let stmt = sf.statements().nodes()[0];
    let moo_string = stmt
        .as_expression_statement()
        .expression()
        .as_binary_expression()
        .right
        .get();
    assert_eq!(
        AstValue::new(moo_string, &f.host).get_range().unwrap(),
        Range {
            start_line: 1,
            start_col: 4,
            start_pos: 16,
            end_pos: 21,
        }
    );
}
