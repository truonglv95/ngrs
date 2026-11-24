// 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/template_typecheck_spec.ts`
// (lines 1115-1640).

use serde_json::json;

use super::test_support::{
    NgtscTestEnvironment, flatten_diagnostic_message_text, top_level_message,
};

// ---- describe('strictOutputEventTypes') ----

fn setup_strict_output_event_types() -> NgtscTestEnvironment {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, EventEmitter, NgModule, Output} from '@angular/core';

          @Component({
            selector: 'test',
            template: '<div dir (update)="invalid && update($event);"></div>',
            standalone: false,
          })
          class TestCmp {
            update(data: string) {}
          }

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          class TestDir {
            @Output() update = new EventEmitter<number>();
          }

          @NgModule({
            declarations: [TestCmp, TestDir],
          })
          class Module {}
        "#,
    );
    env
}

#[test]
fn strict_output_event_types_should_expressions_and_infer_type_of_event_when_enabled() {
    let env = setup_strict_output_event_types();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictOutputEventTypes": true }),
        None,
        None,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2);
    assert_eq!(
        top_level_message(&diags[0]),
        "Property 'invalid' does not exist on type 'TestCmp'."
    );
    assert_eq!(
        top_level_message(&diags[1]),
        "Argument of type 'number' is not assignable to parameter of type 'string'."
    );
}

#[test]
fn strict_output_event_types_should_expressions_and_infer_type_of_event_when_overall_strictness_is_enabled()
 {
    let env = setup_strict_output_event_types();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2);
    assert_eq!(
        top_level_message(&diags[0]),
        "Property 'invalid' does not exist on type 'TestCmp'."
    );
    assert_eq!(
        top_level_message(&diags[1]),
        "Argument of type 'number' is not assignable to parameter of type 'string'."
    );
}

#[test]
fn strict_output_event_types_should_check_expressions_but_not_infer_type_of_event_when_not_enabled()
{
    let env = setup_strict_output_event_types();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictOutputEventTypes": false }),
        None,
        None,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Property 'invalid' does not exist on type 'TestCmp'."
    );
}

// ---- describe('strictOutputEventTypes and animation event bindings') ----

fn setup_strict_animation_event_bindings() -> NgtscTestEnvironment {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component, NgModule} from '@angular/core';

          @Component({
            selector: 'test',
            template: '<div (@animation.done)="invalid; update($event);"></div>',
            standalone: false,
          })
          class TestCmp {
            update(data: string) {}
          }

          @NgModule({
            declarations: [TestCmp],
          })
          class Module {}
        "#,
    );
    env
}

#[test]
fn animation_event_bindings_should_check_expressions_and_let_event_be_of_type_animation_event_when_enabled()
 {
    let env = setup_strict_animation_event_bindings();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictOutputEventTypes": true }),
        None,
        None,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2);
    assert_eq!(
        top_level_message(&diags[0]),
        "Property 'invalid' does not exist on type 'TestCmp'."
    );
    assert_eq!(
        top_level_message(&diags[1]),
        "Argument of type 'AnimationEvent' is not assignable to parameter of type 'string'."
    );
}

#[test]
fn animation_event_bindings_should_check_expressions_and_let_event_be_of_type_animation_event_when_overall_strictness_is_enabled()
 {
    let env = setup_strict_animation_event_bindings();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2);
    assert_eq!(
        top_level_message(&diags[0]),
        "Property 'invalid' does not exist on type 'TestCmp'."
    );
    assert_eq!(
        top_level_message(&diags[1]),
        "Argument of type 'AnimationEvent' is not assignable to parameter of type 'string'."
    );
}

#[test]
fn animation_event_bindings_should_check_expressions_and_let_event_be_of_type_any_when_not_enabled()
{
    let env = setup_strict_animation_event_bindings();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictOutputEventTypes": false }),
        None,
        None,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Property 'invalid' does not exist on type 'TestCmp'."
    );
}

// ---- describe('strictDomLocalRefTypes') ----

fn setup_strict_dom_local_ref_types() -> NgtscTestEnvironment {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component, NgModule} from '@angular/core';

          @Component({
            selector: 'test',
            template: '<input #ref>{{ref.does_not_exist}}',
            standalone: false,
          })
          class TestCmp {}

          @NgModule({
            declarations: [TestCmp],
          })
          class Module {}
        ",
    );
    env
}

#[test]
fn strict_dom_local_ref_types_should_infer_the_type_of_dom_references_when_enabled() {
    let env = setup_strict_dom_local_ref_types();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictDomLocalRefTypes": true }),
        None,
        None,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Property 'does_not_exist' does not exist on type 'HTMLInputElement'."
    );
}

