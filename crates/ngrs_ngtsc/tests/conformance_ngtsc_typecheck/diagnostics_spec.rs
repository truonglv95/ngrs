// 1:1 port of `@angular/compiler-cli/src/ngtsc/typecheck/test/diagnostics_spec.ts`.

#![allow(dead_code, unused_imports, unused_macros)]

use ngrs_compiler::typecheck::api::{TemplateGuardMeta, TemplateGuardType};
use ngrs_ngtsc::file_system::absolute_from;
use ngrs_ngtsc::typecheck::{
    reset_parse_template_as_source_file_for_test, set_parse_template_as_source_file_for_test,
};
use pretty_assertions::assert_eq;
use tsrs_core::{CompilerOptions, Tristate};

use crate::test_support::{
    TestDeclaration, TestDirective, TestHostDirective, TestPipe, all_enabled_config, diagnose,
    ng_for_declaration, ng_for_type_check_target, ng_if_declaration, ng_if_dts,
};

fn ng_for_dts_file() -> Vec<(ngrs_ngtsc::file_system::AbsoluteFsPath, String)> {
    let t = ng_for_type_check_target();
    vec![(t.file_name, t.source.unwrap())]
}

fn ng_if_dts_file() -> Vec<(ngrs_ngtsc::file_system::AbsoluteFsPath, String)> {
    let t = ng_if_dts();
    vec![(t.file_name, t.source.unwrap())]
}

struct ResetParseHookGuard;
impl Drop for ResetParseHookGuard {
    fn drop(&mut self) {
        reset_parse_template_as_source_file_for_test();
    }
}

// `arrow functions`

