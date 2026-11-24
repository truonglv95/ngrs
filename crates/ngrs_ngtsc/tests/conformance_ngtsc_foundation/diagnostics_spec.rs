//! 1:1 Conformance tests for `@angular/compiler-cli/src/ngtsc/partial_evaluator/test/diagnostics_spec.ts`.

use indexmap::IndexMap;
use ngrs_ngtsc::diagnostics::NgRelatedInformation;
use ngrs_ngtsc::file_system::{absolute_from, absolute_from_source_file};
use ngrs_ngtsc::imports::Reference;
use ngrs_ngtsc::partial_evaluator::{
    DynamicValue, EnumValue, PartialEvaluator, ResolvedModule, ResolvedValue,
    StringConcatBuiltinFn, describe_resolved_type, trace_dynamic_value,
};
use ngrs_ngtsc::reflection::TypeScriptReflectionHost;
use pretty_assertions::assert_eq;
use tsrs_ast::{NodeFactory, is_variable_declaration};

use crate::util::{get_declaration, make_program, setup_mock_fs};

fn get_source_code(diag: &NgRelatedInformation) -> String {
    let file = diag.file.expect("related diagnostic file");
    let start = diag.start as usize;
    let end = start + diag.length as usize;
    file.text()[start..end].to_owned()
}

fn trace_expression(code: &str, expr: &str) -> Vec<NgRelatedInformation> {
    let _fs = setup_mock_fs();
    let entry_contents = format!("{code}; const target$ = {expr};");
    let (program, _) = make_program(&[
        ("/entry.ts", &entry_contents),
        ("/lib.d.ts", "declare const document: any;"),
    ]);
    let decl = get_declaration(
        program,
        &absolute_from("/entry.ts"),
        "target$",
        is_variable_declaration,
    );
    let value_expr = decl.initializer().expect("target$ initializer");

    let reflection_host = TypeScriptReflectionHost::from_program(program);
    let evaluator = PartialEvaluator::new(&reflection_host, None);

    let value = evaluator.evaluate(value_expr);
    let dyn_val = value
        .into_dynamic()
        .expect("Expected expression to evaluate to DynamicValue");
    trace_dynamic_value(value_expr, &dyn_val)
}

// ============================================================================
// partial evaluator -> describeResolvedType()
// ============================================================================

#[test]
fn describe_resolved_type_should_describe_primitives() {
    assert_eq!(describe_resolved_type(&ResolvedValue::from(0.0)), "number");
    assert_eq!(
        describe_resolved_type(&ResolvedValue::from(true)),
        "boolean"
    );
    assert_eq!(
        describe_resolved_type(&ResolvedValue::from(false)),
        "boolean"
    );
    assert_eq!(describe_resolved_type(&ResolvedValue::Null), "null");
    assert_eq!(
        describe_resolved_type(&ResolvedValue::Undefined),
        "undefined"
    );
    assert_eq!(
        describe_resolved_type(&ResolvedValue::from("text")),
        "string"
    );
}

#[test]
fn describe_resolved_type_should_describe_objects_limited_to_a_single_level() {
    assert_eq!(
        describe_resolved_type(&ResolvedValue::Map(IndexMap::new())),
        "{}"
    );

    let mut ab_map = IndexMap::new();
    ab_map.insert("a".to_owned(), ResolvedValue::from(0.0));
    ab_map.insert("b".to_owned(), ResolvedValue::from(true));
    assert_eq!(
        describe_resolved_type(&ResolvedValue::Map(ab_map)),
        "{ a: number; b: boolean }"
    );

    let mut nested_obj_map = IndexMap::new();
    nested_obj_map.insert("a".to_owned(), ResolvedValue::Map(IndexMap::new()));
    assert_eq!(
        describe_resolved_type(&ResolvedValue::Map(nested_obj_map)),
        "{ a: object }"
    );

    let mut nested_arr_map = IndexMap::new();
    nested_arr_map.insert(
        "a".to_owned(),
        ResolvedValue::Array(vec![1.0.into(), 2.0.into(), 3.0.into()]),
    );
    assert_eq!(
        describe_resolved_type(&ResolvedValue::Map(nested_arr_map)),
        "{ a: Array }"
    );
}

