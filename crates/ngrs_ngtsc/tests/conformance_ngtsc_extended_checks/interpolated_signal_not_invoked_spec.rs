// 1:1 port of `@angular/compiler-cli/src/ngtsc/typecheck/extended/test/checks/interpolated_signal_not_invoked/interpolated_signal_not_invoked_spec.ts`.

#![allow(dead_code, unused_imports, unused_macros)]

use ngrs_ngtsc::core::NgCompilerOptions;
use ngrs_ngtsc::diagnostics::{
    ErrorCode, ExtendedTemplateDiagnosticName, NgDiagnosticCategory, ng_error_code,
};
use ngrs_ngtsc::file_system::{absolute_from, get_source_file_or_error};
use ngrs_ngtsc::typecheck::api::TemplateDiagnostic;
use ngrs_ngtsc::typecheck::extended::checks::interpolated_signal_not_invoked::FACTORY as INTERPOLATED_SIGNAL_FACTORY;
use ngrs_ngtsc::typecheck::{ExtendedTemplateChecker, ExtendedTemplateCheckerImpl};
use pretty_assertions::assert_eq;

use crate::test_support::{
    TestDeclaration, TestDirective, TypeCheckingTarget, get_class, get_source_code_for_diagnostic,
    init_fs, setup,
};

fn run_single_cmp(template: &str, source: &str) -> Vec<TemplateDiagnostic> {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", template)
            .with_source(source),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[INTERPOLATED_SIGNAL_FACTORY],
        &opts,
    );
    extended_template_checker.get_diagnostics_for_component(&component)
}

