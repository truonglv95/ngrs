//! 1:1 port of `@angular/compiler/test/render3/r3_ast_absolute_span_spec.ts`.

use ngrs_compiler::expression_parser::AbsoluteSourceSpan;

use super::expression_util::{HumanizedExpressionSource, humanize_expression_source};
use super::util::{ParseR3Options, parse_r3 as parse, parse_r3_with_options};

fn parse_preserve_ws(html: &str) -> Vec<HumanizedExpressionSource> {
    humanize_expression_source(
        &parse_r3_with_options(
            html,
            ParseR3Options {
                preserve_whitespaces: true,
                ..ParseR3Options::default()
            },
        )
        .nodes,
    )
}

fn parse_spans(html: &str) -> Vec<HumanizedExpressionSource> {
    humanize_expression_source(&parse(html).nodes)
}

fn assert_contains(spans: &[HumanizedExpressionSource], expr: &str, start: usize, end: usize) {
    let target = (expr.to_string(), AbsoluteSourceSpan::new(start, end));
    assert!(
        spans.contains(&target),
        "Expected spans to contain {target:?}, got {spans:?}"
    );
}

#[test]
fn should_handle_comment_in_interpolation() {
    let spans = parse_preserve_ws("{{foo // comment}}");
    assert_contains(&spans, "foo", 2, 5);
}

#[test]
fn should_handle_whitespace_in_interpolation() {
    let spans = parse_preserve_ws("{{  foo  }}");
    assert_contains(&spans, "foo", 4, 7);
}

#[test]
fn should_handle_whitespace_and_comment_in_interpolation() {
    let spans = parse_preserve_ws("{{  foo // comment  }}");
    assert_contains(&spans, "foo", 4, 7);
}