#[test]
fn strict_dom_local_ref_types_should_infer_the_type_of_dom_references_when_overall_strictness_is_enabled()
 {
    let env = setup_strict_dom_local_ref_types();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Property 'does_not_exist' does not exist on type 'HTMLInputElement'."
    );
}

#[test]
fn strict_dom_local_ref_types_should_let_the_type_of_dom_references_be_any_when_not_enabled() {
    let env = setup_strict_dom_local_ref_types();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictDomLocalRefTypes": false }),
        None,
        None,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

// ---- describe('strictAttributeTypes') ----

fn setup_strict_attribute_types() -> NgtscTestEnvironment {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, NgModule, Input} from '@angular/core';

          @Component({
            selector: 'test',
            template: '<textarea dir disabled cols="3"></textarea>',
            standalone: false,
          })
          class TestCmp {}

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          class TestDir {
            @Input() disabled: boolean;
            @Input() cols: number;
          }

          @NgModule({
            declarations: [TestCmp, TestDir],
          })
          class Module {}
        "#,
    );
    env
}

#[test]
fn strict_attribute_types_should_produce_an_error_for_text_attributes_when_enabled() {
    let env = setup_strict_attribute_types();
    env.tsconfig(
        json!({
            "strictTemplates": true,
            "strictInputTypes": true,
            "strictAttributeTypes": true
        }),
        None,
        None,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2);
    assert_eq!(
        top_level_message(&diags[0]),
        "Type 'string' is not assignable to type 'boolean'."
    );
    assert_eq!(
        top_level_message(&diags[1]),
        "Type 'string' is not assignable to type 'number'."
    );
}

#[test]
fn strict_attribute_types_should_produce_an_error_for_text_attributes_when_overall_strictness_is_enabled()
 {
    let env = setup_strict_attribute_types();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2);
    assert_eq!(
        top_level_message(&diags[0]),
        "Type 'string' is not assignable to type 'boolean'."
    );
    assert_eq!(
        top_level_message(&diags[1]),
        "Type 'string' is not assignable to type 'number'."
    );
}

#[test]
fn strict_attribute_types_should_not_produce_an_error_for_text_attributes_when_not_enabled() {
    let env = setup_strict_attribute_types();
    env.tsconfig(
        json!({
            "strictTemplates": true,
            "strictAttributeTypes": false,
            "strictInputTypes": true
        }),
        None,
        None,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

// ---- describe('strictDomEventTypes') ----

fn setup_strict_dom_event_types() -> NgtscTestEnvironment {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component, NgModule} from '@angular/core';

          @Component({
            selector: 'test',
            template: '<div (focus)="invalid; update($event)"></div>',
            standalone: false,
          })
          class TestCmp {
            update(data: string) {}
          }

          @NgModule({
            declarations: [TestCmp],
          })
          class Module {}
        "#,
    );
    env
}

#[test]
fn strict_dom_event_types_should_check_expressions_and_infer_type_of_event_when_enabled() {
    let env = setup_strict_dom_event_types();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictDomEventTypes": true }),
        None,
        None,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2);
    assert_eq!(
        top_level_message(&diags[0]),
        "Property 'invalid' does not exist on type 'TestCmp'."
    );
    assert_eq!(
        top_level_message(&diags[1]),
        "Argument of type 'FocusEvent' is not assignable to parameter of type 'string'."
    );
}

#[test]
fn strict_dom_event_types_should_check_expressions_and_infer_type_of_event_when_overall_strictness_is_enabled()
 {
    let env = setup_strict_dom_event_types();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2);
    assert_eq!(
        top_level_message(&diags[0]),
        "Property 'invalid' does not exist on type 'TestCmp'."
    );
    assert_eq!(
        top_level_message(&diags[1]),
        "Argument of type 'FocusEvent' is not assignable to parameter of type 'string'."
    );
}

#[test]
fn strict_dom_event_types_should_check_expressions_but_not_infer_type_of_event_when_not_enabled() {
    let env = setup_strict_dom_event_types();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictDomEventTypes": false }),
        None,
        None,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Property 'invalid' does not exist on type 'TestCmp'."
    );
}

// ---- describe('strictUnclaimedEventNames') ----

fn write_unclaimed_event_test_component(
    env: &NgtscTestEnvironment,
    template: &str,
    imports: &str,
    extra_metadata: &str,
) {
    env.write(
        "test.ts",
        &format!(
            r"
          import {{Component, CUSTOM_ELEMENTS_SCHEMA, Directive, EventEmitter, NO_ERRORS_SCHEMA, Output}} from '@angular/core';

          @Component({{
            selector: 'target-cmp',
            template: '',
          }})
          export class TargetCmp {{
            @Output() someOutput = new EventEmitter<string>();
            @Output('publicName') internalProp = new EventEmitter<string>();
          }}

          @Directive({{
            selector: '[some-dir]',
          }})
          export class SomeDir {{}}

          @Component({{
            selector: 'test',
            template: '{template}',
            imports: {imports},
            {extra_metadata}
          }})
          export class TestCmp {{
            handle(value: unknown) {{}}
          }}
        "
        ),
    );
}

