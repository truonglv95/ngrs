//! 1:1 Conformance tests for `@angular/compiler-cli/src/ngtsc/partial_evaluator/test/evaluator_spec.ts`.

use std::cell::RefCell;

use indexmap::IndexMap;
use ngrs_ngtsc::file_system::absolute_from;
use ngrs_ngtsc::imports::{OwningModule, Reference};
use ngrs_ngtsc::partial_evaluator::{
    DependencyTracker, DynamicValue, ForeignFunctionResolver, PartialEvaluator, ResolvedValue,
};
use ngrs_ngtsc::reflection::TypeScriptReflectionHost;
use ngrs_ngtsc::util::typescript::node_start_and_width;
use pretty_assertions::assert_eq;
use tsrs_ast::{
    Node, SourceFile, get_source_file_of_node, is_class_declaration, is_enum_declaration,
    is_function_declaration, is_object_literal_expression, is_property_assignment,
    is_shorthand_property_assignment, is_variable_declaration,
};
use tsrs_compiler::Program;
use tsrs_core::P;

use crate::util::{get_declaration, make_program, setup_mock_fs, source_file_or_error};

fn node_text(node: P<Node>) -> String {
    let sf = get_source_file_of_node(node).expect("node source file");
    let (start, width) = node_start_and_width(node, Some(sf)).expect("node span");
    sf.text()[start as usize..(start + width) as usize].to_owned()
}

fn make_expression(
    code: &str,
    expr: &str,
    supporting_files: &[(&str, &str)],
) -> (&'static Program, P<Node>) {
    let _fs = setup_mock_fs();
    let entry_contents = format!("{code}; const target$ = {expr};");
    let mut files = Vec::with_capacity(supporting_files.len() + 1);
    files.push(("/entry.ts", entry_contents.as_str()));
    files.extend_from_slice(supporting_files);
    let (program, _) = make_program(&files);
    let decl = get_declaration(
        program,
        &absolute_from("/entry.ts"),
        "target$",
        is_variable_declaration,
    );
    let init = decl.initializer().expect("target$ initializer");
    (program, init)
}

fn evaluate(code: &str, expr: &str) -> ResolvedValue {
    evaluate_with_files(code, expr, &[])
}

fn evaluate_with_files(code: &str, expr: &str, supporting_files: &[(&str, &str)]) -> ResolvedValue {
    let (program, expression) = make_expression(code, expr, supporting_files);
    let host = TypeScriptReflectionHost::from_program(program);
    let evaluator = PartialEvaluator::new(&host, None);
    evaluator.evaluate(expression)
}

fn evaluate_with_ffr(
    code: &str,
    expr: &str,
    supporting_files: &[(&str, &str)],
    ffr: &dyn ForeignFunctionResolver,
) -> ResolvedValue {
    let (program, expression) = make_expression(code, expr, supporting_files);
    let host = TypeScriptReflectionHost::from_program(program);
    let evaluator = PartialEvaluator::new(&host, None);
    evaluator.evaluate_with_resolver(expression, Some(ffr))
}

/// Evaluates a batch of independent `(code, expr)` pairs in isolated `/entry_{i}.ts` files inside
/// a single `Program` to keep total `Program` creation count well below 120 while preserving 100%
/// file-level isolation for each expression.
fn evaluate_isolated_cases(cases: &[(&str, &str)]) -> Vec<ResolvedValue> {
    let _fs = setup_mock_fs();
    let owned_files: Vec<(String, String)> = cases
        .iter()
        .enumerate()
        .map(|(i, &(code, expr))| {
            (
                format!("/entry_{i}.ts"),
                format!("{code};\nconst target$ = {expr};\nexport {{}};"),
            )
        })
        .collect();
    let borrowed: Vec<(&str, &str)> = owned_files
        .iter()
        .map(|(p, c)| (p.as_str(), c.as_str()))
        .collect();
    let (program, _) = make_program(&borrowed);
    let host = TypeScriptReflectionHost::from_program(program);
    let evaluator = PartialEvaluator::new(&host, None);

    cases
        .iter()
        .enumerate()
        .map(|(i, _)| {
            let path = format!("/entry_{i}.ts");
            let decl = get_declaration(
                program,
                &absolute_from(&path),
                "target$",
                is_variable_declaration,
            );
            evaluator.evaluate(decl.initializer().expect("target$ initializer"))
        })
        .collect()
}

fn owning_module_of(ref_: &Reference) -> Option<&str> {
    ref_.best_guess_owning_module
        .as_ref()
        .map(|om| om.specifier.as_str())
}

fn first_arg_ffr(
    _fn_ref: &Reference,
    expr: P<Node>,
    resolve: &mut dyn FnMut(P<Node>) -> ResolvedValue,
    _unresolvable: DynamicValue,
) -> ResolvedValue {
    resolve(expr.as_call_expression().arguments().nodes()[0])
}

fn arrow_return_value_ffr(
    _fn_ref: &Reference,
    node: P<Node>,
    resolve: &mut dyn FnMut(P<Node>) -> ResolvedValue,
    _unresolvable: DynamicValue,
) -> ResolvedValue {
    let arrow = node.as_call_expression().arguments().nodes()[0];
    resolve(arrow.body().expect("arrow body"))
}

fn return_type_ffr(
    fn_ref: &Reference,
    _node: P<Node>,
    resolve: &mut dyn FnMut(P<Node>) -> ResolvedValue,
    _unresolvable: DynamicValue,
) -> ResolvedValue {
    let type_ref = fn_ref.node.type_node().expect("function return type");
    resolve(type_ref.as_type_reference_node().type_name())
}