macro_rules! function_instance_property_tests {
    ($mod_name:ident, $prop:literal) => {
        mod $mod_name {
            use ngrs_ngtsc::diagnostics::{ErrorCode, NgDiagnosticCategory, ng_error_code};
            use pretty_assertions::assert_eq;

            use super::{get_source_code_for_diagnostic, run_single_cmp};

            #[test]
            fn warns_when_not_invoked_signal_property_is_used_in_interpolation() {
                let diags = run_single_cmp(
                    &format!("<div>{{{{myObject.mySignal.{}}}}}</div>", $prop),
                    &format!(
                        r"
          import {{signal}} from '@angular/core';

          export class TestCmp {{
            myObject = {{ mySignal: signal<{{ {0}: string }}>({{ {0}: 'foo' }}) }};
          }}",
                        $prop
                    ),
                );
                assert_eq!(diags.len(), 1);
                assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
                assert_eq!(
                    diags[0].code,
                    ng_error_code(ErrorCode::InterpolatedSignalNotInvoked)
                );
                assert_eq!(get_source_code_for_diagnostic(&diags[0]), "mySignal");
            }

            #[test]
            fn does_not_warn_when_invoked_signal_property_is_used_in_interpolation() {
                let diags = run_single_cmp(
                    &format!("<div>{{{{mySignal().{}}}}}</div>", $prop),
                    &format!(
                        r"
            import {{signal}} from '@angular/core';

            export class TestCmp {{
              mySignal = signal<{{ {0}: string }}>({{ {0}: 'foo' }});
            }}",
                        $prop
                    ),
                );
                assert_eq!(diags.len(), 0);
            }

            #[test]
            fn does_not_warn_when_plain_object_property_is_used_in_interpolation() {
                let diags = run_single_cmp(
                    &format!("<div>{{{{myObject.{}}}}}</div>", $prop),
                    &format!(
                        r"
            import {{signal}} from '@angular/core';

            export class TestCmp {{
              myObject = {{ {0}: 'foo' }};
            }}",
                        $prop
                    ),
                );
                assert_eq!(diags.len(), 0);
            }

            #[test]
            fn warns_in_if_control_flow_negate_false() {
                let diags = run_single_cmp(
                    &format!("@if(myObject.mySignal.{}) {{ <div>Show</div> }}", $prop),
                    &format!(
                        r"
          import {{signal}} from '@angular/core';

          export class TestCmp {{
            myObject = {{ mySignal: signal<{{ {0}: string }}>({{ {0}: 'foo' }}) }};
          }}",
                        $prop
                    ),
                );
                assert_eq!(diags.len(), 1);
                assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
                assert_eq!(
                    diags[0].code,
                    ng_error_code(ErrorCode::InterpolatedSignalNotInvoked)
                );
                assert_eq!(get_source_code_for_diagnostic(&diags[0]), "mySignal");
            }

            #[test]
            fn warns_in_if_control_flow_negate_true() {
                let diags = run_single_cmp(
                    &format!("@if(!myObject.mySignal.{}) {{ <div>Show</div> }}", $prop),
                    &format!(
                        r"
          import {{signal}} from '@angular/core';

          export class TestCmp {{
            myObject = {{ mySignal: signal<{{ {0}: string }}>({{ {0}: 'foo' }}) }};
          }}",
                        $prop
                    ),
                );
                assert_eq!(diags.len(), 1);
                assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
                assert_eq!(
                    diags[0].code,
                    ng_error_code(ErrorCode::InterpolatedSignalNotInvoked)
                );
                assert_eq!(get_source_code_for_diagnostic(&diags[0]), "mySignal");
            }

            #[test]
            fn does_not_warn_invoked_in_if_control_flow_negate_false() {
                let diags = run_single_cmp(
                    &format!("@if(myObject.mySignal().{}) {{ <div>Show</div> }}", $prop),
                    &format!(
                        r"
          import {{signal}} from '@angular/core';

          export class TestCmp {{
            myObject = {{ mySignal: signal<{{ {0}: string }}>({{ {0}: 'foo' }}) }};
          }}",
                        $prop
                    ),
                );
                assert_eq!(diags.len(), 0);
            }

            #[test]
            fn does_not_warn_invoked_in_if_control_flow_negate_true() {
                let diags = run_single_cmp(
                    &format!("@if(!myObject.mySignal().{}) {{ <div>Show</div> }}", $prop),
                    &format!(
                        r"
          import {{signal}} from '@angular/core';

          export class TestCmp {{
            myObject = {{ mySignal: signal<{{ {0}: string }}>({{ {0}: 'foo' }}) }};
          }}",
                        $prop
                    ),
                );
                assert_eq!(diags.len(), 0);
            }

            #[test]
            fn warns_in_switch_control_flow_negate_false() {
                let diags = run_single_cmp(
                    &format!("@switch(myObject.mySignal.{}) {{ }}", $prop),
                    &format!(
                        r"
          import {{signal}} from '@angular/core';

          export class TestCmp {{
            myObject = {{ mySignal: signal<{{ {0}: string }}>({{ {0}: 'foo' }}) }};
          }}",
                        $prop
                    ),
                );
                assert_eq!(diags.len(), 1);
                assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
                assert_eq!(
                    diags[0].code,
                    ng_error_code(ErrorCode::InterpolatedSignalNotInvoked)
                );
                assert_eq!(get_source_code_for_diagnostic(&diags[0]), "mySignal");
            }

            #[test]
            fn warns_in_switch_control_flow_negate_true() {
                let diags = run_single_cmp(
                    &format!("@switch(!myObject.mySignal.{}) {{ }}", $prop),
                    &format!(
                        r"
          import {{signal}} from '@angular/core';

          export class TestCmp {{
            myObject = {{ mySignal: signal<{{ {0}: string }}>({{ {0}: 'foo' }}) }};
          }}",
                        $prop
                    ),
                );
                assert_eq!(diags.len(), 1);
                assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
                assert_eq!(
                    diags[0].code,
                    ng_error_code(ErrorCode::InterpolatedSignalNotInvoked)
                );
                assert_eq!(get_source_code_for_diagnostic(&diags[0]), "mySignal");
            }

            #[test]
            fn does_not_warn_invoked_in_switch_control_flow_negate_false() {
                let diags = run_single_cmp(
                    &format!("@switch(myObject.mySignal().{}) {{ }}", $prop),
                    &format!(
                        r"
          import {{signal}} from '@angular/core';

          export class TestCmp {{
            myObject = {{ mySignal: signal<{{ {0}: string }}>({{ {0}: 'foo' }}) }};
          }}",
                        $prop
                    ),
                );
                assert_eq!(diags.len(), 0);
            }

            #[test]
            fn does_not_warn_invoked_in_switch_control_flow_negate_true() {
                let diags = run_single_cmp(
                    &format!("@switch(!myObject.mySignal().{}) {{ }}", $prop),
                    &format!(
                        r"
          import {{signal}} from '@angular/core';

          export class TestCmp {{
            myObject = {{ mySignal: signal<{{ {0}: string }}>({{ {0}: 'foo' }}) }};
          }}",
                        $prop
                    ),
                );
                assert_eq!(diags.len(), 0);
            }
        }
    };
}