fn expect_no_diagnostics(env: &NgtscTestEnvironment) {
    let msgs: Vec<String> = env
        .drive_diagnostics()
        .iter()
        .map(flatten_diagnostic_message_text)
        .collect();
    assert!(msgs.is_empty(), "Expected no diagnostics, got: {msgs:#?}");
}

#[test]
fn strict_unclaimed_event_names_should_report_events_matching_neither_an_output_nor_a_native_dom_event()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictUnclaimedEventNames": true }),
        None,
        None,
    );
    write_unclaimed_event_test_component(
        &env,
        "<target-cmp (someOutptu)=\"handle($event)\"></target-cmp>",
        "[TargetCmp]",
        "",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        flatten_diagnostic_message_text(&diags[0]).contains(
            "Event 'someOutptu' is not emitted by any directive applied to 'target-cmp' and it isn't a known native DOM event."
        )
    );
}

#[test]
fn strict_unclaimed_event_names_should_report_unclaimed_camel_case_events_on_elements_with_matched_directives()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictUnclaimedEventNames": true }),
        None,
        None,
    );
    write_unclaimed_event_test_component(
        &env,
        "<div some-dir (myEvent)=\"handle($event)\"></div>",
        "[SomeDir]",
        "",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        flatten_diagnostic_message_text(&diags[0]).contains(
            "Event 'myEvent' is not emitted by any directive applied to 'div' and it isn't a known native DOM event."
        )
    );
}

#[test]
fn strict_unclaimed_event_names_should_not_report_outputs_of_matched_directives() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictUnclaimedEventNames": true }),
        None,
        None,
    );
    write_unclaimed_event_test_component(
        &env,
        "<target-cmp (someOutput)=\"handle($event)\"></target-cmp>",
        "[TargetCmp]",
        "",
    );

    expect_no_diagnostics(&env);
}

#[test]
fn strict_unclaimed_event_names_should_not_report_native_dom_events() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictUnclaimedEventNames": true }),
        None,
        None,
    );
    write_unclaimed_event_test_component(
        &env,
        "<target-cmp (click)=\"handle($event)\"></target-cmp>",
        "[TargetCmp]",
        "",
    );

    expect_no_diagnostics(&env);
}

#[test]
fn strict_unclaimed_event_names_should_not_report_dash_separated_custom_events() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictUnclaimedEventNames": true }),
        None,
        None,
    );
    write_unclaimed_event_test_component(
        &env,
        "<target-cmp (my-custom-event)=\"handle($any($event))\"></target-cmp>",
        "[TargetCmp]",
        "",
    );

    expect_no_diagnostics(&env);
}

#[test]
fn strict_unclaimed_event_names_should_not_report_key_pseudo_events() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictUnclaimedEventNames": true }),
        None,
        None,
    );
    write_unclaimed_event_test_component(
        &env,
        "<target-cmp (keyup.ArrowDown)=\"handle($event)\"></target-cmp>",
        "[TargetCmp]",
        "",
    );

    expect_no_diagnostics(&env);
}

#[test]
fn strict_unclaimed_event_names_should_not_report_events_with_a_target_prefix() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictUnclaimedEventNames": true }),
        None,
        None,
    );
    write_unclaimed_event_test_component(
        &env,
        "<target-cmp (window:resize)=\"handle($event)\"></target-cmp>",
        "[TargetCmp]",
        "",
    );

    expect_no_diagnostics(&env);
}

#[test]
fn strict_unclaimed_event_names_should_not_report_events_on_elements_without_matched_directives() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictUnclaimedEventNames": true }),
        None,
        None,
    );
    write_unclaimed_event_test_component(
        &env,
        "<div (myEvent)=\"handle($any($event))\"></div>",
        "[]",
        "",
    );

    expect_no_diagnostics(&env);
}

#[test]
fn strict_unclaimed_event_names_should_report_output_typos_on_components_even_when_using_custom_elements_schema()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictUnclaimedEventNames": true }),
        None,
        None,
    );
    write_unclaimed_event_test_component(
        &env,
        "<target-cmp (someOutptu)=\"handle($any($event))\"></target-cmp>",
        "[TargetCmp]",
        "schemas: [CUSTOM_ELEMENTS_SCHEMA],",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        flatten_diagnostic_message_text(&diags[0]).contains(
            "Event 'someOutptu' is not emitted by any directive applied to 'target-cmp' and it isn't a known native DOM event."
        )
    );
}