#[test]
fn describe_resolved_type_should_describe_arrays_limited_to_a_single_level() {
    assert_eq!(
        describe_resolved_type(&ResolvedValue::Array(Vec::new())),
        "[]"
    );
    assert_eq!(
        describe_resolved_type(&ResolvedValue::Array(vec![
            1.0.into(),
            2.0.into(),
            3.0.into()
        ])),
        "[number, number, number]"
    );
    assert_eq!(
        describe_resolved_type(&ResolvedValue::Array(vec![
            ResolvedValue::Array(vec![1.0.into(), 2.0.into()]),
            ResolvedValue::Array(vec![3.0.into(), 4.0.into()]),
        ])),
        "[Array, Array]"
    );

    let mut inner_map = IndexMap::new();
    inner_map.insert("a".to_owned(), ResolvedValue::from(0.0));
    assert_eq!(
        describe_resolved_type(&ResolvedValue::Array(vec![ResolvedValue::Map(inner_map)])),
        "[object]"
    );
}

#[test]
fn describe_resolved_type_should_describe_references() {
    let factory = NodeFactory::default();
    let empty_params = factory.new_node_list(Vec::new());
    let named_fn = factory.new_function_declaration(
        None,
        None,
        Some(factory.new_identifier("test")),
        None,
        Some(empty_params),
        None,
        None,
        None,
    );
    assert_eq!(
        describe_resolved_type(&ResolvedValue::Reference(Reference::new(named_fn))),
        "test"
    );

    let anonymous_fn = factory.new_function_declaration(
        None,
        None,
        None,
        None,
        Some(factory.new_node_list(Vec::new())),
        None,
        None,
        None,
    );
    assert_eq!(
        describe_resolved_type(&ResolvedValue::Reference(Reference::new(anonymous_fn))),
        "(anonymous)"
    );
}

#[test]
fn describe_resolved_type_should_describe_enum_values() {
    let factory = NodeFactory::default();
    let member = factory.new_enum_member(
        factory.new_identifier("member"),
        Some(factory.new_numeric_literal("1", tsrs_ast::TokenFlags::None)),
    );
    let decl = factory.new_enum_declaration(
        None,
        factory.new_identifier("MyEnum"),
        factory.new_node_list(vec![member]),
    );
    let ref_ = Reference::new(decl);
    assert_eq!(
        describe_resolved_type(&ResolvedValue::Enum(EnumValue::new(
            ref_,
            "member",
            ResolvedValue::from(1.0)
        ))),
        "MyEnum"
    );
}

#[test]
fn describe_resolved_type_should_describe_dynamic_values() {
    let factory = NodeFactory::default();
    let node = factory.new_object_literal_expression(factory.new_node_list(Vec::new()), false);
    assert_eq!(
        describe_resolved_type(&ResolvedValue::Dynamic(Box::new(
            DynamicValue::from_unsupported_syntax(node)
        ))),
        "(not statically analyzable)"
    );
}

#[test]
fn describe_resolved_type_should_describe_known_functions() {
    assert_eq!(
        describe_resolved_type(&ResolvedValue::from(StringConcatBuiltinFn::new("foo"))),
        "Function"
    );
}

#[test]
fn describe_resolved_type_should_describe_external_modules() {
    let module = ResolvedModule::new(IndexMap::new(), |_| ResolvedValue::Undefined);
    assert_eq!(
        describe_resolved_type(&ResolvedValue::Module(module)),
        "(module)"
    );
}

// ============================================================================
// partial evaluator -> traceDynamicValue()
// ============================================================================

#[test]
fn trace_dynamic_value_should_not_include_the_origin_node_if_points_to_a_different_dynamic_node() {
    let trace = trace_expression("const value = nonexistent;", "value");

    assert_eq!(trace.len(), 1);
    assert_eq!(trace[0].message_text, "Unknown reference.");
    assert_eq!(
        absolute_from_source_file(&trace[0].file.unwrap()),
        absolute_from("/entry.ts")
    );
    assert_eq!(get_source_code(&trace[0]), "nonexistent");
}