select_interpolated_signal_shard!(
    {
#[test]
fn binds_the_error_code_to_its_extended_template_diagnostic_name() {
    assert_eq!(
        INTERPOLATED_SIGNAL_FACTORY.code,
        ErrorCode::InterpolatedSignalNotInvoked
    );
    assert_eq!(
        INTERPOLATED_SIGNAL_FACTORY.name,
        ExtendedTemplateDiagnosticName::InterpolatedSignalNotInvoked
    );
}

#[test]
fn should_not_produce_a_warning_when_a_signal_getter_is_invoked() {
    let diags = run_single_cmp(
        "<div>{{ mySignal() }}</div>",
        r"
          import {signal} from '@angular/core';

          export class TestCmp {
            mySignal = signal(0);
          }",
    );
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_produce_a_warning_when_a_signal_is_not_invoked_in_an_svg_ng_template() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_declarations(vec![TestDeclaration::Directive(
                TestDirective::new("TestDir", Some("[dir]")).with_input("myInput", "myInput"),
            )])
            .with_template(
                "TestCmp",
                r#"<svg><ng-template dir myInput="{{mySignal}}"></ng-template></svg>"#,
            )
            .with_source(
                r"
          import {signal} from '@angular/core';

          export class TestDir {
            myInput: any;
          }

          export class TestCmp {
            mySignal = signal<number>(0);
          }",
            ),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[INTERPOLATED_SIGNAL_FACTORY],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::InterpolatedSignalNotInvoked)
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "mySignal");
}

#[test]
fn should_produce_a_warning_when_a_signal_is_not_invoked() {
    let diags = run_single_cmp(
        "<div>{{ mySignal1 }} {{ mySignal2 }} {{ !mySignal3 }}</div>",
        r"
          import {signal, Signal} from '@angular/core';

          export class TestCmp {
            mySignal1 = signal<number>(0);
            mySignal2: Signal<number>;
            mySignal3 = signal<number>(0);
          }",
    );
    assert_eq!(diags.len(), 3);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::InterpolatedSignalNotInvoked)
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "mySignal1");
    assert_eq!(get_source_code_for_diagnostic(&diags[1]), "mySignal2");
    assert_eq!(get_source_code_for_diagnostic(&diags[2]), "mySignal3");
}

#[test]
fn should_produce_a_warning_when_a_readonly_signal_is_not_invoked() {
    let diags = run_single_cmp(
        "<div>{{ count }} {{ fromPrivate }} {{ fromEsPrivate }}</div>",
        r"
          import {signal} from '@angular/core';

          export class TestCmp {
            private readonly _count = signal(0);
            #esPrivateCount = signal(0);
            count = signal(0).asReadonly();
            readonly fromPrivate = this._count.asReadonly();
            readonly fromEsPrivate = this.#esPrivateCount.asReadonly();
          }",
    );
    assert_eq!(diags.len(), 3);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::InterpolatedSignalNotInvoked)
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "count");
    assert_eq!(get_source_code_for_diagnostic(&diags[1]), "fromPrivate");
    assert_eq!(get_source_code_for_diagnostic(&diags[2]), "fromEsPrivate");
}