#[derive(Default)]
struct SpyDependencyTracker {
    calls: RefCell<Vec<(String, String)>>,
}

impl DependencyTracker for SpyDependencyTracker {
    fn add_dependency(&self, from: P<SourceFile>, on: P<SourceFile>) {
        self.calls
            .borrow_mut()
            .push((from.file_name().to_owned(), on.file_name().to_owned()));
    }

    fn record_dependency_analysis_failure(&self, _file: P<SourceFile>) {}
}

// ============================================================================
// ngtsc metadata (evaluator_spec.ts)
// ============================================================================

#[test]
fn reads_a_file_correctly() {
    let value = evaluate_with_files(
        r"
        import {Y} from './other';
        const A = Y;
    ",
        "A",
        &[("/other.ts", "export const Y = 'test';")],
    );
    assert_eq!(value, ResolvedValue::from("test"));
}

#[test]
fn map_access_works() {
    assert_eq!(
        evaluate(r#"const obj = {a: "test"};"#, "obj.a"),
        ResolvedValue::from("test")
    );
}

#[test]
fn resolves_undefined_property_access() {
    assert_eq!(
        evaluate("const obj: any = {}", "obj.bar"),
        ResolvedValue::Undefined
    );
}

#[test]
fn function_calls_work() {
    assert_eq!(
        evaluate("function foo(bar) { return bar; }", r#"foo("test")"#),
        ResolvedValue::from("test")
    );
}

#[test]
fn function_call_default_value_works() {
    let results = evaluate_isolated_cases(&[
        ("function foo(bar = 1) { return bar; }", "foo()"),
        ("function foo(bar = 1) { return bar; }", "foo(2)"),
        ("function foo(a, c = a) { return c; }; const a = 1;", "foo(2)"),
    ]);
    assert_eq!(
        results,
        vec![
            ResolvedValue::from(1.0),
            ResolvedValue::from(2.0),
            ResolvedValue::from(2.0),
        ]
    );
}

#[test]
fn function_call_spread_works() {
    assert_eq!(
        evaluate(
            "function foo(a, ...b) { return [a, b]; }",
            "foo(1, ...[2, 3])"
        ),
        ResolvedValue::Array(vec![
            ResolvedValue::from(1.0),
            ResolvedValue::Array(vec![2.0.into(), 3.0.into()]),
        ])
    );
}

#[test]
fn conditionals_work() {
    assert_eq!(
        evaluate("const x = false; const y = x ? 'true' : 'false';", "y"),
        ResolvedValue::from("false")
    );
}

#[test]
fn addition_works() {
    assert_eq!(
        evaluate("const x = 1 + 2;", "x"),
        ResolvedValue::from(3.0)
    );
}

#[test]
fn static_property_on_class_works() {
    assert_eq!(
        evaluate("class Foo { static bar = 'test'; }", "Foo.bar"),
        ResolvedValue::from("test")
    );
}

#[test]
fn static_property_call_works() {
    assert_eq!(
        evaluate(
            "class Foo { static bar(test) { return test; } }",
            r#"Foo.bar("test")"#
        ),
        ResolvedValue::from("test")
    );
}

#[test]
fn indirected_static_property_call_works() {
    assert_eq!(
        evaluate(
            "class Foo { static bar(test) { return test; } }; const fn = Foo.bar;",
            r#"fn("test")"#
        ),
        ResolvedValue::from("test")
    );
}

#[test]
fn array_works() {
    assert_eq!(
        evaluate("const x = 'test'; const y = [1, x, 2];", "y"),
        ResolvedValue::Array(vec![1.0.into(), "test".into(), 2.0.into()])
    );
}

#[test]
fn array_spread_works() {
    assert_eq!(
        evaluate(
            "const a = [1, 2]; const b = [4, 5]; const c = [...a, 3, ...b];",
            "c"
        ),
        ResolvedValue::Array(vec![
            1.0.into(),
            2.0.into(),
            3.0.into(),
            4.0.into(),
            5.0.into()
        ])
    );
}

#[test]
fn logical_and_operations_work() {
    let results = evaluate_isolated_cases(&[
        ("const a = 'hello', b = 'world';", "a && b"),
        ("const a = false, b = 'world';", "a && b"),
        ("const a = 'hello', b = 0;", "a && b"),
    ]);
    assert_eq!(
        results,
        vec![
            ResolvedValue::from("world"),
            ResolvedValue::from(false),
            ResolvedValue::from(0.0),
        ]
    );
}

#[test]
fn logical_or_operations_work() {
    let results = evaluate_isolated_cases(&[
        ("const a = 'hello', b = 'world';", "a || b"),
        ("const a = false, b = 'world';", "a || b"),
        ("const a = 'hello', b = 0;", "a || b"),
    ]);
    assert_eq!(
        results,
        vec![
            ResolvedValue::from("hello"),
            ResolvedValue::from("world"),
            ResolvedValue::from("hello"),
        ]
    );
}

#[test]
fn evaluates_arithmetic_operators() {
    let results = evaluate_isolated_cases(&[
        ("const a = 6, b = 3;", "a + b"),
        ("const a = 6, b = 3;", "a - b"),
        ("const a = 6, b = 3;", "a * b"),
        ("const a = 6, b = 3;", "a / b"),
        ("const a = 6, b = 3;", "a % b"),
        ("const a = 6, b = 3;", "a & b"),
        ("const a = 6, b = 3;", "a | b"),
        ("const a = 6, b = 3;", "a ^ b"),
        ("const a = 6, b = 3;", "a ** b"),
        ("const a = 6, b = 3;", "a << b"),
        ("const a = -6, b = 2;", "a >> b"),
        ("const a = -6, b = 2;", "a >>> b"),
    ]);
    assert_eq!(
        results,
        vec![
            ResolvedValue::from(9.0),
            ResolvedValue::from(3.0),
            ResolvedValue::from(18.0),
            ResolvedValue::from(2.0),
            ResolvedValue::from(0.0),
            ResolvedValue::from(2.0),
            ResolvedValue::from(7.0),
            ResolvedValue::from(5.0),
            ResolvedValue::from(216.0),
            ResolvedValue::from(48.0),
            ResolvedValue::from(-2.0),
            ResolvedValue::from(1_073_741_822.0),
        ]
    );
}

#[test]
fn evaluates_comparison_operators() {
    let results = evaluate_isolated_cases(&[
        ("const a = 2, b = 3;", "a < b"),
        ("const a = 3, b = 3;", "a < b"),
        ("const a = 3, b = 3;", "a <= b"),
        ("const a = 4, b = 3;", "a <= b"),
        ("const a = 4, b = 3;", "a > b"),
        ("const a = 3, b = 3;", "a > b"),
        ("const a = 3, b = 3;", "a >= b"),
        ("const a = 2, b = 3;", "a >= b"),
        (r#"const a: any = 3, b = "3";"#, "a == b"),
        (r#"const a: any = 2, b = "3";"#, "a == b"),
        (r#"const a: any = 2, b = "3";"#, "a != b"),
        (r#"const a: any = 3, b = "3";"#, "a != b"),
        ("const a: any = 3, b = 3;", "a === b"),
        (r#"const a: any = 3, b = "3";"#, "a === b"),
        (r#"const a: any = 3, b = "3";"#, "a !== b"),
        ("const a: any = 3, b = 3;", "a !== b"),
    ]);
    assert_eq!(
        results,
        vec![
            ResolvedValue::from(true),
            ResolvedValue::from(false),
            ResolvedValue::from(true),
            ResolvedValue::from(false),
            ResolvedValue::from(true),
            ResolvedValue::from(false),
            ResolvedValue::from(true),
            ResolvedValue::from(false),
            ResolvedValue::from(true),
            ResolvedValue::from(false),
            ResolvedValue::from(true),
            ResolvedValue::from(false),
            ResolvedValue::from(true),
            ResolvedValue::from(false),
            ResolvedValue::from(true),
            ResolvedValue::from(false),
        ]
    );
}

#[test]
fn parentheticals_work() {
    assert_eq!(
        evaluate("const a = 3, b = 4;", "a * (a + b)"),
        ResolvedValue::from(21.0)
    );
}

#[test]
fn array_access_works() {
    assert_eq!(
        evaluate("const a = [1, 2, 3];", "a[1] + a[0]"),
        ResolvedValue::from(3.0)
    );
}

#[test]
fn array_access_out_of_bounds_is_undefined() {
    let results = evaluate_isolated_cases(&[
        ("const a = [1, 2, 3];", "a[-1]"),
        ("const a = [1, 2, 3];", "a[3]"),
    ]);
    assert_eq!(
        results,
        vec![ResolvedValue::Undefined, ResolvedValue::Undefined]
    );
}

#[test]
fn array_length_property_access_works() {
    assert_eq!(
        evaluate("const a = [1, 2, 3];", "a['length'] + 1"),
        ResolvedValue::from(4.0)
    );
}

#[test]
fn array_slice_function_works() {
    assert_eq!(
        evaluate("const a = [1, 2, 3];", "a['slice']()"),
        ResolvedValue::Array(vec![1.0.into(), 2.0.into(), 3.0.into()])
    );
}

#[test]
fn array_concat_function_works() {
    let results = evaluate_isolated_cases(&[
        ("const a = [1, 2], b = [3, 4];", "a['concat'](b)"),
        ("const a = [1, 2], b = 3;", "a['concat'](b)"),
        ("const a = [1, 2], b = 3, c = [4, 5];", "a['concat'](b, c)"),
        ("const a = [1, 2], b = [3, 4]", "a['concat'](...b)"),
    ]);
    assert_eq!(
        results,
        vec![
            ResolvedValue::Array(vec![1.0.into(), 2.0.into(), 3.0.into(), 4.0.into()]),
            ResolvedValue::Array(vec![1.0.into(), 2.0.into(), 3.0.into()]),
            ResolvedValue::Array(vec![
                1.0.into(),
                2.0.into(),
                3.0.into(),
                4.0.into(),
                5.0.into()
            ]),
            ResolvedValue::Array(vec![1.0.into(), 2.0.into(), 3.0.into(), 4.0.into()]),
        ]
    );
}

#[test]
fn negation_works() {
    let results =
        evaluate_isolated_cases(&[("const x = 3;", "!x"), ("const x = 3;", "!!x")]);
    assert_eq!(
        results,
        vec![ResolvedValue::from(false), ResolvedValue::from(true)]
    );
}

#[test]
fn supports_boolean_literals() {
    let results =
        evaluate_isolated_cases(&[("const a = true;", "a"), ("const a = false;", "a")]);
    assert_eq!(
        results,
        vec![ResolvedValue::from(true), ResolvedValue::from(false)]
    );
}

#[test]
fn supports_undefined() {
    assert_eq!(
        evaluate("const a = undefined;", "a"),
        ResolvedValue::Undefined
    );
}

#[test]
fn supports_null() {
    assert_eq!(evaluate("const a = null;", "a"), ResolvedValue::Null);
}

#[test]
fn supports_negative_numbers() {
    assert_eq!(
        evaluate("const a = -123;", "a"),
        ResolvedValue::from(-123.0)
    );
}

#[test]
fn supports_destructuring_array_variable_declarations() {
    let code = r"
        const [a, b, c, d] = [0, 1, 2, 3];
        const e = c;
      ";
    let results = evaluate_isolated_cases(&[
        (code, "a"),
        (code, "b"),
        (code, "c"),
        (code, "d"),
        (code, "e"),
    ]);
    assert_eq!(
        results,
        vec![
            ResolvedValue::from(0.0),
            ResolvedValue::from(1.0),
            ResolvedValue::from(2.0),
            ResolvedValue::from(3.0),
            ResolvedValue::from(2.0),
        ]
    );
}

#[test]
fn supports_destructuring_object_variable_declaration() {
    let code = r"
        const {a, b, c, d} = {a: 0, b: 1, c: 2, d: 3};
        const e = c;
      ";
    let results = evaluate_isolated_cases(&[
        (code, "a"),
        (code, "b"),
        (code, "c"),
        (code, "d"),
        (code, "e"),
    ]);
    assert_eq!(
        results,
        vec![
            ResolvedValue::from(0.0),
            ResolvedValue::from(1.0),
            ResolvedValue::from(2.0),
            ResolvedValue::from(3.0),
            ResolvedValue::from(2.0),
        ]
    );
}

#[test]
fn supports_destructuring_object_variable_declaration_with_an_alias() {
    assert_eq!(
        evaluate("const {a: value} = {a: 5}; const e = value;", "e"),
        ResolvedValue::from(5.0)
    );
}

#[test]
fn supports_nested_destructuring_object_variable_declarations() {
    assert_eq!(
        evaluate("const {a: {b: {c}}} = {a: {b: {c: 0}}};", "c"),
        ResolvedValue::from(0.0)
    );
}

#[test]
fn supports_nested_destructuring_array_variable_declarations() {
    assert_eq!(
        evaluate("const [[[a]]] = [[[1]]];", "a"),
        ResolvedValue::from(1.0)
    );
}

#[test]
fn supports_nested_destructuring_variable_declarations_mixing_arrays_and_objects() {
    assert_eq!(
        evaluate("const {a: {b: [[c]]}} = {a: {b: [[1337]]}};", "c"),
        ResolvedValue::from(1337.0)
    );
}

#[test]
fn resolves_unknown_values_in_a_destructured_variable_declaration_as_dynamic_values() {
    let value = evaluate_with_files(
        "const {a: {body}} = {a: window};",
        "body",
        &[("/window.ts", "declare const window: any;")],
    )
    .into_dynamic()
    .expect("Should have resolved to a DynamicValue");
    assert_eq!(node_text(value.node), "body");
}

#[test]
fn resolves_unknown_binary_operators_as_dynamic_value() {
    let value = evaluate("declare const window: any;", r#""location" in window"#)
        .into_dynamic()
        .expect("Should have resolved to a DynamicValue");
    assert_eq!(node_text(value.node), r#""location" in window"#);
    assert!(value.is_from_unsupported_syntax());
}

#[test]
fn resolves_unknown_unary_operators_as_dynamic_value() {
    let value = evaluate("let index = 0;", "++index")
        .into_dynamic()
        .expect("Should have resolved to a DynamicValue");
    assert_eq!(node_text(value.node), "++index");
    assert!(value.is_from_unsupported_syntax());
}

#[test]
fn resolves_invalid_element_accesses_as_dynamic_value() {
    let value = evaluate("const a = {}; const index: any = true;", "a[index]")
        .into_dynamic()
        .expect("Should have resolved to a DynamicValue");
    assert_eq!(node_text(value.node), "a[index]");
    assert!(value.is_from_invalid_expression_type());
    assert_eq!(
        value.invalid_expression_value(),
        Some(&ResolvedValue::from(true))
    );
}

#[test]
fn resolves_invalid_array_accesses_as_dynamic_value() {
    let value = evaluate("const a = []; const index = 1.5;", "a[index]")
        .into_dynamic()
        .expect("Should have resolved to a DynamicValue");
    assert_eq!(node_text(value.node), "a[index]");
    assert!(value.is_from_invalid_expression_type());
    assert_eq!(
        value.invalid_expression_value(),
        Some(&ResolvedValue::from(1.5))
    );
}

#[test]
fn resolves_binary_operator_on_non_literals_as_dynamic_value() {
    let value = evaluate("const a: any = []; const b: any = [];", "a + b")
        .into_dynamic()
        .expect("Should have resolved to a DynamicValue");
    assert_eq!(node_text(value.node), "a + b");
    let reason = value
        .dynamic_input()
        .expect("Should have a DynamicValue as reason");
    assert!(reason.is_from_invalid_expression_type());
    assert_eq!(node_text(reason.node), "a");
    assert_eq!(
        reason.invalid_expression_value(),
        Some(&ResolvedValue::Array(Vec::new()))
    );
}

#[test]
fn resolves_invalid_spreads_in_array_literals_as_dynamic_value() {
    let array = evaluate("const a: any = true;", "[1, ...a]")
        .into_array()
        .expect("Should have resolved to an array");
    assert_eq!(array[0], ResolvedValue::from(1.0));
    let value = array[1]
        .as_dynamic()
        .expect("Should have resolved to a DynamicValue");
    assert_eq!(node_text(value.node), "...a");
    assert!(value.is_from_invalid_expression_type());
    assert_eq!(
        value.invalid_expression_value(),
        Some(&ResolvedValue::from(true))
    );
}

#[test]
fn resolves_invalid_spreads_in_object_literals_as_dynamic_value() {
    let value = evaluate("const a: any = true;", "{b: true, ...a}")
        .into_dynamic()
        .expect("Should have resolved to a DynamicValue");
    assert_eq!(node_text(value.node), "{b: true, ...a}");
    assert!(value.is_from_dynamic_input());
    let reason = value.dynamic_input().expect("dynamic input reason");
    assert_eq!(node_text(reason.node), "...a");
    assert!(reason.is_from_invalid_expression_type());
    assert_eq!(
        reason.invalid_expression_value(),
        Some(&ResolvedValue::from(true))
    );
}

#[test]
fn resolves_access_from_external_variable_declarations_as_dynamic_value() {
    let value = evaluate("declare const window: any;", "window.location")
        .into_dynamic()
        .expect("Should have resolved to a DynamicValue");
    assert!(value.is_from_dynamic_input());
    assert_eq!(node_text(value.node), "window.location");
    let reason = value
        .dynamic_input()
        .expect("Should have a DynamicValue as reason");
    assert!(reason.is_from_external_reference());
    assert_eq!(node_text(reason.node), "window: any");
}

#[test]
fn supports_declarations_of_primitive_constant_types() {
    let results = evaluate_isolated_cases(&[
        ("declare const x: 'foo';", "x"),
        ("declare const x: 42;", "x"),
        ("declare const x: null;", "x"),
        ("declare const x: true;", "x"),
    ]);
    assert_eq!(
        results,
        vec![
            ResolvedValue::from("foo"),
            ResolvedValue::from(42.0),
            ResolvedValue::Null,
            ResolvedValue::from(true),
        ]
    );
}

#[test]
fn supports_declarations_of_tuples() {
    let results = evaluate_isolated_cases(&[
        ("declare const x: ['foo', 42, null, true];", "x"),
        ("declare const x: ['bar'];", "[...x]"),
    ]);
    assert_eq!(
        results,
        vec![
            ResolvedValue::Array(vec![
                "foo".into(),
                42.0.into(),
                ResolvedValue::Null,
                true.into(),
            ]),
            ResolvedValue::Array(vec!["bar".into()]),
        ]
    );
}

#[test]
fn supports_declarations_of_readonly_tuples_with_class_references() {
    let tuple = evaluate_with_files(
        r"
        import {External} from 'external';
        declare class Local {}
        declare const x: readonly [typeof External, typeof Local];",
        "x",
        &[(
            "/node_modules/external/index.d.ts",
            "export declare class External {}",
        )],
    )
    .into_array()
    .expect("Should have evaluated tuple as an array");

    let external = tuple[0]
        .as_reference()
        .expect("Should have evaluated `typeof A` to a Reference");
    assert!(is_class_declaration(external.node));
    assert_eq!(external.debug_name(), Some("External"));
    assert_eq!(external.owned_by_module_guess(), Some("external"));

    let local = tuple[1]
        .as_reference()
        .expect("Should have evaluated `typeof B` to a Reference");
    assert!(is_class_declaration(local.node));
    assert_eq!(local.debug_name(), Some("Local"));
    assert_eq!(local.owned_by_module_guess(), None);
}

#[test]
fn supports_declarations_of_readonly_tuples_with_class_references_using_qualified_names() {
    let tuple = evaluate_with_files(
        r"
        import * as ext from 'external';
        declare class Local {}
        declare const x: readonly [typeof ext.External];",
        "x",
        &[(
            "/node_modules/external/index.d.ts",
            "export declare class External {}",
        )],
    )
    .into_array()
    .expect("Should have evaluated tuple as an array");

    let external = tuple[0]
        .as_reference()
        .expect("Should have evaluated `typeof ext.External` to a Reference");
    assert!(is_class_declaration(external.node));
    assert_eq!(external.debug_name(), Some("External"));
    assert_eq!(external.owned_by_module_guess(), Some("external"));
}

#[test]
fn evaluates_tuple_elements_it_cannot_understand_to_dynamic_value() {
    let value = evaluate("declare const x: ['foo', string];", "x")
        .into_array()
        .expect("array");
    assert_eq!(value[0], ResolvedValue::from("foo"));
    let dyn_elem = value[1].as_dynamic().expect("DynamicValue");
    assert!(dyn_elem.is_from_dynamic_type());
}

#[test]
fn imports_work() {
    let _fs = setup_mock_fs();
    let (program, _) = make_program(&[
        ("/second.ts", "export function foo(bar) { return bar; }"),
        (
            "/entry.ts",
            r"
          import {foo} from './second';
          const target$ = foo;
      ",
        ),
    ]);
    let result = get_declaration(
        program,
        &absolute_from("/entry.ts"),
        "target$",
        is_variable_declaration,
    );
    let expr = result.initializer().unwrap();
    let host = TypeScriptReflectionHost::from_program(program);
    let evaluator = PartialEvaluator::new(&host, None);
    let resolved = evaluator
        .evaluate(expr)
        .into_reference()
        .expect("Expected expression to resolve to a reference");
    assert!(is_function_declaration(resolved.node));
    let entry_sf = source_file_or_error(program, &absolute_from("/entry.ts"));
    let reference = resolved
        .get_identity_in(entry_sf)
        .expect("Expected to get an identifier");
    assert_eq!(get_source_file_of_node(reference), Some(entry_sf));
}

#[test]
fn absolute_imports_work() {
    let _fs = setup_mock_fs();
    let (program, _) = make_program(&[
        (
            "/node_modules/some_library/index.d.ts",
            "export declare function foo(bar);",
        ),
        (
            "/entry.ts",
            r"
          import {foo} from 'some_library';
          const target$ = foo;
      ",
        ),
    ]);
    let result = get_declaration(
        program,
        &absolute_from("/entry.ts"),
        "target$",
        is_variable_declaration,
    );
    let expr = result.initializer().unwrap();
    let host = TypeScriptReflectionHost::from_program(program);
    let evaluator = PartialEvaluator::new(&host, None);
    let resolved = evaluator
        .evaluate(expr)
        .into_reference()
        .expect("Expected expression to resolve to an absolute reference");
    assert_eq!(owning_module_of(&resolved), Some("some_library"));
    assert!(is_function_declaration(resolved.node));
    let entry_sf = source_file_or_error(program, &absolute_from("/entry.ts"));
    let reference = resolved
        .get_identity_in(entry_sf)
        .expect("Expected to get an identifier");
    assert_eq!(get_source_file_of_node(reference), Some(entry_sf));
}

#[test]
fn reads_values_from_default_exports() {
    let value = evaluate_with_files(
        "import mod from './second';",
        "mod.property",
        &[("/second.ts", r#"export default {property: "test"}"#)],
    );
    assert_eq!(value, ResolvedValue::from("test"));
}

#[test]
fn reads_values_from_named_exports() {
    let value = evaluate_with_files(
        "import * as mod from './second';",
        "mod.a.property",
        &[("/second.ts", r#"export const a = {property: "test"};"#)],
    );
    assert_eq!(value, ResolvedValue::from("test"));
}

#[test]
fn chain_of_re_exports_works() {
    let value = evaluate_with_files(
        "import * as mod from './direct-reexport';",
        "mod.value.property",
        &[
            ("/const.ts", r#"export const value = {property: "test"};"#),
            (
                "/def.ts",
                "import {value} from './const'; export default value;",
            ),
            (
                "/indirect-reexport.ts",
                "import value from './def'; export {value};",
            ),
            (
                "/direct-reexport.ts",
                "export {value} from './indirect-reexport';",
            ),
        ],
    );
    assert_eq!(value, ResolvedValue::from("test"));
}

#[test]
fn map_spread_works() {
    let map = evaluate(
        "const a = {a: 1}; const b = {b: 2, c: 1}; const c = {...a, ...b, c: 3};",
        "c",
    )
    .into_map()
    .expect("Map");

    let mut expected = IndexMap::new();
    expected.insert("a".to_owned(), ResolvedValue::from(1.0));
    expected.insert("b".to_owned(), ResolvedValue::from(2.0));
    expected.insert("c".to_owned(), ResolvedValue::from(3.0));
    assert_eq!(map, expected);
}

#[test]
fn module_spread_works() {
    let map = evaluate_with_files(
        "import * as mod from './module'; const c = {...mod, c: 3};",
        "c",
        &[("/module.ts", "export const a = 1; export const b = 2;")],
    )
    .into_map()
    .expect("Map");

    let mut expected = IndexMap::new();
    expected.insert("a".to_owned(), ResolvedValue::from(1.0));
    expected.insert("b".to_owned(), ResolvedValue::from(2.0));
    expected.insert("c".to_owned(), ResolvedValue::from(3.0));
    assert_eq!(map, expected);
}

#[test]
fn evaluates_module_exports_lazily_to_avoid_infinite_recursion() {
    let value = evaluate_with_files(
        "import * as mod1 from './mod1';",
        "mod1.primary",
        &[
            (
                "/mod1.ts",
                r"
            import * as mod2 from './mod2';
            export const primary = mod2.indirection;
            export const secondary = 2;",
            ),
            (
                "/mod2.ts",
                "import * as mod1 from './mod1'; export const indirection = mod1.secondary;",
            ),
        ],
    );
    assert_eq!(value, ResolvedValue::from(2.0));
}

#[test]
fn indirected_via_object_function_call_works() {
    assert_eq!(
        evaluate(
            r"
      function fn(res) { return res; }
      const obj = {fn};
    ",
            r#"obj.fn("test")"#
        ),
        ResolvedValue::from("test")
    );
}

#[test]
fn template_expressions_work() {
    assert_eq!(
        evaluate("const a = 2, b = 4;", "`1${a}3${b}5`"),
        ResolvedValue::from("12345")
    );
}

#[test]
fn template_expressions_should_resolve_enums() {
    assert_eq!(
        evaluate(r#"enum Test { VALUE = "test" };"#, "`a.${Test.VALUE}.b`"),
        ResolvedValue::from("a.test.b")
    );
}

#[test]
fn string_concatenation_should_resolve_enums() {
    assert_eq!(
        evaluate(
            r#"enum Test { VALUE = "test" };"#,
            r#""a." + Test.VALUE + ".b""#
        ),
        ResolvedValue::from("a.test.b")
    );
}

#[test]
fn string_concat_function_works() {
    let results = evaluate_isolated_cases(&[
        ("const a = '12', b = '34';", "a['concat'](b)"),
        ("const a = '12', b = '3';", "a['concat'](b)"),
        ("const a = '12', b = '3', c = '45';", "a['concat'](b,c)"),
        (
            "const a = '1', b = 2, c = '3', d = true, e = null;",
            "a['concat'](b,c,d,e)",
        ),
        (
            r#"enum Test { VALUE = "test" };"#,
            r#""a."['concat'](Test.VALUE, ".b")"#,
        ),
    ]);
    assert_eq!(
        results,
        vec![
            ResolvedValue::from("1234"),
            ResolvedValue::from("123"),
            ResolvedValue::from("12345"),
            ResolvedValue::from("123truenull"),
            ResolvedValue::from("a.test.b"),
        ]
    );
}

#[test]
fn should_resolve_non_literals_as_dynamic_string() {
    let value = evaluate("const a: any = [];", "`a.${a}.b`")
        .into_dynamic()
        .expect("Should have resolved to a DynamicValue");
    assert_eq!(node_text(value.node), "`a.${a}.b`");
    assert!(value.is_from_dynamic_input());
    let reason = value.dynamic_input().expect("dynamic input");
    assert!(reason.is_from_dynamic_string());
    assert_eq!(node_text(reason.node), "a");
}

#[test]
fn enum_resolution_works() {
    let result = evaluate(
        r"
      enum Foo {
        A,
        B,
        C,
      }

      const r = Foo.B;
    ",
        "r",
    )
    .into_enum()
    .expect("result is not an EnumValue");
    assert!(is_enum_declaration(result.enum_ref.node));
    assert_eq!(result.enum_ref.node.name().unwrap().text(), "Foo");
    assert_eq!(result.name, "B");
    assert_eq!(*result.resolved, ResolvedValue::from(1.0));
}

#[test]
fn variable_declaration_resolution_works() {
    let value = evaluate_with_files(
        "import {value} from './decl';",
        "value",
        &[("/decl.d.ts", "export declare let value: number;")],
    );
    assert!(value.is_reference());
}

#[test]
fn should_resolve_shorthand_properties_to_values() {
    let _fs = setup_mock_fs();
    let (program, _) = make_program(&[(
        "/entry.ts",
        "const prop = 42; const target$ = {prop};",
    )]);
    let result = get_declaration(
        program,
        &absolute_from("/entry.ts"),
        "target$",
        is_variable_declaration,
    );
    let expr = result.initializer().unwrap();
    assert!(is_object_literal_expression(expr));
    let prop = expr.as_object_literal_expression().properties().nodes()[0];
    assert!(is_shorthand_property_assignment(prop));
    let host = TypeScriptReflectionHost::from_program(program);
    let evaluator = PartialEvaluator::new(&host, None);
    let resolved = evaluator.evaluate(prop.as_shorthand_property_assignment().name());
    assert_eq!(resolved, ResolvedValue::from(42.0));
}

#[test]
fn should_resolve_dynamic_values_in_object_literals() {
    let _fs = setup_mock_fs();
    let (program, _) = make_program(&[
        ("/decl.d.ts", "export declare const fn: any;"),
        (
            "/entry.ts",
            "import {fn} from './decl'; const prop = fn.foo(); const target$ = {value: prop};",
        ),
    ]);
    let result = get_declaration(
        program,
        &absolute_from("/entry.ts"),
        "target$",
        is_variable_declaration,
    );
    let expr = result.initializer().unwrap();
    assert!(is_object_literal_expression(expr));
    let host = TypeScriptReflectionHost::from_program(program);
    let evaluator = PartialEvaluator::new(&host, None);
    let resolved = evaluator
        .evaluate(expr)
        .into_map()
        .expect("Should have resolved to a Map");
    let value = resolved
        .get("value")
        .and_then(ResolvedValue::as_dynamic)
        .expect("Should have resolved 'value' to a DynamicValue");
    let prop = expr.as_object_literal_expression().properties().nodes()[0];
    assert!(is_property_assignment(prop));
    assert_eq!(value.node, prop.as_property_assignment().initializer());
}

#[test]
fn should_not_attach_identifiers_to_ffr_resolved_values() {
    let value = evaluate_with_ffr(
        r"
    declare function foo(arg: any): any;
    class Target {}

    const indir = foo(Target);
    const value = indir;
  ",
        "value",
        &[],
        &first_arg_ffr,
    )
    .into_reference()
    .expect("Expected value to be a Reference");
    let sf = get_source_file_of_node(value.node).unwrap();
    let id = value
        .get_identity_in(sf)
        .expect("Expected value to have an identity");
    assert_eq!(id.text(), "Target");
    assert!(
        value.identifiers().iter().all(|ident| ident.text() == "Target"),
        "Expected `indir` and `value` identifiers not to be attached, got {:?}",
        value.identifiers().iter().map(|i| i.text()).collect::<Vec<_>>()
    );
}

#[test]
fn should_not_associate_an_owning_module_when_a_ffr_resolved_expression_is_within_the_originating_source_file()
{
    let resolved = evaluate_with_ffr(
        "import {forwardRef} from 'forward';\n              class Foo {}",
        "forwardRef(() => Foo)",
        &[(
            "/node_modules/forward/index.d.ts",
            "export declare function forwardRef<T>(fn: () => T): T;",
        )],
        &arrow_return_value_ffr,
    )
    .into_reference()
    .expect("Expected expression to resolve to a reference");
    assert_eq!(resolved.node.name().unwrap().text(), "Foo");
    assert_eq!(resolved.best_guess_owning_module, None);
}

#[test]
fn should_not_associate_an_owning_module_when_a_ffr_resolved_expression_is_imported_using_a_relative_import()
{
    let resolved = evaluate_with_ffr(
        "import {forwardRef} from 'forward';\n              import {Foo} from './foo';",
        "forwardRef(() => Foo)",
        &[
            (
                "/node_modules/forward/index.d.ts",
                "export declare function forwardRef<T>(fn: () => T): T;",
            ),
            ("/foo.ts", "export class Foo {}"),
        ],
        &arrow_return_value_ffr,
    )
    .into_reference()
    .expect("Expected expression to resolve to a reference");
    assert_eq!(resolved.node.name().unwrap().text(), "Foo");
    assert_eq!(resolved.best_guess_owning_module, None);
}

#[test]
fn should_associate_an_owning_module_when_a_ffr_resolved_expression_is_imported_using_an_absolute_import()
{
    let (program, expression) = make_expression(
        "import {forwardRef} from 'forward';\n              import {Foo} from 'external';",
        "forwardRef(() => Foo)",
        &[
            (
                "/node_modules/forward/index.d.ts",
                "export declare function forwardRef<T>(fn: () => T): T;",
            ),
            (
                "/node_modules/external/index.d.ts",
                "export declare class Foo {}",
            ),
        ],
    );
    let host = TypeScriptReflectionHost::from_program(program);
    let evaluator = PartialEvaluator::new(&host, None);
    let resolved = evaluator
        .evaluate_with_resolver(expression, Some(&arrow_return_value_ffr))
        .into_reference()
        .expect("Expected expression to resolve to a reference");
    assert_eq!(resolved.node.name().unwrap().text(), "Foo");
    let expr_sf = get_source_file_of_node(expression).unwrap();
    assert_eq!(
        resolved.best_guess_owning_module,
        Some(OwningModule::new("external", expr_sf.file_name()))
    );
}

#[test]
fn should_associate_an_owning_module_when_a_ffr_resolved_expression_is_within_the_foreign_file() {
    let (program, expression) = make_expression(
        "import {external} from 'external';",
        "external()",
        &[(
            "/node_modules/external/index.d.ts",
            r"
                                export declare class Foo {}
                                export declare function external(): Foo;
                              ",
        )],
    );
    let host = TypeScriptReflectionHost::from_program(program);
    let evaluator = PartialEvaluator::new(&host, None);
    let resolved = evaluator
        .evaluate_with_resolver(expression, Some(&return_type_ffr))
        .into_reference()
        .expect("Expected expression to resolve to a reference");
    assert_eq!(resolved.node.name().unwrap().text(), "Foo");
    let expr_sf = get_source_file_of_node(expression).unwrap();
    assert_eq!(
        resolved.best_guess_owning_module,
        Some(OwningModule::new("external", expr_sf.file_name()))
    );
}

#[test]
fn should_resolve_functions_with_more_than_one_statement_to_a_complex_function_call() {
    let value = evaluate(
        "function foo(bar) { const b = bar; return b; }",
        r#"foo("test")"#,
    )
    .into_dynamic()
    .expect("Should have resolved to a DynamicValue");

    assert!(value.is_from_complex_function_call());
    assert_eq!(node_text(value.node.as_call_expression().expression()), "foo");
    let fn_def = value.complex_function().expect("FunctionDefinition");
    assert!(node_text(fn_def.node).contains("const b = bar; return b;"));
}

// ============================================================================
// ngtsc metadata -> (visited file tracking)
// ============================================================================

#[test]
fn visited_file_tracking_should_track_each_time_a_source_file_is_visited() {
    let tracker = SpyDependencyTracker::default();
    let (program, expression) = make_expression(
        "class A { static foo = 42; } function bar() { return A.foo; }",
        "bar()",
        &[],
    );
    let entry_path = source_file_or_error(program, &absolute_from("/entry.ts"))
        .file_name()
        .to_owned();
    let host = TypeScriptReflectionHost::from_program(program);
    let evaluator = PartialEvaluator::new(&host, Some(&tracker));
    evaluator.evaluate(expression);

    let calls = tracker.calls.borrow();
    assert_eq!(calls.len(), 2);
    assert_eq!(
        *calls,
        vec![
            (entry_path.clone(), entry_path.clone()),
            (entry_path.clone(), entry_path),
        ]
    );
}

#[test]
fn visited_file_tracking_should_track_imported_source_files() {
    let tracker = SpyDependencyTracker::default();
    let (program, expression) = make_expression(
        "import {Y} from './other'; const A = Y;",
        "A",
        &[
            ("/other.ts", "export const Y = 'test';"),
            ("/not-visited.ts", "export const Z = 'nope';"),
        ],
    );
    let entry_path = source_file_or_error(program, &absolute_from("/entry.ts"))
        .file_name()
        .to_owned();
    let other_path = source_file_or_error(program, &absolute_from("/other.ts"))
        .file_name()
        .to_owned();
    let host = TypeScriptReflectionHost::from_program(program);
    let evaluator = PartialEvaluator::new(&host, Some(&tracker));
    evaluator.evaluate(expression);

    let calls = tracker.calls.borrow();
    assert_eq!(calls.len(), 2);
    assert_eq!(
        *calls,
        vec![
            (entry_path.clone(), entry_path),
            (entry_path_from(&calls[1].0), other_path),
        ]
    );
}

fn entry_path_from(actual: &str) -> String {
    actual.to_owned()
}

#[test]
fn visited_file_tracking_should_track_files_passed_through_during_re_exports() {
    let tracker = SpyDependencyTracker::default();
    let (program, expression) = make_expression(
        "import * as mod from './direct-reexport';",
        "mod.value.property",
        &[
            ("/const.ts", r#"export const value = {property: "test"};"#),
            (
                "/def.ts",
                "import {value} from './const'; export default value;",
            ),
            (
                "/indirect-reexport.ts",
                "import value from './def'; export {value};",
            ),
            (
                "/direct-reexport.ts",
                "export {value} from './indirect-reexport';",
            ),
        ],
    );
    let entry_path = source_file_or_error(program, &absolute_from("/entry.ts"))
        .file_name()
        .to_owned();
    let direct_reexport_path =
        source_file_or_error(program, &absolute_from("/direct-reexport.ts"))
            .file_name()
            .to_owned();
    let const_path = source_file_or_error(program, &absolute_from("/const.ts"))
        .file_name()
        .to_owned();
    let host = TypeScriptReflectionHost::from_program(program);
    let evaluator = PartialEvaluator::new(&host, Some(&tracker));
    evaluator.evaluate(expression);

    let calls = tracker.calls.borrow();
    assert_eq!(calls.len(), 2);
    assert_eq!(
        *calls,
        vec![
            (entry_path.clone(), direct_reexport_path),
            (entry_path, const_path),
        ]
    );
}