#[test]
fn trace_dynamic_value_should_include_the_origin_node_if_it_is_dynamic_by_itself() {
    let trace = trace_expression("", "nonexistent;");

    assert_eq!(trace.len(), 1);
    assert_eq!(trace[0].message_text, "Unknown reference.");
    assert_eq!(
        absolute_from_source_file(&trace[0].file.unwrap()),
        absolute_from("/entry.ts")
    );
    assert_eq!(get_source_code(&trace[0]), "nonexistent");
}

#[test]
fn trace_dynamic_value_should_include_a_trace_for_a_dynamic_subexpression_in_the_origin_expression()
{
    let trace = trace_expression("const value = nonexistent;", "value.property");

    assert_eq!(trace.len(), 2);
    assert_eq!(
        trace[0].message_text,
        "Unable to evaluate this expression statically."
    );
    assert_eq!(
        absolute_from_source_file(&trace[0].file.unwrap()),
        absolute_from("/entry.ts")
    );
    assert_eq!(get_source_code(&trace[0]), "value");

    assert_eq!(trace[1].message_text, "Unknown reference.");
    assert_eq!(
        absolute_from_source_file(&trace[1].file.unwrap()),
        absolute_from("/entry.ts")
    );
    assert_eq!(get_source_code(&trace[1]), "nonexistent");
}

#[test]
fn trace_dynamic_value_should_reduce_the_granularity_to_a_single_entry_per_statement() {
    let trace = trace_expression(
        "const firstChild = document.body.childNodes[0];\n             const child = firstChild.firstChild;",
        "child !== undefined",
    );

    assert_eq!(trace.len(), 4);
    assert_eq!(
        trace[0].message_text,
        "Unable to evaluate this expression statically."
    );
    assert_eq!(
        absolute_from_source_file(&trace[0].file.unwrap()),
        absolute_from("/entry.ts")
    );
    assert_eq!(get_source_code(&trace[0]), "child");

    assert_eq!(
        trace[1].message_text,
        "Unable to evaluate this expression statically."
    );
    assert_eq!(
        absolute_from_source_file(&trace[1].file.unwrap()),
        absolute_from("/entry.ts")
    );
    assert_eq!(get_source_code(&trace[1]), "firstChild");

    assert_eq!(
        trace[2].message_text,
        "Unable to evaluate this expression statically."
    );
    assert_eq!(
        absolute_from_source_file(&trace[2].file.unwrap()),
        absolute_from("/entry.ts")
    );
    assert_eq!(get_source_code(&trace[2]), "document.body");

    assert_eq!(
        trace[3].message_text,
        "A value for 'document' cannot be determined statically, as it is an external declaration."
    );
    assert_eq!(
        absolute_from_source_file(&trace[3].file.unwrap()),
        absolute_from("/lib.d.ts")
    );
    assert_eq!(get_source_code(&trace[3]), "document: any");
}

#[test]
fn trace_dynamic_value_should_trace_dynamic_strings() {
    let trace = trace_expression("", "`${document}`");

    assert_eq!(trace.len(), 1);
    assert_eq!(
        trace[0].message_text,
        "A string value could not be determined statically."
    );
    assert_eq!(
        absolute_from_source_file(&trace[0].file.unwrap()),
        absolute_from("/entry.ts")
    );
    assert_eq!(get_source_code(&trace[0]), "document");
}

#[test]
fn trace_dynamic_value_should_trace_invalid_expression_types() {
    let trace = trace_expression("", "true()");

    assert_eq!(trace.len(), 1);
    assert_eq!(
        trace[0].message_text,
        "Unable to evaluate an invalid expression."
    );
    assert_eq!(
        absolute_from_source_file(&trace[0].file.unwrap()),
        absolute_from("/entry.ts")
    );
    assert_eq!(get_source_code(&trace[0]), "true");
}