select_diagnostics_shard!(
    {
#[test]
fn should_report_duplicate_arrow_function_parameter_names() {
    let messages = diagnose(
        r#"<div (click)="takes((a, a) => a)"></div>"#,
        r"
          class TestComponent {
            takes(fn: (a: number, b: number) => number) {}
          }",
        None,
        Vec::new(),
        None,
        None,
    );
    assert_eq!(
        messages,
        vec![
            "TestComponent.html(1, 22): Duplicate identifier 'a'.".to_owned(),
            "TestComponent.html(1, 25): Duplicate identifier 'a'.".to_owned(),
        ]
    );
}

#[test]
fn should_not_report_unused_arrow_function_parameters() {
    let messages = diagnose(
        r#"<div (click)="takes((prev) => 1)"></div>"#,
        r"
          class TestComponent {
            takes(fn: (value: number) => number) {}
          }",
        Some(Vec::new()),
        Vec::new(),
        None,
        Some(CompilerOptions {
            no_unused_locals: Tristate::True,
            no_unused_parameters: Tristate::True,
            ..CompilerOptions::default()
        }),
    );
    assert_eq!(messages, Vec::<String>::new());
}

// `template diagnostics`

#[test]
fn works_for_directive_bindings() {
    let messages = diagnose(
        r#"<div dir [input]="person.name"></div>"#,
        r"
        class Dir {
          input: number;
        }
        class TestComponent {
          person: {
            name: string;
          };
        }",
        Some(vec![TestDeclaration::Directive(
            TestDirective::new("Dir", Some("[dir]"))
                .export_as(vec!["dir"])
                .with_input("input", "input"),
        )]),
        Vec::new(),
        None,
        None,
    );
    assert_eq!(
        messages,
        vec!["TestComponent.html(1, 11): Type 'string' is not assignable to type 'number'.".to_owned()]
    );
}

#[test]
fn infers_type_of_template_variables() {
    let messages = diagnose(
        r#"<div *ngFor="let person of persons; let idx=index">{{ render(idx) }}</div>"#,
        r"
        class TestComponent {
          persons: {}[];

          render(input: string): string { return input; }
        }",
        Some(vec![ng_for_declaration()]),
        ng_for_dts_file(),
        None,
        None,
    );
    assert_eq!(
        messages,
        vec![
            "TestComponent.html(1, 62): Argument of type 'number' is not assignable to parameter of type 'string'.".to_owned()
        ]
    );
}

#[test]
fn infers_any_type_when_generic_type_inference_fails() {
    let messages = diagnose(
        r#"<div *ngFor="let person of persons;">{{ render(person.namme) }}</div>"#,
        r"
        class TestComponent {
          persons: any;

          render(input: string): string { return input; }
        }",
        Some(vec![ng_for_declaration()]),
        ng_for_dts_file(),
        None,
        None,
    );
    assert_eq!(messages, Vec::<String>::new());
}

#[test]
fn infers_type_of_element_references() {
    let messages = diagnose(
        r"<div dir #el>{{ render(el) }}</div>",
        r"
        class Dir {
          value: number;
        }
        class TestComponent {
          render(input: string): string { return input; }
        }",
        Some(vec![TestDeclaration::Directive(
            TestDirective::new("Dir", Some("[dir]")).export_as(vec!["dir"]),
        )]),
        Vec::new(),
        None,
        None,
    );
    assert_eq!(
        messages,
        vec![
            "TestComponent.html(1, 24): Argument of type 'HTMLDivElement' is not assignable to parameter of type 'string'.".to_owned()
        ]
    );
}

#[test]
fn infers_type_of_directive_references() {
    let messages = diagnose(
        r#"<div dir #dir="dir">{{ render(dir) }}</div>"#,
        r"
        class Dir {
          value: number;
        }
        class TestComponent {
          render(input: string): string { return input; }
        }",
        Some(vec![TestDeclaration::Directive(
            TestDirective::new("Dir", Some("[dir]")).export_as(vec!["dir"]),
        )]),
        Vec::new(),
        None,
        None,
    );
    assert_eq!(
        messages,
        vec![
            "TestComponent.html(1, 31): Argument of type 'Dir' is not assignable to parameter of type 'string'.".to_owned()
        ]
    );
}

#[test]
fn infers_template_ref_any_for_ng_template_references() {
    let messages = diagnose(
        r"<ng-template #tmpl>{{ render(tmpl) }}</ng-template>",
        r"
      class TestComponent {
        render(input: string): string { return input; }
      }",
        None,
        Vec::new(),
        None,
        None,
    );
    assert_eq!(
        messages,
        vec![
            "TestComponent.html(1, 30): Argument of type 'TemplateRef<any>' is not assignable to parameter of type 'string'.".to_owned()
        ]
    );
}

#[test]
fn infers_type_of_template_context() {
    let messages = diagnose(
        r#"<div *ngFor="let person of persons">{{ person.namme }}</div>"#,
        r"
        class TestComponent {
          persons: {
            name: string;
          }[];
        }",
        Some(vec![ng_for_declaration()]),
        ng_for_dts_file(),
        None,
        None,
    );
    assert_eq!(
        messages,
        vec![
            "TestComponent.html(1, 47): Property 'namme' does not exist on type '{ name: string; }'. Did you mean 'name'?".to_owned()
        ]
    );
}

#[test]
fn interprets_interpolation_as_strings() {
    let messages = diagnose(
        r#"<blockquote title="{{ person }}"></blockquote>"#,
        r"
      class TestComponent {
        person: {};
      }",
        None,
        Vec::new(),
        None,
        None,
    );
    assert_eq!(messages, Vec::<String>::new());
}

#[test]
fn checks_bindings_to_regular_element() {
    let mut messages = diagnose(
        r#"<img [srcc]="src" [height]="heihgt">"#,
        r"
      class TestComponent {
        src: string;
        height: number;
      }",
        None,
        Vec::new(),
        None,
        None,
    );
    messages.sort();
    assert_eq!(messages.len(), 2);
    assert_eq!(
        messages[0],
        "TestComponent.html(1, 29): Property 'heihgt' does not exist on type 'TestComponent'. Did you mean 'height'?"
    );
    assert!(
        messages[1].contains(
            "TestComponent.html(1, 6): Can't bind to 'srcc' since it isn't a known property of 'img'."
        ),
        "got: {}",
        messages[1]
    );
}

#[test]
fn should_disallow_binding_to_event_properties_starting_with_on() {
    let messages = diagnose(
        r#"<div [onclick]="handler"></div>"#,
        r"
      class TestComponent {
        handler: any;
      }",
        None,
        Vec::new(),
        None,
        None,
    );
    assert_eq!(messages.len(), 1);
    assert!(
        messages[0].contains(
            "TestComponent.html(1, 6): Binding to event property 'onclick' is disallowed for security reasons, please use (click)=...\nIf 'onclick' is a directive input, make sure the directive is imported by the current module."
        ),
        "got: {}",
        messages[0]
    );
}

#[test]
fn checks_text_attributes_that_are_consumed_by_bindings_with_literal_string_types() {
    let messages = diagnose(
        r#"<div dir mode="drak"></div><div dir mode="light"></div>"#,
        r"
        class Dir {
          mode: 'dark'|'light';
        }
        class TestComponent {}",
        Some(vec![TestDeclaration::Directive(
            TestDirective::new("Dir", Some("[dir]")).with_input("mode", "mode"),
        )]),
        Vec::new(),
        None,
        None,
    );
    assert_eq!(
        messages,
        vec![
            r#"TestComponent.html(1, 10): Type '"drak"' is not assignable to type '"dark" | "light"'."#
                .to_owned()
        ]
    );
}

#[test]
fn checks_expressions_in_icus() {
    let mut messages = diagnose(
        "<span i18n>{switch, plural, other { {{interpolation}}\n            {nestedSwitch, plural, other { {{nestedInterpolation}} }}\n          }}</span>",
        "class TestComponent {}",
        None,
        Vec::new(),
        None,
        None,
    );
    messages.sort();
    let mut expected = vec![
        "TestComponent.html(1, 13): Property 'switch' does not exist on type 'TestComponent'.".to_owned(),
        "TestComponent.html(1, 39): Property 'interpolation' does not exist on type 'TestComponent'.".to_owned(),
        "TestComponent.html(2, 14): Property 'nestedSwitch' does not exist on type 'TestComponent'.".to_owned(),
        "TestComponent.html(2, 46): Property 'nestedInterpolation' does not exist on type 'TestComponent'.".to_owned(),
    ];
    expected.sort();
    assert_eq!(messages, expected);
}

#[test]
fn produces_diagnostics_for_pipes() {
    let messages = diagnose(
        "<div>{{ person.name | pipe:person.age:1 }}</div>",
        r"
        class Pipe {
          transform(value: string, a: string, b: string): string { return a + b; }
        }
        class TestComponent {
          person: {
            name: string;
            age: number;
          };
        }",
        Some(vec![TestDeclaration::Pipe(TestPipe::new("Pipe", "pipe"))]),
        Vec::new(),
        None,
        None,
    );
    assert_eq!(
        messages,
        vec![
            "TestComponent.html(1, 35): Argument of type 'number' is not assignable to parameter of type 'string'.".to_owned()
        ]
    );
}

#[test]
fn infers_generic_pipe_return_types_correctly_and_avoids_expanding_to_strict_undefined_errors() {
    let mut pipe = TestPipe::new("Pipe", "pipe");
    pipe.is_generic = true;
    let messages = diagnose(
        "<div>{{ person?.name | pipe:person?.age }}</div>",
        r"
        class Pipe<T> {
          transform(value: T, a: number | undefined): T { return value; }
        }
        class TestComponent {
          person?: {
            name: string;
            age: number;
          };
        }",
        Some(vec![TestDeclaration::Pipe(pipe)]),
        Vec::new(),
        None,
        None,
    );
    assert_eq!(messages, Vec::<String>::new());
}

#[test]
fn does_not_repeat_diagnostics_for_missing_pipes_in_directive_inputs() {
    let messages = diagnose(
        r#"<div *dir="let x of name | uppercase"></div>"#,
        r"
            class Dir<T> {
              dirOf: T;
            }

            class TestComponent {
              name: string;
            }",
        Some(vec![TestDeclaration::Directive(
            TestDirective::new("Dir", Some("[dir]"))
                .with_input("dirOf", "dirOf")
                .generic(true),
        )]),
        Vec::new(),
        None,
        None,
    );
    assert_eq!(messages.len(), 1);
    assert!(messages[0].contains("No pipe found with name 'uppercase'."));
}

#[test]
fn does_not_repeat_diagnostics_for_errors_within_lhs_of_safe_navigation_operator() {
    let messages = diagnose(
        "{{ personn?.name }} {{ personn?.getName() }}",
        r"
         class TestComponent {
           person: {
             name: string;
             getName: () => string;
           } | null;
         }",
        None,
        Vec::new(),
        None,
        None,
    );
    assert_eq!(
        messages,
        vec![
            "TestComponent.html(1, 4): Property 'personn' does not exist on type 'TestComponent'. Did you mean 'person'?".to_owned(),
            "TestComponent.html(1, 24): Property 'personn' does not exist on type 'TestComponent'. Did you mean 'person'?".to_owned(),
        ]
    );
}

#[test]
fn does_not_repeat_diagnostics_for_errors_used_in_template_guard_expressions() {
    let mut guard_dir = TestDirective::new("GuardDir", Some("[guard]")).with_input("guard", "guard");
    guard_dir.ng_template_guards = vec![TemplateGuardMeta {
        input_name: "guard".to_owned(),
        r#type: TemplateGuardType::Binding,
    }];
    guard_dir.undeclared_input_fields = vec!["guard".to_owned()];

    let messages = diagnose(
        r#"<div *guard="personn.name"></div>"#,
        r"
          class GuardDir {
            static ngTemplateGuard_guard: 'binding';
          }

          class TestComponent {
            person: {
              name: string;
            };
          }",
        Some(vec![TestDeclaration::Directive(guard_dir)]),
        Vec::new(),
        None,
        None,
    );
    assert_eq!(
        messages,
        vec![
            "TestComponent.html(1, 14): Property 'personn' does not exist on type 'TestComponent'. Did you mean 'person'?".to_owned()
        ]
    );
}

#[test]
fn should_retain_literal_types_in_object_literals_together_if_strict_null_input_bindings_is_disabled()
 {
    let mut cfg = all_enabled_config();
    cfg.strict_null_input_bindings = false;
    let messages = diagnose(
        r#"<div dir [ngModelOptions]="{updateOn: 'change'}"></div>"#,
        r"
              class Dir {
                ngModelOptions: { updateOn: 'change'|'blur' };
              }

              class TestComponent {}",
        Some(vec![TestDeclaration::Directive(
            TestDirective::new("Dir", Some("[dir]")).with_input("ngModelOptions", "ngModelOptions"),
        )]),
        Vec::new(),
        Some(cfg),
        None,
    );
    assert_eq!(messages, Vec::<String>::new());
}

#[test]
fn should_retain_literal_types_in_array_literals_together_if_strict_null_input_bindings_is_disabled()
 {
    let mut cfg = all_enabled_config();
    cfg.strict_null_input_bindings = false;
    let messages = diagnose(
        r#"<div dir [options]="['literal']"></div>"#,
        r"
                class Dir {
                  options!: Array<'literal'>;
                }

                class TestComponent {}",
        Some(vec![TestDeclaration::Directive(
            TestDirective::new("Dir", Some("[dir]")).with_input("options", "options"),
        )]),
        Vec::new(),
        Some(cfg),
        None,
    );
    assert_eq!(messages, Vec::<String>::new());
}

#[test]
fn does_not_produce_diagnostics_for_user_code() {
    let messages = diagnose(
        "{{ person.name }}",
        r"
      class TestComponent {
        person: {
          name: string;
        };
        render(input: string): number { return input; }
      }",
        None,
        Vec::new(),
        None,
        None,
    );
    assert_eq!(messages, Vec::<String>::new());
}

#[test]
fn should_treat_unary_operators_as_literal_types() {
    let messages = diagnose(
        "{{ test(-1) + test(+1) + test(-2) }}",
        r"
      class TestComponent {
        test(value: -1 | 1): number { return value; }
      }",
        None,
        Vec::new(),
        None,
        None,
    );
    assert_eq!(
        messages,
        vec![
            "TestComponent.html(1, 32): Argument of type '-2' is not assignable to parameter of type '-1 | 1'.".to_owned()
        ]
    );
}

#[test]
fn should_support_type_narrowing_for_methods_with_type_guards() {
    let messages = diagnose(
        r#"<div *ngIf="hasSuccess()">{{ success }}</div>"#,
        r"
          class TestComponent {
            hasSuccess(): this is { success: boolean };
          }",
        Some(vec![ng_if_declaration()]),
        ng_if_dts_file(),
        None,
        None,
    );
    assert_eq!(messages, Vec::<String>::new());
}

// `outputs`

#[test]
fn outputs_should_produce_a_diagnostic_for_directive_outputs() {
    let messages = diagnose(
        r#"<div dir (event)="handleEvent($event)"></div>"#,
        r"
          import {EventEmitter} from '@angular/core';
          class Dir {
            out = new EventEmitter<number>();
          }
          class TestComponent {
            handleEvent(event: string): void {}
          }",
        Some(vec![TestDeclaration::Directive(
            TestDirective::new("Dir", Some("[dir]")).with_output("out", "event"),
        )]),
        Vec::new(),
        None,
        None,
    );
    assert_eq!(
        messages,
        vec![
            "TestComponent.html(1, 31): Argument of type 'number' is not assignable to parameter of type 'string'.".to_owned()
        ]
    );
}

#[test]
fn outputs_should_produce_a_diagnostic_for_animation_events() {
    let messages = diagnose(
        r#"<div dir (@animation.done)="handleEvent($event)"></div>"#,
        r"
          class TestComponent {
            handleEvent(event: string): void {}
          }",
        None,
        Vec::new(),
        None,
        None,
    );
    assert_eq!(
        messages,
        vec![
            "TestComponent.html(1, 41): Argument of type 'AnimationEvent' is not assignable to parameter of type 'string'.".to_owned()
        ]
    );
}

#[test]
fn outputs_should_produce_a_diagnostic_for_element_outputs() {
    let messages = diagnose(
        r#"<div (click)="handleEvent($event)"></div>"#,
        r"
          import {EventEmitter} from '@angular/core';
          class TestComponent {
            handleEvent(event: string): void {}
          }",
        None,
        Vec::new(),
        None,
        None,
    );
    assert_eq!(
        messages,
        vec![
            "TestComponent.html(1, 27): Argument of type 'MouseEvent' is not assignable to parameter of type 'string'.".to_owned()
        ]
    );
}

#[test]
fn outputs_should_not_produce_a_diagnostic_when_event_implicitly_has_an_any_type() {
    let messages = diagnose(
        r#"<div dir (event)="handleEvent($event)"></div>"#,
        r"
          class Dir {
            out: any;
          }
          class TestComponent {
            handleEvent(event: string): void {}
          }",
        Some(vec![TestDeclaration::Directive(
            TestDirective::new("Dir", Some("[dir]")).with_output("out", "event"),
        )]),
        Vec::new(),
        None,
        None,
    );
    assert_eq!(messages, Vec::<String>::new());
}

#[test]
fn outputs_should_not_produce_a_diagnostic_for_implicit_any_return_types() {
    let mut cfg = all_enabled_config();
    cfg.check_type_of_dom_events = false;
    let messages = diagnose(
        r#"<div (click)="state = null"></div>"#,
        r"
          class TestComponent {
            state: any;
          }",
        Some(Vec::new()),
        Vec::new(),
        Some(cfg),
        Some(CompilerOptions {
            strict_null_checks: Tristate::False,
            no_implicit_any: Tristate::True,
            ..CompilerOptions::default()
        }),
    );
    assert_eq!(messages, Vec::<String>::new());
}

// `strict null checks`

#[test]
fn strict_null_checks_produces_diagnostic_for_unchecked_property_access() {
    let messages = diagnose(
        r#"<div [class.has-street]="person.address.street.length > 0"></div>"#,
        r"
        export class TestComponent {
          person: {
            address?: {
              street: string;
            };
          };
        }",
        None,
        Vec::new(),
        None,
        None,
    );
    assert_eq!(
        messages,
        vec!["TestComponent.html(1, 41): Object is possibly 'undefined'.".to_owned()]
    );
}

#[test]
fn strict_null_checks_does_not_produce_diagnostic_for_checked_property_access() {
    let messages = diagnose(
        r#"<div [class.has-street]="person.address && person.address.street.length > 0"></div>"#,
        r"
        export class TestComponent {
          person: {
            address?: {
              street: string;
            };
          };
        }",
        None,
        Vec::new(),
        None,
        None,
    );
    assert_eq!(messages, Vec::<String>::new());
}

#[test]
fn strict_null_checks_does_not_produce_diagnostic_for_fallback_value_using_nullish_coalescing() {
    let messages = diagnose(
        "<div>{{ greet(name ?? 'Frodo') }}</div>",
        r"
        export class TestComponent {
          name: string | null;

          greet(name: string) {
            return 'hello ' + name;
          }
        }",
        None,
        Vec::new(),
        None,
        None,
    );
    assert_eq!(messages, Vec::<String>::new());
}

#[test]
fn strict_null_checks_does_not_produce_diagnostic_for_safe_keyed_access() {
    let messages = diagnose(
        r#"<div [class.red-text]="person.favoriteColors?.[0] === 'red'"></div>"#,
        r"
              export class TestComponent {
                person: {
                  favoriteColors?: string[];
                };
              }",
        None,
        Vec::new(),
        None,
        None,
    );
    assert_eq!(messages, Vec::<String>::new());
}

#[test]
fn strict_null_checks_infers_a_safe_keyed_read_as_undefined() {
    let messages = diagnose(
        r#"<div (click)="log(person.favoriteColors?.[0])"></div>"#,
        r"
          export class TestComponent {
            person: {
              favoriteColors?: string[];
            };

            log(color: string) {
              console.log(color);
            }
          }",
        None,
        Vec::new(),
        None,
        None,
    );
    assert_eq!(
        messages,
        vec![
            "TestComponent.html(1, 19): Argument of type 'string | undefined' is not assignable to parameter of type 'string'.\n  Type 'undefined' is not assignable to type 'string'.".to_owned()
        ]
    );
}

#[test]
fn strict_null_checks_does_not_produce_diagnostic_for_safe_calls() {
    let messages = diagnose(
        r#"<div [class.is-hobbit]="person.getName?.() === 'Bilbo'"></div>"#,
        r"
              export class TestComponent {
                person: {
                  getName?: () => string;
                };
              }",
        None,
        Vec::new(),
        None,
        None,
    );
    assert_eq!(messages, Vec::<String>::new());
}

#[test]
fn strict_null_checks_infers_a_safe_call_return_value_as_undefined() {
    let messages = diagnose(
        r#"<div (click)="log(person.getName?.())"></div>"#,
        r"
          export class TestComponent {
            person: {
              getName?: () => string;
            };

            log(name: string) {
              console.log(name);
            }
          }",
        None,
        Vec::new(),
        None,
        None,
    );
    assert_eq!(
        messages,
        vec![
            "TestComponent.html(1, 19): Argument of type 'string | undefined' is not assignable to parameter of type 'string'.\n  Type 'undefined' is not assignable to type 'string'.".to_owned()
        ]
    );
}

#[test]
fn computes_line_and_column_offsets() {
    let messages = diagnose(
        "\n<div>\n  <img [src]=\"srcc\"\n       [height]=\"heihgt\">\n</div>\n",
        r"
class TestComponent {
  src: string;
  height: number;
}",
        None,
        Vec::new(),
        None,
        None,
    );
    assert_eq!(
        messages,
        vec![
            "TestComponent.html(3, 15): Property 'srcc' does not exist on type 'TestComponent'. Did you mean 'src'?".to_owned(),
            "TestComponent.html(4, 18): Property 'heihgt' does not exist on type 'TestComponent'. Did you mean 'height'?".to_owned(),
        ]
    );
}
    },
    {
#[test]
fn works_for_shorthand_property_declarations() {
    let messages = diagnose(
        r#"<div dir [input]="{a, b: 2}"></div>"#,
        r"
        class Dir {
          input: {a: string, b: number};
        }
        class TestComponent {
          a: number;
        }",
        Some(vec![TestDeclaration::Directive(
            TestDirective::new("Dir", Some("[dir]"))
                .export_as(vec!["dir"])
                .with_input("input", "input"),
        )]),
        Vec::new(),
        None,
        None,
    );
    assert_eq!(
        messages,
        vec!["TestComponent.html(1, 20): Type 'number' is not assignable to type 'string'.".to_owned()]
    );
}

#[test]
fn works_for_shorthand_property_declarations_referring_to_template_variables() {
    let messages = diagnose(
        r#"
          <span #span></span>
          <div dir [input]="{span, b: 2}"></div>
        "#,
        r"
          class Dir {
            input: {span: string, b: number};
          }
          class TestComponent {}",
        Some(vec![TestDeclaration::Directive(
            TestDirective::new("Dir", Some("[dir]"))
                .export_as(vec!["dir"])
                .with_input("input", "input"),
        )]),
        Vec::new(),
        None,
        None,
    );
    assert_eq!(
        messages,
        vec![
            "TestComponent.html(3, 30): Type 'HTMLElement' is not assignable to type 'string'."
                .to_owned()
        ]
    );
}

#[test]
fn allows_access_to_protected_members() {
    let messages = diagnose(
        r#"<button (click)="doFoo()">{{ message }}</button>"#,
        r"
        class TestComponent {
          protected message = 'Hello world';
          protected doFoo(): void {}
        }",
        None,
        Vec::new(),
        None,
        None,
    );
    assert_eq!(messages, Vec::<String>::new());
}

#[test]
fn allow_access_to_private_members() {
    let messages = diagnose(
        r#"<button (click)="doFoo()">{{ message }}</button>"#,
        r"
        class TestComponent {
          private message = 'Hello world';
          private doFoo(): void {}
        }",
        None,
        Vec::new(),
        None,
        None,
    );
    assert_eq!(messages, Vec::<String>::new());
}

#[test]
fn disallows_access_of_a_nested_private_member() {
    let messages = diagnose(
        "<div>{{ prop.a }}</div>",
        r"
        export class Model {
          private a = 1;
        }

        export class TestComponent {
          private prop = new Model();
        }
        ",
        None,
        Vec::new(),
        None,
        None,
    );
    assert_eq!(
        messages,
        vec![
            "TestComponent.html(1, 14): Property 'a' is private and only accessible within class 'Model'.".to_owned()
        ]
    );
}

// `method call spans`

#[test]
fn method_call_spans_reports_invalid_method_name_on_method_name_span() {
    let messages = diagnose(
        "{{ person.getNName() }}",
        r"
        export class TestComponent {
          person: {
            getName(): string;
          };
        }",
        None,
        Vec::new(),
        None,
        None,
    );
    assert_eq!(
        messages,
        vec![
            "TestComponent.html(1, 11): Property 'getNName' does not exist on type '{ getName(): string; }'. Did you mean 'getName'?".to_owned()
        ]
    );
}

#[test]
fn method_call_spans_reports_invalid_method_call_signature_on_parameter_span() {
    let messages = diagnose(
        "{{ person.getName('abcd') }}",
        r"
        export class TestComponent {
          person: {
            getName(): string;
          };
        }",
        None,
        Vec::new(),
        None,
        None,
    );
    assert_eq!(
        messages,
        vec!["TestComponent.html(1, 19): Expected 0 arguments, but got 1.".to_owned()]
    );
}

// `safe method call spans`

#[test]
fn safe_method_call_spans_reports_invalid_method_name_on_method_name_span() {
    let messages = diagnose(
        "{{ person?.getNName() }}",
        r"
        export class TestComponent {
          person?: {
            getName(): string;
          };
        }",
        None,
        Vec::new(),
        None,
        None,
    );
    assert_eq!(
        messages,
        vec![
            "TestComponent.html(1, 12): Property 'getNName' does not exist on type '{ getName(): string; }'. Did you mean 'getName'?".to_owned()
        ]
    );
}

#[test]
fn safe_method_call_spans_reports_invalid_method_call_signature_on_parameter_span() {
    let messages = diagnose(
        "{{ person?.getName('abcd') }}",
        r"
        export class TestComponent {
          person?: {
            getName(): string;
          };
        }",
        None,
        Vec::new(),
        None,
        None,
    );
    assert_eq!(
        messages,
        vec!["TestComponent.html(1, 20): Expected 0 arguments, but got 1.".to_owned()]
    );
}

// `property write spans`

#[test]
fn property_write_spans_reports_invalid_receiver_property_access_on_property_access_name_span() {
    let messages = diagnose(
        r#"<div (click)="person.nname = 'jacky'"></div>"#,
        r"
        export class TestComponent {
          person: {
            name: string;
          };
        }",
        None,
        Vec::new(),
        None,
        None,
    );
    assert_eq!(
        messages,
        vec![
            "TestComponent.html(1, 22): Property 'nname' does not exist on type '{ name: string; }'. Did you mean 'name'?".to_owned()
        ]
    );
}

#[test]
fn property_write_spans_reports_unassignable_value_on_property_write_span() {
    let messages = diagnose(
        r#"<div (click)="person.name = 2"></div>"#,
        r"
        export class TestComponent {
          person: {
            name: string;
          };
        }",
        None,
        Vec::new(),
        None,
        None,
    );
    assert_eq!(
        messages,
        vec!["TestComponent.html(1, 15): Type 'number' is not assignable to type 'string'.".to_owned()]
    );
}

#[test]
fn should_not_fail_for_components_outside_of_root_dir() {
    let messages = diagnose(
        "{{invalid}}",
        "export class TestComponent {}",
        Some(Vec::new()),
        Vec::new(),
        None,
        Some(CompilerOptions {
            root_dir: "/root".to_owned(),
            ..CompilerOptions::default()
        }),
    );
    assert_eq!(
        messages,
        vec![
            "TestComponent.html(1, 3): Property 'invalid' does not exist on type 'TestComponent'."
                .to_owned()
        ]
    );
}

// `host directives`

#[test]
fn host_directives_should_produce_a_diagnostic_for_host_directive_input_bindings() {
    let host_dir = TestDirective::new("HostDir", Some(""))
        .standalone(true)
        .with_input("input", "input")
        .with_input("otherInput", "otherInput");
    let mut dir = TestDirective::new("Dir", Some("[dir]"));
    dir.host_directives = Some(vec![TestHostDirective {
        directive: host_dir,
        inputs: vec!["input".to_owned(), "otherInput: alias".to_owned()],
        outputs: Vec::new(),
    }]);

    let messages = diagnose(
        r#"<div dir [input]="person.name" [alias]="person.age"></div>"#,
        r"
            class Dir {}
            class HostDir {
              input: number;
              otherInput: string;
            }
            class TestComponent {
              person: {
                name: string;
                age: number;
              };
            }",
        Some(vec![TestDeclaration::Directive(dir)]),
        Vec::new(),
        None,
        None,
    );
    assert_eq!(
        messages,
        vec![
            "TestComponent.html(1, 11): Type 'string' is not assignable to type 'number'.".to_owned(),
            "TestComponent.html(1, 33): Type 'number' is not assignable to type 'string'.".to_owned(),
        ]
    );
}

#[test]
fn host_directives_should_produce_a_diagnostic_for_directive_outputs() {
    let host_dir = TestDirective::new("HostDir", Some(""))
        .standalone(true)
        .with_output("stringEvent", "stringEvent")
        .with_output("numberEvent", "numberEvent");
    let mut dir = TestDirective::new("Dir", Some("[dir]"));
    dir.host_directives = Some(vec![TestHostDirective {
        directive: host_dir,
        inputs: Vec::new(),
        outputs: vec![
            "stringEvent".to_owned(),
            "numberEvent: numberAlias".to_owned(),
        ],
    }]);

    let messages = diagnose(
        "<div\n            dir\n            (numberAlias)=\"handleStringEvent($event)\"\n            (stringEvent)=\"handleNumberEvent($event)\"></div>",
        r"
            import {EventEmitter} from '@angular/core';
            class HostDir {
              stringEvent = new EventEmitter<string>();
              numberEvent = new EventEmitter<number>();
            }
            class Dir {}
            class TestComponent {
              handleStringEvent(event: string): void {}
              handleNumberEvent(event: number): void {}
            }",
        Some(vec![TestDeclaration::Directive(dir)]),
        Vec::new(),
        None,
        None,
    );
    assert_eq!(
        messages,
        vec![
            "TestComponent.html(3, 46): Argument of type 'number' is not assignable to parameter of type 'string'.".to_owned(),
            "TestComponent.html(4, 46): Argument of type 'string' is not assignable to parameter of type 'number'.".to_owned(),
        ]
    );
}

#[test]
fn host_directives_should_produce_a_diagnostic_for_host_directive_inputs_and_outputs_that_have_not_been_exposed()
 {
    let host_dir = TestDirective::new("HostDir", Some(""))
        .standalone(true)
        .with_input("input", "input")
        .with_output("output", "output");
    let mut dir = TestDirective::new("Dir", Some("[dir]"));
    dir.host_directives = Some(vec![TestHostDirective {
        directive: host_dir,
        inputs: Vec::new(),
        outputs: Vec::new(),
    }]);

    let mut messages = diagnose(
        r#"<div dir [input]="person.name" (output)="handleStringEvent($event)"></div>"#,
        r"
            import {EventEmitter} from '@angular/core';
            class Dir {}
            class HostDir {
              input: number;
              output = new EventEmitter<number>();
            }
            class TestComponent {
              person: {
                name: string;
              };
              handleStringEvent(event: string): void {}
            }",
        Some(vec![TestDeclaration::Directive(dir)]),
        Vec::new(),
        None,
        None,
    );
    messages.sort();
    assert_eq!(messages.len(), 2);
    assert!(
        messages[0].contains(
            "TestComponent.html(1, 10): Can't bind to 'input' since it isn't a known property of 'div'."
        ),
        "got: {}",
        messages[0]
    );
    assert_eq!(
        messages[1],
        "TestComponent.html(1, 60): Argument of type 'Event' is not assignable to parameter of type 'string'."
    );
}

#[test]
fn host_directives_should_infer_the_type_of_host_directive_references() {
    let host_dir = TestDirective::new("HostDir", Some(""))
        .standalone(true)
        .export_as(vec!["hostDir"]);
    let mut dir = TestDirective::new("Dir", Some("[dir]"));
    dir.host_directives = Some(vec![TestHostDirective {
        directive: host_dir,
        inputs: Vec::new(),
        outputs: Vec::new(),
    }]);

    let messages = diagnose(
        r#"<div dir #hostDir="hostDir">{{ render(hostDir) }}</div>"#,
        r"
            class Dir {}
            class HostDir {
              value: number;
            }
            class TestComponent {
              render(input: string): string { return input; }
            }",
        Some(vec![TestDeclaration::Directive(dir)]),
        Vec::new(),
        None,
        None,
    );
    assert_eq!(
        messages,
        vec![
            "TestComponent.html(1, 39): Argument of type 'HostDir' is not assignable to parameter of type 'string'.".to_owned()
        ]
    );
}

// `required inputs`

#[test]
fn required_inputs_should_produce_a_diagnostic_when_a_single_required_input_is_missing() {
    let messages = diagnose(
        "<div dir></div>",
        "class Dir { input: any; }\nclass TestComponent {}",
        Some(vec![TestDeclaration::Directive(
            TestDirective::new("Dir", Some("[dir]"))
                .with_full_input("input", "input", false, true, None),
        )]),
        Vec::new(),
        None,
        None,
    );
    assert_eq!(
        messages,
        vec!["TestComponent.html(1, 2): Required input 'input' from directive Dir must be specified.".to_owned()]
    );
}

#[test]
fn required_inputs_should_produce_a_diagnostic_when_multiple_required_inputs_are_missing() {
    let messages = diagnose(
        "<div dir otherDir></div>",
        "class Dir { input: any; otherInput: any; }\nclass OtherDir { otherDirInput: any; }\nclass TestComponent {}",
        Some(vec![
            TestDeclaration::Directive(
                TestDirective::new("Dir", Some("[dir]"))
                    .with_full_input("input", "input", false, true, None)
                    .with_full_input("otherInput", "otherInput", false, true, None),
            ),
            TestDeclaration::Directive(
                TestDirective::new("OtherDir", Some("[otherDir]"))
                    .with_full_input("otherDirInput", "otherDirInput", false, true, None),
            ),
        ]),
        Vec::new(),
        None,
        None,
    );
    assert_eq!(
        messages,
        vec![
            "TestComponent.html(1, 2): Required inputs 'input', 'otherInput' from directive Dir must be specified.".to_owned(),
            "TestComponent.html(1, 2): Required input 'otherDirInput' from directive OtherDir must be specified.".to_owned(),
        ]
    );
}

#[test]
fn required_inputs_should_report_the_public_name_of_a_missing_required_input() {
    let messages = diagnose(
        "<div dir></div>",
        "class Dir { input: any; }\nclass TestComponent {}",
        Some(vec![TestDeclaration::Directive(
            TestDirective::new("Dir", Some("[dir]"))
                .with_full_input("input", "inputAlias", false, true, None),
        )]),
        Vec::new(),
        None,
        None,
    );
    assert_eq!(
        messages,
        vec![
            "TestComponent.html(1, 2): Required input 'inputAlias' from directive Dir must be specified.".to_owned()
        ]
    );
}

#[test]
fn required_inputs_should_not_produce_a_diagnostic_if_a_required_input_is_used_in_a_binding() {
    let messages = diagnose(
        r#"<div dir [input]="foo"></div>"#,
        "class Dir { input: any; }\nclass TestComponent { foo: any; }",
        Some(vec![TestDeclaration::Directive(
            TestDirective::new("Dir", Some("[dir]"))
                .with_full_input("input", "input", false, true, None),
        )]),
        Vec::new(),
        None,
        None,
    );
    assert_eq!(messages, Vec::<String>::new());
}

#[test]
fn required_inputs_should_not_produce_a_diagnostic_if_a_required_input_is_used_in_a_binding_through_an_alias()
 {
    let messages = diagnose(
        r#"<div dir [inputAlias]="foo"></div>"#,
        "class Dir { input: any; }\nclass TestComponent { foo: any; }",
        Some(vec![TestDeclaration::Directive(
            TestDirective::new("Dir", Some("[dir]"))
                .with_full_input("input", "inputAlias", false, true, None),
        )]),
        Vec::new(),
        None,
        None,
    );
    assert_eq!(messages, Vec::<String>::new());
}

#[test]
fn required_inputs_should_not_produce_a_diagnostic_if_a_required_input_is_used_in_a_static_binding()
 {
    let messages = diagnose(
        r#"<div dir input="hello"></div>"#,
        "class Dir { input: any; }\nclass TestComponent {}",
        Some(vec![TestDeclaration::Directive(
            TestDirective::new("Dir", Some("[dir]"))
                .with_full_input("input", "input", false, true, None),
        )]),
        Vec::new(),
        None,
        None,
    );
    assert_eq!(messages, Vec::<String>::new());
}

#[test]
fn required_inputs_should_not_produce_a_diagnostic_if_a_required_input_is_used_in_a_two_way_binding()
 {
    let messages = diagnose(
        r#"<div dir [(input)]="foo"></div>"#,
        "class Dir { input: any; inputChange: any; }\nclass TestComponent { foo: any; }",
        Some(vec![TestDeclaration::Directive(
            TestDirective::new("Dir", Some("[dir]"))
                .with_full_input("input", "input", false, true, None)
                .with_output("inputChange", "inputChange"),
        )]),
        Vec::new(),
        None,
        None,
    );
    assert_eq!(messages, Vec::<String>::new());
}

#[test]
fn required_inputs_should_not_produce_a_diagnostic_for_a_required_input_that_is_the_same_as_the_directive_selector()
 {
    let messages = diagnose(
        "<div dir></div>",
        "class Dir { dir: any; }\nclass TestComponent {}",
        Some(vec![TestDeclaration::Directive(
            TestDirective::new("Dir", Some("[dir]"))
                .with_full_input("dir", "dir", false, true, None),
        )]),
        Vec::new(),
        None,
        None,
    );
    assert_eq!(messages, Vec::<String>::new());
}

#[test]
fn required_inputs_should_produce_a_diagnostic_when_a_required_input_from_a_host_directive_is_missing()
 {
    let host_dir = TestDirective::new("HostDir", Some(""))
        .standalone(true)
        .with_full_input("input", "hostAlias", false, true, None);
    let mut dir = TestDirective::new("Dir", Some("[dir]"));
    dir.host_directives = Some(vec![TestHostDirective {
        directive: host_dir,
        inputs: vec!["hostAlias: customAlias".to_owned()],
        outputs: Vec::new(),
    }]);

    let messages = diagnose(
        "<div dir></div>",
        "class Dir {}\nclass HostDir { input: any; }\nclass TestComponent {}",
        Some(vec![TestDeclaration::Directive(dir)]),
        Vec::new(),
        None,
        None,
    );
    assert_eq!(
        messages,
        vec![
            "TestComponent.html(1, 2): Required input 'customAlias' from directive HostDir must be specified.".to_owned()
        ]
    );
}

#[test]
fn required_inputs_should_not_report_missing_required_inputs_for_an_attribute_binding_with_the_same_name()
 {
    let messages = diagnose(
        r#"<div [attr.maxlength]="123"></div>"#,
        "class MaxLengthValidator { maxlength: string; }\nclass TestComponent {}",
        Some(vec![TestDeclaration::Directive(
            TestDirective::new("MaxLengthValidator", Some("[maxlength]"))
                .with_full_input("maxlength", "maxlength", false, true, None),
        )]),
        Vec::new(),
        None,
        None,
    );
    assert_eq!(messages, Vec::<String>::new());
}

// `switch exhaustiveness`

#[test]
fn switch_exhaustiveness_should_report_an_error_when_a_case_is_missing_in_a_switch_block() {
    let messages = diagnose(
        r"
          @switch (value) {
            @case ('a') {}
            @default never;
          }
        ",
        r"
          export class TestComponent {
            value: 'a' | 'b';
          }
        ",
        None,
        Vec::new(),
        None,
        None,
    );
    assert_eq!(
        messages,
        vec![r#"TestComponent.html(2, 20): Type '"b"' is not assignable to type 'never'."#.to_owned()]
    );
}

#[test]
fn switch_exhaustiveness_should_not_report_an_error_when_all_cases_are_handled() {
    let messages = diagnose(
        r"
          @switch (value) {
            @case ('a') {}
            @case ('b') {}
            @default never;
          }
        ",
        r"
          export class TestComponent {
            value: 'a' | 'b';
          }
        ",
        None,
        Vec::new(),
        None,
        None,
    );
    assert_eq!(messages, Vec::<String>::new());
}

#[test]
fn switch_exhaustiveness_should_not_report_an_error_when_a_default_case_is_provided() {
    let messages = diagnose(
        r"
          @switch (value) {
            @case ('a') {}
            @default {}
          }
        ",
        r"
          export class TestComponent {
            value: 'a' | 'b';
          }
        ",
        None,
        Vec::new(),
        None,
        None,
    );
    assert_eq!(messages, Vec::<String>::new());
}

#[test]
fn switch_exhaustiveness_should_narrow_union_when_switching_on_a_nested_prop() {
    let messages = diagnose(
        r"
        @switch (state.mode) {
          @case ('show') { {{ state.menu }}; }
          @case ('hide') {}
          @default never(state);
        }
        ",
        r"
          export class TestComponent {
            state: { mode: 'hide' } | { mode: 'show'; menu: number };
          }
        ",
        None,
        Vec::new(),
        None,
        None,
    );
    assert_eq!(messages, Vec::<String>::new());
}

#[test]
fn switch_exhaustiveness_should_narrow_a_let_declaration_with_the_same_name_as_a_component_property()
 {
    let messages = diagnose(
        r"
          @let state = this.state();
          @switch (state.mode) {
            @case ('show') { {{ state.menu }}; }
            @case ('hide') {}
            @default never(state);
          }
        ",
        r"
          import {InputSignal} from '@angular/core';
          export class TestComponent {
            state: InputSignal<{ mode: 'hide' } | { mode: 'show'; menu: number }>;
          }
        ",
        None,
        Vec::new(),
        None,
        None,
    );
    assert_eq!(messages, Vec::<String>::new());
}

// `template parse failures`

#[test]
fn template_parse_failures_baseline_test_without_parse_failure() {
    let _guard = ResetParseHookGuard;
    let messages = diagnose(
        r#"<div (click)="test(name)"></div>"#,
        r"
      export class TestComponent {
        name: string | undefined;
        test(n: string): void {}
      }",
        None,
        Vec::new(),
        None,
        None,
    );
    assert_eq!(
        messages,
        vec![
            "TestComponent.html(1, 20): Argument of type 'string | undefined' is not assignable to parameter of type 'string'.\n  Type 'undefined' is not assignable to type 'string'.".to_owned()
        ]
    );
}

#[test]
fn template_parse_failures_should_handle_typescript_parse_failures_gracefully() {
    let _guard = ResetParseHookGuard;
    set_parse_template_as_source_file_for_test(|_, _| {
        Err("Error: Simulated parse failure".to_owned())
    });

    let messages = diagnose(
        r#"<div (click)="test(name)"></div>"#,
        r"
      export class TestComponent {
        name: string | undefined;
        test(n: string): void {}
      }",
        None,
        Vec::new(),
        None,
        None,
    );
    let _ = absolute_from("/main.ts");
    assert_eq!(messages.len(), 1);
    assert!(
        messages[0].contains(
            "main.ts(2, 20): Argument of type 'string | undefined' is not assignable to parameter of type 'string'.\n  Type 'undefined' is not assignable to type 'string'.\n  Failed to report an error in 'TestComponent.html' at 1:20\n    Error: Simulated parse failure"
        ),
        "got: {}",
        messages[0]
    );
}

#[test]
fn template_parse_failures_should_handle_non_error_failures_gracefully() {
    let _guard = ResetParseHookGuard;
    set_parse_template_as_source_file_for_test(|_, _| Err("Simulated parse failure".to_owned()));

    let messages = diagnose(
        r#"<div (click)="test(name)"></div>"#,
        r"
      export class TestComponent {
        name: string | undefined;
        test(n: string): void {}
      }",
        None,
        Vec::new(),
        None,
        None,
    );
    assert_eq!(messages.len(), 1);
    assert!(
        messages[0].contains(
            "main.ts(2, 20): Argument of type 'string | undefined' is not assignable to parameter of type 'string'.\n  Type 'undefined' is not assignable to type 'string'.\n  Failed to report an error in 'TestComponent.html' at 1:20\n    Simulated parse failure"
        ),
        "got: {}",
        messages[0]
    );
}
    }
);