#[test]
fn should_not_produce_a_warning_when_a_nullable_union_signal_initialized_with_signal_is_guarded_in_if()
{
    let diags = run_single_cmp(
        "@if (maybeSig) { {{ maybeSig() }} }",
        r"
          import {Signal, signal} from '@angular/core';

          export class TestCmp {
            maybeSig: Signal<string> | null = signal('a');
          }",
    );
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_produce_a_warning_when_a_computed_signal_is_not_invoked() {
    let diags = run_single_cmp(
        "<div>{{ mySignal2 }}</div>",
        r"
          import {signal, computed} from '@angular/core';

          export class TestCmp {
            mySignal1 = signal<number>(0);
            mySignal2 = computed(() => mySignal() * 2);
          }",
    );
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::InterpolatedSignalNotInvoked)
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "mySignal2");
}

#[test]
fn should_produce_a_warning_when_an_input_signal_is_not_invoked() {
    let diags = run_single_cmp(
        "<div>{{ myInput }}</div>",
        r"
          import {input} from '@angular/core';

          export class TestCmp {
            myInput = input(0);
          }",
    );
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::InterpolatedSignalNotInvoked)
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "myInput");
}

#[test]
fn should_produce_a_warning_when_a_required_input_signal_is_not_invoked() {
    let diags = run_single_cmp(
        "<div>{{ myRequiredInput }}</div>",
        r"
          import {input} from '@angular/core';

          export class TestCmp {
            myRequiredInput = input.required(0);
          }",
    );
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::InterpolatedSignalNotInvoked)
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "myRequiredInput");
}

#[test]
fn should_produce_a_warning_when_a_model_signal_is_not_invoked() {
    let diags = run_single_cmp(
        "<div>{{ myModel }}</div>",
        r"
          import {model} from '@angular/core';

          export class TestCmp {
            myModel = model(0);
          }",
    );
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::InterpolatedSignalNotInvoked)
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "myModel");
}

#[test]
fn should_produce_a_warning_when_a_required_model_signal_is_not_invoked() {
    let diags = run_single_cmp(
        "<div>{{ myRequiredModel }}</div>",
        r"
          import {model} from '@angular/core';

          export class TestCmp {
            myRequiredModel = model.required(0);
          }",
    );
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::InterpolatedSignalNotInvoked)
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "myRequiredModel");
}