#[test]
fn trace_dynamic_value_should_trace_unknown_syntax() {
    let trace = trace_expression("", "new String('test')");

    assert_eq!(trace.len(), 1);
    assert_eq!(trace[0].message_text, "This syntax is not supported.");
    assert_eq!(
        absolute_from_source_file(&trace[0].file.unwrap()),
        absolute_from("/entry.ts")
    );
    assert_eq!(get_source_code(&trace[0]), "new String('test')");
}

#[test]
fn trace_dynamic_value_should_trace_complex_function_invocations() {
    let trace = trace_expression(
        r"
          function complex() {
            console.log('test');
            return true;
          }",
        "complex()",
    );

    assert_eq!(trace.len(), 2);
    assert_eq!(
        trace[0].message_text,
        "Unable to evaluate function call of complex function. A function must have exactly one return statement."
    );
    assert_eq!(
        absolute_from_source_file(&trace[0].file.unwrap()),
        absolute_from("/entry.ts")
    );
    assert_eq!(get_source_code(&trace[0]), "complex()");

    assert_eq!(trace[1].message_text, "Function is declared here.");
    assert_eq!(
        absolute_from_source_file(&trace[1].file.unwrap()),
        absolute_from("/entry.ts")
    );
    assert!(get_source_code(&trace[1]).contains("console.log('test');"));
}

#[test]
fn trace_dynamic_value_should_trace_object_destructring_of_external_reference() {
    let trace = trace_expression("const {body: {firstChild}} = document;", "firstChild");

    assert_eq!(trace.len(), 2);
    assert_eq!(
        trace[0].message_text,
        "Unable to evaluate this expression statically."
    );
    assert_eq!(
        absolute_from_source_file(&trace[0].file.unwrap()),
        absolute_from("/entry.ts")
    );
    assert_eq!(get_source_code(&trace[0]), "body: {firstChild}");

    assert_eq!(
        trace[1].message_text,
        "A value for 'document' cannot be determined statically, as it is an external declaration."
    );
    assert_eq!(
        absolute_from_source_file(&trace[1].file.unwrap()),
        absolute_from("/lib.d.ts")
    );
    assert_eq!(get_source_code(&trace[1]), "document: any");
}

#[test]
fn trace_dynamic_value_should_trace_deep_object_destructuring_of_external_reference() {
    let trace = trace_expression(
        "const {doc: {body: {firstChild}}} = {doc: document};",
        "firstChild",
    );

    assert_eq!(trace.len(), 2);
    assert_eq!(
        trace[0].message_text,
        "Unable to evaluate this expression statically."
    );
    assert_eq!(
        absolute_from_source_file(&trace[0].file.unwrap()),
        absolute_from("/entry.ts")
    );
    assert_eq!(get_source_code(&trace[0]), "body: {firstChild}");

    assert_eq!(
        trace[1].message_text,
        "A value for 'document' cannot be determined statically, as it is an external declaration."
    );
    assert_eq!(
        absolute_from_source_file(&trace[1].file.unwrap()),
        absolute_from("/lib.d.ts")
    );
    assert_eq!(get_source_code(&trace[1]), "document: any");
}

#[test]
fn trace_dynamic_value_should_trace_array_destructuring_of_dynamic_value() {
    let trace = trace_expression("const [firstChild] = document.body.childNodes;", "firstChild");

    assert_eq!(trace.len(), 3);
    assert_eq!(
        trace[0].message_text,
        "Unable to evaluate this expression statically."
    );
    assert_eq!(
        absolute_from_source_file(&trace[0].file.unwrap()),
        absolute_from("/entry.ts")
    );
    assert_eq!(get_source_code(&trace[0]), "firstChild");

    assert_eq!(
        trace[1].message_text,
        "Unable to evaluate this expression statically."
    );
    assert_eq!(
        absolute_from_source_file(&trace[1].file.unwrap()),
        absolute_from("/entry.ts")
    );
    assert_eq!(get_source_code(&trace[1]), "document.body");

    assert_eq!(
        trace[2].message_text,
        "A value for 'document' cannot be determined statically, as it is an external declaration."
    );
    assert_eq!(
        absolute_from_source_file(&trace[2].file.unwrap()),
        absolute_from("/lib.d.ts")
    );
    assert_eq!(get_source_code(&trace[2]), "document: any");
}