#[test]
fn should_handle_comment_in_an_action_binding() {
    let spans = parse_preserve_ws(r#"<button (click)="foo = true // comment">Save</button>"#);
    assert_contains(&spans, "foo = true", 17, 27);
}

#[test]
fn should_provide_absolute_offsets_with_arbitrary_whitespace() {
    let spans = parse_preserve_ws("<div>\n  \n{{foo}}</div>");
    assert_contains(&spans, "\n  \n{{ foo }}", 5, 16);
}

#[test]
fn should_provide_absolute_offsets_of_an_expression_in_a_bound_text() {
    let spans = parse_spans("<div>{{foo}}</div>");
    assert_contains(&spans, "{{ foo }}", 5, 12);
}

#[test]
fn should_provide_absolute_offsets_of_an_expression_in_a_bound_event() {
    let spans = parse_spans(r#"<div (click)="foo();bar();"></div>"#);
    assert_contains(&spans, "foo(); bar();", 14, 26);

    let spans2 = parse_spans(r#"<div on-click="foo();bar();"></div>"#);
    assert_contains(&spans2, "foo(); bar();", 15, 27);
}

#[test]
fn should_provide_absolute_offsets_of_an_expression_in_a_bound_attribute() {
    let spans = parse_spans(r#"<input [disabled]="condition ? true : false" />"#);
    assert_contains(&spans, "condition ? true : false", 19, 43);

    let spans2 = parse_spans(r#"<input bind-disabled="condition ? true : false" />"#);
    assert_contains(&spans2, "condition ? true : false", 22, 46);
}

#[test]
fn should_provide_absolute_offsets_of_an_expression_in_a_template_attribute() {
    let spans = parse_spans(r#"<div *ngIf="value | async"></div>"#);
    assert_contains(&spans, "(value | async)", 12, 25);
}

// describe('binary expression')
#[test]
fn should_provide_absolute_offsets_of_a_binary_expression() {
    let spans = parse_spans("<div>{{1 + 2}}<div>");
    assert_contains(&spans, "1 + 2", 7, 12);
}

#[test]
fn should_provide_absolute_offsets_of_expressions_in_a_binary_expression() {
    let spans = parse_spans("<div>{{1 + 2}}<div>");
    assert_contains(&spans, "1", 7, 8);
    assert_contains(&spans, "2", 11, 12);
}

// describe('conditional')
#[test]
fn should_provide_absolute_offsets_of_a_conditional() {
    let spans = parse_spans("<div>{{bool ? 1 : 0}}<div>");
    assert_contains(&spans, "bool ? 1 : 0", 7, 19);
}

#[test]
fn should_provide_absolute_offsets_of_expressions_in_a_conditional() {
    let spans = parse_spans("<div>{{bool ? 1 : 0}}<div>");
    assert_contains(&spans, "bool", 7, 11);
    assert_contains(&spans, "1", 14, 15);
    assert_contains(&spans, "0", 18, 19);
}

// describe('chain')
#[test]
fn should_provide_absolute_offsets_of_a_chain() {
    let spans = parse_spans(r#"<div (click)="a(); b();"><div>"#);
    assert_contains(&spans, "a(); b();", 14, 23);
}

#[test]
fn should_provide_absolute_offsets_of_expressions_in_a_chain() {
    let spans = parse_spans(r#"<div (click)="a(); b();"><div>"#);
    assert_contains(&spans, "a()", 14, 17);
    assert_contains(&spans, "b()", 19, 22);
}

// describe('function call')
#[test]
fn should_provide_absolute_offsets_of_a_function_call() {
    let spans = parse_spans("<div>{{fn()()}}<div>");
    assert_contains(&spans, "fn()()", 7, 13);
}

#[test]
fn should_provide_absolute_offsets_of_expressions_in_a_function_call() {
    let spans = parse_spans("<div>{{fn()(param)}}<div>");
    assert_contains(&spans, "param", 12, 17);
}

#[test]
fn should_provide_absolute_offsets_of_an_implicit_receiver() {
    let spans = parse_spans("<div>{{a.b}}<div>");
    assert_contains(&spans, "", 7, 7);
}

// describe('interpolation')
#[test]
fn should_provide_absolute_offsets_of_an_interpolation() {
    let spans = parse_spans("<div>{{1 + foo.length}}<div>");
    assert_contains(&spans, "{{ 1 + foo.length }}", 5, 23);
}

#[test]
fn should_provide_absolute_offsets_of_expressions_in_an_interpolation() {
    let spans = parse_spans("<div>{{1 + 2}}<div>");
    assert_contains(&spans, "1", 7, 8);
    assert_contains(&spans, "2", 11, 12);
}

#[test]
fn should_handle_html_entity_before_interpolation() {
    let spans = parse_spans("&nbsp;{{abc}}");
    assert_contains(&spans, "abc", 8, 11);
}

#[test]
fn should_handle_many_html_entities_and_many_interpolations() {
    let spans = parse_spans("&quot;{{abc}}&quot;{{def}}&nbsp;{{ghi}}");
    assert_contains(&spans, "abc", 8, 11);
    assert_contains(&spans, "def", 21, 24);
    assert_contains(&spans, "ghi", 34, 37);
}

#[test]
fn should_handle_interpolation_in_attribute() {
    let spans = parse_spans(r#"<div class="{{abc}}"><div>"#);
    assert_contains(&spans, "abc", 14, 17);
}

#[test]
fn should_handle_interpolation_preceded_by_html_entity_in_attribute() {
    let spans = parse_spans(r#"<div class="&nbsp;{{abc}}"><div>"#);
    assert_contains(&spans, "abc", 20, 23);
}

#[test]
fn should_handle_many_interpolation_with_html_entities_in_attribute() {
    let spans = parse_spans(r#"<div class="&quot;{{abc}}&quot;&nbsp;{{def}}"><div>"#);
    assert_contains(&spans, "abc", 20, 23);
    assert_contains(&spans, "def", 39, 42);
}

// describe('keyed read')
#[test]
fn should_provide_absolute_offsets_of_a_keyed_read() {
    let spans = parse_spans("<div>{{obj[key]}}<div>");
    assert_contains(&spans, "obj[key]", 7, 15);
}

#[test]
fn should_provide_absolute_offsets_of_expressions_in_a_keyed_read() {
    let spans = parse_spans("<div>{{obj[key]}}<div>");
    assert_contains(&spans, "key", 11, 14);
}

// describe('keyed write')
#[test]
fn should_provide_absolute_offsets_of_a_keyed_write() {
    let spans = parse_spans("<div>{{obj[key] = 0}}<div>");
    assert_contains(&spans, "obj[key] = 0", 7, 19);
}

#[test]
fn should_provide_absolute_offsets_of_expressions_in_a_keyed_write() {
    let spans = parse_spans("<div>{{obj[key] = 0}}<div>");
    assert_contains(&spans, "key", 11, 14);
    assert_contains(&spans, "0", 18, 19);
}

#[test]
fn should_provide_absolute_offsets_of_a_literal_primitive() {
    let spans = parse_spans("<div>{{100}}<div>");
    assert_contains(&spans, "100", 7, 10);
}

// describe('literal array')
#[test]
fn should_provide_absolute_offsets_of_a_literal_array() {
    let spans = parse_spans("<div>{{[0, 1, 2]}}<div>");
    assert_contains(&spans, "[0, 1, 2]", 7, 16);
}

#[test]
fn should_provide_absolute_offsets_of_expressions_in_a_literal_array() {
    let spans = parse_spans("<div>{{[0, 1, 2]}}<div>");
    assert_contains(&spans, "0", 8, 9);
    assert_contains(&spans, "1", 11, 12);
    assert_contains(&spans, "2", 14, 15);
}

// describe('literal map')
#[test]
fn should_provide_absolute_offsets_of_a_literal_map() {
    let spans = parse_spans("<div>{{ {a: 0} }}<div>");
    assert_contains(&spans, "{a: 0}", 8, 14);
}

#[test]
fn should_provide_absolute_offsets_of_expressions_in_a_literal_map() {
    let spans = parse_spans("<div>{{ {a: 0} }}<div>");
    assert_contains(&spans, "0", 12, 13);
}

// describe('method call')
#[test]
fn should_provide_absolute_offsets_of_a_method_call() {
    let spans = parse_spans("<div>{{method()}}</div>");
    assert_contains(&spans, "method()", 7, 15);
}

#[test]
fn should_provide_absolute_offsets_of_expressions_in_a_method_call() {
    let spans = parse_spans("<div>{{method(param)}}<div>");
    assert_contains(&spans, "param", 14, 19);
}

// describe('non-null assert')
#[test]
fn should_provide_absolute_offsets_of_a_non_null_assert() {
    let spans = parse_spans("<div>{{prop!}}</div>");
    assert_contains(&spans, "prop!", 7, 12);
}

#[test]
fn should_provide_absolute_offsets_of_expressions_in_a_non_null_assert() {
    let spans = parse_spans("<div>{{prop!}}<div>");
    assert_contains(&spans, "prop", 7, 11);
}

// describe('pipe')
#[test]
fn should_provide_absolute_offsets_of_a_pipe() {
    let spans = parse_spans("<div>{{prop | pipe}}<div>");
    assert_contains(&spans, "(prop | pipe)", 7, 18);
}

#[test]
fn should_provide_absolute_offsets_expressions_in_a_pipe() {
    let spans = parse_spans("<div>{{prop | pipe}}<div>");
    assert_contains(&spans, "prop", 7, 11);
}

// describe('property read')
#[test]
fn should_provide_absolute_offsets_of_a_property_read() {
    let spans = parse_spans("<div>{{prop.obj}}<div>");
    assert_contains(&spans, "prop.obj", 7, 15);
}

#[test]
fn should_provide_absolute_offsets_of_expressions_in_a_property_read() {
    let spans = parse_spans("<div>{{prop.obj}}<div>");
    assert_contains(&spans, "prop", 7, 11);
}

// describe('property write')
#[test]
fn should_provide_absolute_offsets_of_a_property_write() {
    let spans = parse_spans(r#"<div (click)="prop = 0"></div>"#);
    assert_contains(&spans, "prop = 0", 14, 22);
}

#[test]
fn should_provide_absolute_offsets_of_an_accessed_property_write() {
    let spans = parse_spans(r#"<div (click)="prop.inner = 0"></div>"#);
    assert_contains(&spans, "prop.inner = 0", 14, 28);
}

#[test]
fn should_provide_absolute_offsets_of_expressions_in_a_property_write() {
    let spans = parse_spans(r#"<div (click)="prop = 0"></div>"#);
    assert_contains(&spans, "0", 21, 22);
}

// describe('"not" prefix')
#[test]
fn should_provide_absolute_offsets_of_a_not_prefix() {
    let spans = parse_spans("<div>{{!prop}}</div>");
    assert_contains(&spans, "!prop", 7, 12);
}

#[test]
fn should_provide_absolute_offsets_of_expressions_in_a_not_prefix() {
    let spans = parse_spans("<div>{{!prop}}<div>");
    assert_contains(&spans, "prop", 8, 12);
}

// describe('safe method call')
#[test]
fn should_provide_absolute_offsets_of_a_safe_method_call() {
    let spans = parse_spans("<div>{{prop?.safe()}}<div>");
    assert_contains(&spans, "prop?.safe()", 7, 19);
}

#[test]
fn should_provide_absolute_offsets_of_expressions_in_safe_method_call() {
    let spans = parse_spans("<div>{{prop?.safe()}}<div>");
    assert_contains(&spans, "prop", 7, 11);
}

// describe('safe property read')
#[test]
fn should_provide_absolute_offsets_of_a_safe_property_read() {
    let spans = parse_spans("<div>{{prop?.safe}}<div>");
    assert_contains(&spans, "prop?.safe", 7, 17);
}

#[test]
fn should_provide_absolute_offsets_of_expressions_in_safe_property_read() {
    let spans = parse_spans("<div>{{prop?.safe}}<div>");
    assert_contains(&spans, "prop", 7, 11);
}

// describe('absolute offsets for template expressions')
#[test]
fn absolute_offsets_for_template_expressions_should_work_for_simple_cases() {
    let spans = parse_spans(r#"<div *ngFor="let item of items">{{item}}</div>"#);
    assert_contains(&spans, "items", 25, 30);
}

#[test]
fn absolute_offsets_for_template_expressions_should_work_with_multiple_bindings() {
    let spans = parse_spans(r#"<div *ngFor="let a of As; let b of Bs"></div>"#);
    assert_contains(&spans, "As", 22, 24);
    assert_contains(&spans, "Bs", 35, 37);
}

// describe('ICU expressions')
#[test]
fn icu_expressions_is_correct_for_variables_and_placeholders() {
    let spans =
        parse_spans("<span i18n>{item.var, plural, other { {{item.placeholder}} items } }</span>");
    assert_contains(&spans, "item.var", 12, 20);
    assert_contains(&spans, "item.placeholder", 40, 56);
}

#[test]
fn icu_expressions_is_correct_for_variables_and_placeholders_in_nested_icus() {
    let spans = parse_spans(
        "<span i18n>{item.var, plural, other { {{item.placeholder}} {nestedVar, plural, other { {{nestedPlaceholder}} }}} }</span>",
    );
    assert_contains(&spans, "item.var", 12, 20);
    assert_contains(&spans, "item.placeholder", 40, 56);
    assert_contains(&spans, "nestedVar", 60, 69);
    assert_contains(&spans, "nestedPlaceholder", 89, 106);
}

// describe('object literal')
#[test]
fn object_literal_is_correct_for_object_literals_with_shorthand_property_declarations() {
    let spans = parse_spans(r#"<div (click)="test({a: 1, b, c: 3, foo})"></div>"#);
    assert_contains(&spans, "{a: 1, b: b, c: 3, foo: foo}", 19, 39);
    assert_contains(&spans, "b", 26, 27);
    assert_contains(&spans, "foo", 35, 38);
}