#[test]
fn should_not_produce_a_warning_when_a_signal_is_not_invoked_in_a_banana_in_box_binding() {
    let diags = run_single_cmp(
        r#"<div [(value)]="signal">{{ myRequiredModel }}</div>"#,
        r"
          import {signal} from '@angular/core';

          export class TestCmp {
            mySignal = signal(0);
          }",
    );
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_not_produce_a_warning_when_a_signal_is_not_invoked_in_an_input_binding_as_they_are_skipped()
{
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", r#"<div dir [myInput]="mySignal"></div>"#)
            .with_source(
                r"
          import {signal, input} from '@angular/core';

          export class TestDir {
            myInput = input.required();
          }
          export class TestCmp {
            mySignal = signal(0);
          }",
            )
            .with_declarations(vec![TestDeclaration::Directive(
                TestDirective::new("TestDir", Some("[dir]"))
                    .with_signal_input("myInput", "myInput", true),
            )]),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[INTERPOLATED_SIGNAL_FACTORY],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_not_produce_a_warning_when_a_signal_is_not_invoked_in_a_property_binding_on_a_foreign_component()
{
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template(
                "TestCmp",
                r#"<FancyButton [disabled]="mySignal"></FancyButton>"#,
            )
            .with_source(
                r"
          import {signal} from '@angular/core';

          export function FancyButton() {}

          export class TestCmp {
            mySignal = signal(false);
          }",
            )
            .with_foreign_components(vec!["FancyButton"]),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[INTERPOLATED_SIGNAL_FACTORY],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_produce_a_warning_when_a_signal_in_a_nested_property_read_is_not_invoked() {
    let diags = run_single_cmp(
        "<div>{{ obj.nested.prop.signal }}</div>",
        r"
          import {signal} from '@angular/core';

          export class TestCmp {
            obj = {
              nested: {
                prop: {
                  signal: signal<number>(0)
                }
              }
            }
          }",
    );
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::InterpolatedSignalNotInvoked)
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "signal");
}

#[test]
fn should_not_produce_a_warning_when_model_signals_are_invoked() {
    let diags = run_single_cmp(
        "<div>{{ myModel() }} - {{ myRequiredModel() }}</div>",
        r"
          import {model} from '@angular/core';

          export class TestCmp {
            myModel = model(0);
            myRequiredModel = model.required(0);
          }",
    );
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_not_produce_a_warning_when_a_computed_signal_is_invoked() {
    let diags = run_single_cmp(
        "<div>{{ mySignal2() }}</div>",
        r"
          import {signal, computed} from '@angular/core';

          export class TestCmp {
            mySignal1 = signal<number>(0);
            mySignal2 = computed(() => mySignal() * 2);
          }",
    );
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_not_produce_a_warning_when_input_signals_are_invoked() {
    let diags = run_single_cmp(
        "<div>{{ myInput() }} - {{ myRequiredInput() }}</div>",
        r"
          import {input} from '@angular/core';

          export class TestCmp {
            myInput = input(0);
            myRequiredInput = input.required(0);
          }",
    );
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_produce_a_warning_when_signal_is_not_invoked_on_interpolated_binding() {
    let diags = run_single_cmp(
        r#"<div id="{{mySignal}}"></div>"#,
        r"
          import {signal} from '@angular/core';

          export class TestCmp {
            mySignal = signal<number>(0);
          }",
    );
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::InterpolatedSignalNotInvoked)
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "mySignal");
}

#[test]
fn should_not_produce_a_warning_when_signal_is_invoked_on_interpolated_binding() {
    let diags = run_single_cmp(
        r#"<div id="{{mySignal()}}"></div>"#,
        r"
          import {signal} from '@angular/core';

          export class TestCmp {
            mySignal = signal<number>(0);
          }",
    );
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_produce_a_warning_when_signal_is_not_invoked_in_attribute_binding_interpolation() {
    let diags = run_single_cmp(
        r#"<div attr.id="my-{{mySignal}}-item"></div>"#,
        r"
          import {signal} from '@angular/core';

          export class TestCmp {
            mySignal = signal<number>(0);
          }",
    );
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::InterpolatedSignalNotInvoked)
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "mySignal");
}

#[test]
fn should_not_produce_a_warning_when_signal_is_invoked_in_attribute_binding_interpolation() {
    let diags = run_single_cmp(
        r#"<div attr.id="my-{{mySignal()}}-item"></div>"#,
        r"
          import {signal} from '@angular/core';

          export class TestCmp {
            mySignal = signal<number>(0);
          }",
    );
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_produce_a_warning_when_nested_signal_is_not_invoked_on_interpolated_binding() {
    let diags = run_single_cmp(
        r#"<div id="{{myObject.myObject2.myNestedSignal}}"></div>"#,
        r"
          import {signal} from '@angular/core';

          export class TestCmp {
            myObject = {myObject2: {myNestedSignal: signal<number>(0)}};
          }",
    );
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::InterpolatedSignalNotInvoked)
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "myNestedSignal");
}

#[test]
fn should_produce_a_warning_if_the_template_contains_a_directive_with_the_same_input_name_but_on_a_different_node()
{
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template(
                "TestCmp",
                r#"
          <!-- The below "myInput" binding should be ignored, as it corresponds with TestDir -->
          <div dir [myInput]="dirSignal"></div>

          <!-- The below "myInput" binding should be reported, as it does not correspond with TestDir -->
          <div [myInput]="divSignal"></div>

          <!-- The below "myInput" binding applies to the "div" element so it should be reported -->
          <div *dir [myInput]="structuralSignal"></div>
          "#,
            )
            .with_source(
                r"
          import {signal, input} from '@angular/core';

          export class TestDir {
            myInput = input.required();
          }
          export class TestCmp {
            dirSignal = signal(0);
            divSignal = signal(0);
            structuralSignal = signal(0);
          }",
            )
            .with_declarations(vec![TestDeclaration::Directive(
                TestDirective::new("TestDir", Some("[dir]"))
                    .with_signal_input("myInput", "myInput", true),
            )]),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[INTERPOLATED_SIGNAL_FACTORY],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 2);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::InterpolatedSignalNotInvoked)
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "divSignal");
    assert_eq!(diags[1].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[1].code,
        ng_error_code(ErrorCode::InterpolatedSignalNotInvoked)
    );
    assert_eq!(
        get_source_code_for_diagnostic(&diags[1]),
        "structuralSignal"
    );
}