#[test]
fn strict_unclaimed_event_names_should_not_report_events_on_elements_without_a_matched_component_when_using_custom_elements_schema()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictUnclaimedEventNames": true }),
        None,
        None,
    );
    write_unclaimed_event_test_component(
        &env,
        "<div some-dir (itemSelected)=\"handle($any($event))\"><my-web-component></my-web-component></div>",
        "[SomeDir]",
        "schemas: [CUSTOM_ELEMENTS_SCHEMA],",
    );

    expect_no_diagnostics(&env);
}

#[test]
fn strict_unclaimed_event_names_should_not_report_events_on_customized_built_in_elements_when_using_custom_elements_schema()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictUnclaimedEventNames": true }),
        None,
        None,
    );
    write_unclaimed_event_test_component(
        &env,
        "<button is=\"fancy-button\" some-dir (buttonCustomEvent)=\"handle($any($event))\"></button>",
        "[SomeDir]",
        "schemas: [CUSTOM_ELEMENTS_SCHEMA],",
    );

    expect_no_diagnostics(&env);
}

#[test]
fn strict_unclaimed_event_names_should_not_report_vendor_prefixed_native_events_with_camel_case_names()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictUnclaimedEventNames": true }),
        None,
        None,
    );
    write_unclaimed_event_test_component(
        &env,
        "<div some-dir (webkitAnimationEnd)=\"handle($event)\"></div>",
        "[SomeDir]",
        "",
    );

    expect_no_diagnostics(&env);
}

#[test]
fn strict_unclaimed_event_names_should_not_report_any_events_when_using_no_errors_schema() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictUnclaimedEventNames": true }),
        None,
        None,
    );
    write_unclaimed_event_test_component(
        &env,
        "<target-cmp (someOutptu)=\"handle($any($event))\"></target-cmp>",
        "[TargetCmp]",
        "schemas: [NO_ERRORS_SCHEMA],",
    );

    expect_no_diagnostics(&env);
}

#[test]
fn strict_unclaimed_event_names_should_not_report_unclaimed_events_when_explicitly_disabled() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictUnclaimedEventNames": false }),
        None,
        None,
    );
    write_unclaimed_event_test_component(
        &env,
        "<target-cmp (someOutptu)=\"handle($any($event))\"></target-cmp>",
        "[TargetCmp]",
        "",
    );

    expect_no_diagnostics(&env);
}

#[test]
fn strict_unclaimed_event_names_should_not_report_unclaimed_events_when_not_enabled() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    write_unclaimed_event_test_component(
        &env,
        "<target-cmp (someOutptu)=\"handle($any($event))\"></target-cmp>",
        "[TargetCmp]",
        "",
    );

    expect_no_diagnostics(&env);
}

#[test]
fn strict_unclaimed_event_names_should_not_report_the_public_name_of_an_aliased_output() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictUnclaimedEventNames": true }),
        None,
        None,
    );
    write_unclaimed_event_test_component(
        &env,
        "<target-cmp (publicName)=\"handle($event)\"></target-cmp>",
        "[TargetCmp]",
        "",
    );

    expect_no_diagnostics(&env);
}

#[test]
fn strict_unclaimed_event_names_should_report_the_internal_property_name_of_an_aliased_output() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictUnclaimedEventNames": true }),
        None,
        None,
    );
    write_unclaimed_event_test_component(
        &env,
        "<target-cmp (internalProp)=\"handle($event)\"></target-cmp>",
        "[TargetCmp]",
        "",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        flatten_diagnostic_message_text(&diags[0]).contains(
            "Event 'internalProp' is not emitted by any directive applied to 'target-cmp' and it isn't a known native DOM event."
        )
    );
}

#[test]
fn strict_unclaimed_event_names_should_report_camel_case_bubbling_custom_events_listened_to_via_event_delegation()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictUnclaimedEventNames": true }),
        None,
        None,
    );
    write_unclaimed_event_test_component(
        &env,
        "<div some-dir (cardSwipe)=\"handle($event)\"><button>Action</button></div>",
        "[SomeDir]",
        "",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        flatten_diagnostic_message_text(&diags[0]).contains(
            "Event 'cardSwipe' is not emitted by any directive applied to 'div' and it isn't a known native DOM event."
        )
    );
}

#[test]
fn strict_unclaimed_event_names_should_not_report_all_lowercase_unclaimed_events() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictUnclaimedEventNames": true }),
        None,
        None,
    );
    write_unclaimed_event_test_component(
        &env,
        "<target-cmp (someoutput)=\"handle($any($event))\"></target-cmp>",
        "[TargetCmp]",
        "",
    );

    expect_no_diagnostics(&env);
}