macro_rules! binding_kind_tests {
    ($mod_name:ident, $binding:literal) => {
        mod $mod_name {
            use ngrs_ngtsc::diagnostics::{ErrorCode, NgDiagnosticCategory, ng_error_code};
            use pretty_assertions::assert_eq;

            use super::{get_source_code_for_diagnostic, run_single_cmp};

            #[test]
            fn warns_when_signal_isnt_invoked() {
                let diags = run_single_cmp(
                    &format!(
                        "<div [{}]=\"{}\"></div>\n<div [{}]=\"{}\"></div>",
                        $binding, "mySignal", $binding, "!negatedSignal"
                    ),
                    r"
          import {signal} from '@angular/core';

          export class TestCmp {
            mySignal = signal<number>(0);
            negatedSignal = signal<number>(0);
          }",
                );
                assert_eq!(diags.len(), 2);
                assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
                assert_eq!(
                    diags[0].code,
                    ng_error_code(ErrorCode::InterpolatedSignalNotInvoked)
                );
                assert_eq!(get_source_code_for_diagnostic(&diags[0]), "mySignal");
                assert_eq!(get_source_code_for_diagnostic(&diags[1]), "negatedSignal");
            }

            #[test]
            fn does_not_warn_when_signal_is_invoked() {
                let diags = run_single_cmp(
                    &format!(
                        "<div [{}]=\"{}\"></div>\n<div [{}]=\"{}\"></div>",
                        $binding, "mySignal()", $binding, "!negatedSignal()"
                    ),
                    r"
          import {signal} from '@angular/core';

          export class TestCmp {
            mySignal = signal<number>(0);
            negatedSignal = signal<number>(0);
          }",
                );
                assert_eq!(diags.len(), 0);
            }
        }
    };
}

binding_kind_tests!(dom_property_binding, "id");
binding_kind_tests!(class_binding, "class.green");
binding_kind_tests!(style_binding, "style.width");
binding_kind_tests!(attribute_binding, "attr.role");
binding_kind_tests!(animation_binding, "@triggerName");

#[test]
fn should_produce_a_warning_when_a_signal_is_not_invoked_in_a_conditional_style_binding_branch() {
    let diags = run_single_cmp(
        r#"<div [style.width]="width() ? 1 : width"></div>"#,
        r"
          import {signal} from '@angular/core';

          export class TestCmp {
            width = signal<number>(0);
          }",
    );
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::InterpolatedSignalNotInvoked)
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "width");
}

#[test]
fn should_produce_a_warning_when_a_signal_is_not_invoked_in_a_parenthesized_style_binding_expression()
{
    let diags = run_single_cmp(
        r#"<div [style.width]="(width)"></div>"#,
        r"
          import {signal} from '@angular/core';

          export class TestCmp {
            width = signal<number>(0);
          }",
    );
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::InterpolatedSignalNotInvoked)
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "width");
}

#[test]
fn should_produce_a_warning_when_a_signal_is_not_invoked_in_a_non_null_asserted_style_binding_expression()
{
    let diags = run_single_cmp(
        r#"<div [style.width]="width!"></div>"#,
        r"
          import {signal} from '@angular/core';

          export class TestCmp {
            width = signal<number>(0);
          }",
    );
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::InterpolatedSignalNotInvoked)
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "width");
}

#[test]
fn should_produce_a_warning_when_a_signal_is_not_invoked_in_a_prefixed_not_property_binding_expression()
{
    let diags = run_single_cmp(
        r#"<button [disabled]="!isEnabled"></button>"#,
        r"
          import {signal} from '@angular/core';

          export class TestCmp {
            isEnabled = signal<boolean>(true);
          }",
    );
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::InterpolatedSignalNotInvoked)
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "isEnabled");
}

#[test]
fn should_not_produce_a_warning_with_other_signal_type() {
    let diags = run_single_cmp(
        "<div>{{ mySignal }} {{ mySignal2 }}</div>",
        r"
          import {signal} from '@not-angular/core';

          export class TestCmp {
            mySignal = signal(0);
            mySignal2 = signal(2);
          }",
    );
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_not_produce_a_warning_when_signal_is_an_arg() {
    let diags = run_single_cmp(
        "<div>{{ foo(mySignal) }} </div>",
        r"
          import {signal} from '@angular/core';

          export class TestCmp {
            mySignal = signal(0);

            foo(signal: Signal) {
              return 'foo'
            }
          }
          ",
    );
    assert_eq!(diags.len(), 0);
}

function_instance_property_tests!(fn_prop_name, "name");
    },
    {
function_instance_property_tests!(fn_prop_length, "length");
function_instance_property_tests!(fn_prop_prototype, "prototype");
function_instance_property_tests!(fn_prop_set, "set");
function_instance_property_tests!(fn_prop_update, "update");
function_instance_property_tests!(fn_prop_as_readonly, "asReadonly");
    },
    {
mod let_declarations {
    use ngrs_ngtsc::diagnostics::{ErrorCode, NgDiagnosticCategory, ng_error_code};
    use pretty_assertions::assert_eq;

    use super::{get_source_code_for_diagnostic, run_single_cmp};

    #[test]
    fn should_produce_a_warning_when_a_signal_aliased_via_let_is_not_invoked_in_interpolation() {
        let diags = run_single_cmp(
            "@let mySignal2 = mySignal; <div>{{ mySignal2 }}</div>",
            r"
            import {signal} from '@angular/core';

            export class TestCmp {
              mySignal = signal(0);
            }",
        );
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
        assert_eq!(
            diags[0].code,
            ng_error_code(ErrorCode::InterpolatedSignalNotInvoked)
        );
        assert_eq!(get_source_code_for_diagnostic(&diags[0]), "mySignal2");
    }

    #[test]
    fn should_not_produce_a_warning_when_a_signal_aliased_via_let_is_invoked() {
        let diags = run_single_cmp(
            "@let mySignal2 = mySignal; <div>{{ mySignal2() }}</div>",
            r"
            import {signal} from '@angular/core';

            export class TestCmp {
              mySignal = signal(0);
            }",
        );
        assert_eq!(diags.len(), 0);
    }

    #[test]
    fn should_not_produce_a_warning_when_a_signal_is_aliased_via_let_without_being_interpolated() {
        let diags = run_single_cmp(
            "@let mySignal2 = mySignal;",
            r"
            import {signal} from '@angular/core';

            export class TestCmp {
              mySignal = signal(0);
            }",
        );
        assert_eq!(diags.len(), 0);
    }

    #[test]
    fn should_produce_a_warning_when_a_signal_aliased_via_let_is_used_in_if() {
        let diags = run_single_cmp(
            "@let mySignal2 = mySignal; @if (mySignal2) { <div>visible</div> }",
            r"
            import {signal} from '@angular/core';

            export class TestCmp {
              mySignal = signal(true);
            }",
        );
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
        assert_eq!(
            diags[0].code,
            ng_error_code(ErrorCode::InterpolatedSignalNotInvoked)
        );
        assert_eq!(get_source_code_for_diagnostic(&diags[0]), "mySignal2");
    }

    #[test]
    fn should_produce_a_warning_when_a_signal_aliased_via_let_is_used_in_a_bound_attribute() {
        let diags = run_single_cmp(
            r#"@let mySignal2 = mySignal; <div [title]="mySignal2"></div>"#,
            r"
            import {signal} from '@angular/core';

            export class TestCmp {
              mySignal = signal('hello');
            }",
        );
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
        assert_eq!(
            diags[0].code,
            ng_error_code(ErrorCode::InterpolatedSignalNotInvoked)
        );
        assert_eq!(get_source_code_for_diagnostic(&diags[0]), "mySignal2");
    }

    #[test]
    fn should_produce_a_warning_when_an_instance_property_of_a_signal_aliased_via_let_is_accessed_in_interpolation()
    {
        let diags = run_single_cmp(
            "@let mySignal2 = mySignal; <div>{{ mySignal2.name }}</div>",
            r"
            import {signal} from '@angular/core';

            export class TestCmp {
              mySignal = signal(0);
            }",
        );
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
        assert_eq!(
            diags[0].code,
            ng_error_code(ErrorCode::InterpolatedSignalNotInvoked)
        );
        assert_eq!(get_source_code_for_diagnostic(&diags[0]), "mySignal2");
    }
}

mod inherited_signals {
    #![allow(dead_code, unused_imports, unused_macros)]

use ngrs_ngtsc::core::NgCompilerOptions;
    use ngrs_ngtsc::diagnostics::{ErrorCode, NgDiagnosticCategory, ng_error_code};
    use ngrs_ngtsc::file_system::{absolute_from, get_source_file_or_error};
    use ngrs_ngtsc::typecheck::{ExtendedTemplateChecker, ExtendedTemplateCheckerImpl};
    use pretty_assertions::assert_eq;

    use super::{
        INTERPOLATED_SIGNAL_FACTORY, TypeCheckingTarget, get_class, get_source_code_for_diagnostic,
        init_fs, run_single_cmp, setup,
    };

    #[test]
    fn should_produce_a_warning_when_an_inherited_signal_from_a_base_class_is_not_invoked() {
        let diags = run_single_cmp(
            "<div>{{ baseSignal }} {{ invokedSignal() }}</div>",
            r"
            import {signal} from '@angular/core';

            class BaseCmp {
              protected baseSignal = signal('hello');
              protected invokedSignal = signal('world');
            }

            export class TestCmp extends BaseCmp {}",
        );
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
        assert_eq!(
            diags[0].code,
            ng_error_code(ErrorCode::InterpolatedSignalNotInvoked)
        );
        assert_eq!(get_source_code_for_diagnostic(&diags[0]), "baseSignal");
    }

    #[test]
    fn should_produce_warnings_for_signals_inherited_across_ts_and_dts_base_classes() {
        init_fs();
        let dts_file = absolute_from("/base.d.ts");
        let mid_file = absolute_from("/mid.ts");
        let main_file = absolute_from("/main.ts");
        let (program, mut template_type_checker) = setup(vec![
            TypeCheckingTarget::new(dts_file).with_source(
                r"
            import {Signal} from '@angular/core';

            export declare class DtsBase {
              dtsSignal: Signal<string>;
            }",
            ),
            TypeCheckingTarget::new(mid_file).with_source(
                r"
            import {computed} from '@angular/core';
            import {DtsBase} from './base';

            export class MidBase extends DtsBase {
              midSignal = computed(() => this.dtsSignal().length);
            }",
            ),
            TypeCheckingTarget::new(main_file.clone())
                .with_template("TestCmp", "<div>{{ dtsSignal }} {{ midSignal }}</div>")
                .with_source(
                    r"
            import {MidBase} from './mid';

            export class TestCmp extends MidBase {}",
                ),
        ]);
        let sf = get_source_file_or_error(program, &main_file).expect("source file");
        let component = get_class(sf, "TestCmp");
        let opts = NgCompilerOptions::default();
        let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
            &mut *template_type_checker,
            &[INTERPOLATED_SIGNAL_FACTORY],
            &opts,
        );
        let diags = extended_template_checker.get_diagnostics_for_component(&component);
        assert_eq!(diags.len(), 2);
        assert_eq!(
            diags[0].code,
            ng_error_code(ErrorCode::InterpolatedSignalNotInvoked)
        );
        assert_eq!(get_source_code_for_diagnostic(&diags[0]), "dtsSignal");
        assert_eq!(
            diags[1].code,
            ng_error_code(ErrorCode::InterpolatedSignalNotInvoked)
        );
        assert_eq!(get_source_code_for_diagnostic(&diags[1]), "midSignal");
    }

    #[test]
    fn should_not_produce_a_warning_when_an_inherited_signal_is_overridden_by_a_non_signal_property()
    {
        let diags = run_single_cmp(
            "<div>{{ value }}</div>",
            r"
            import {signal} from '@angular/core';

            class BaseCmp {
              value = signal(0);
            }

            export class TestCmp extends BaseCmp {
              override value: any = 42;
            }",
        );
        assert_eq!(diags.len(), 0);
    }
}
    }
);
