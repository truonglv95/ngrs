// 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/template_typecheck_spec.ts`
// (lines 9211-10052: `describe('@let declarations')`).

use serde_json::json;

use super::test_support::{
    NgtscTestEnvironment, flatten_diagnostic_message_with, get_source_code_for_diagnostic,
    top_level_message,
};

fn setup_let_declarations() -> NgtscTestEnvironment {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({
            "strictTemplates": true,
            "extendedDiagnostics": {
                "checks": {
                    "unusedLetDeclaration": "suppress",
                },
            },
        }),
        None,
        None,
    );
    env
}

#[test]
fn let_declarations_should_infer_the_type_of_a_let_declaration() {
    let env = setup_let_declarations();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @let one = 1;
              {{acceptsString(one)}}
            `,
          })
          export class Main {
            acceptsString(value: string) {}
          }
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "one");
    assert_eq!(
        top_level_message(&diags[0]),
        "Argument of type 'number' is not assignable to parameter of type 'string'."
    );
}

#[test]
fn let_declarations_should_infer_the_type_of_a_nested_let_declaration() {
    let env = setup_let_declarations();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              <div>
                @let one = 1;
                <span>{{acceptsString(one)}}</span>
              </div>
            `,
          })
          export class Main {
            acceptsString(value: string) {}
          }
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "one");
    assert_eq!(
        top_level_message(&diags[0]),
        "Argument of type 'number' is not assignable to parameter of type 'string'."
    );
}

#[test]
fn let_declarations_should_check_the_expression_of_a_let_declaration() {
    let env = setup_let_declarations();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @let value = {} + 1;
            `,
          })
          export class Main {
          }
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "{} + 1");
    assert_eq!(
        top_level_message(&diags[0]),
        "Operator '+' cannot be applied to types '{}' and 'number'."
    );
}

#[test]
fn let_declarations_should_narrow_the_type_of_a_let_declaration_used_directly_in_the_template() {
    let env = setup_let_declarations();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @let value = cond ? 1 : 'one';

              @if (value === 1) {
                {{expectsString(value)}}
              }
            `,
          })
          export class Main {
            cond: boolean = true;
            expectsString(value: string) {}
          }
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "value");
    assert_eq!(
        top_level_message(&diags[0]),
        "Argument of type 'number' is not assignable to parameter of type 'string'."
    );
}

#[test]
fn let_declarations_should_narrow_the_type_of_a_let_declaration_inside_an_event_listener() {
    let env = setup_let_declarations();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @let value = cond ? 1 : 'one';

              @if (value === 1) {
                <button (click)="expectsString(value)">Click me</button>
              }
            `,
          })
          export class Main {
            cond: boolean = true;
            expectsString(value: string) {}
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "value");
    assert_eq!(
        top_level_message(&diags[0]),
        "Argument of type 'number' is not assignable to parameter of type 'string'."
    );
}

#[test]
fn let_declarations_should_be_able_to_access_the_let_declaration_from_a_parent_embedded_view() {
    let env = setup_let_declarations();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              <ng-template>
                @let value = 1;

                <ng-template>
                  @if (true) {
                    @switch (1) {
                      @case (1) {
                        <ng-template>{{expectsString(value)}}</ng-template>
                      }
                    }
                  }
                </ng-template>
              </ng-template>

            `,
          })
          export class Main {
            expectsString(value: string) {}
          }
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Argument of type 'number' is not assignable to parameter of type 'string'."
    );
}

#[test]
fn let_declarations_should_not_be_able_to_access_a_let_declaration_from_a_child_embedded_view() {
    let env = setup_let_declarations();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @if (true) {
                @let value = 1;
              }

              {{value}}
            `,
          })
          export class Main {
          }
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Property 'value' does not exist on type 'Main'."
    );
}

#[test]
fn let_declarations_should_not_be_able_to_access_a_let_declaration_from_a_sibling_embedded_view() {
    let env = setup_let_declarations();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @if (true) {
                @let value = 1;
              }

              @if (true) {
                {{value}}
              }
            `,
          })
          export class Main {
          }
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Property 'value' does not exist on type 'Main'."
    );
}

#[test]
fn let_declarations_should_give_precedence_to_a_local_let_declaration_over_a_component_property() {
    let env = setup_let_declarations();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @let value = 1;
              {{expectsString(value)}}
            `,
          })
          export class Main {
            value = 'one';
            expectsString(value: string) {}
          }
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Argument of type 'number' is not assignable to parameter of type 'string'."
    );
}

#[test]
fn let_declarations_should_give_precedence_to_a_local_let_declaration_over_one_from_a_parent_view()
{
    let env = setup_let_declarations();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @let value = 'one';

              @if (true) {
                @let value = 1;
                {{expectsString(value)}}
              }
            `,
          })
          export class Main {
            expectsString(value: string) {}
          }
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Argument of type 'number' is not assignable to parameter of type 'string'."
    );
}

#[test]
fn let_declarations_should_not_allow_multiple_let_declarations_with_the_same_name_within_a_scope() {
    let env = setup_let_declarations();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @if (true) {
                @let value = 1;
                @let value = 'one';
                {{value}}
              }
            `,
          })
          export class Main {
          }
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Cannot declare @let called 'value' as there is another symbol in the template with the same name."
    );
}

#[test]
fn let_declarations_should_not_allow_let_declaration_with_the_same_name_as_a_local_reference_defined_before_it()
 {
    let env = setup_let_declarations();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              <input #value>
              @let value = 1;
              {{value}}
            `,
          })
          export class Main {}
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Cannot declare @let called 'value' as there is another symbol in the template with the same name."
    );
}

#[test]
fn let_declarations_should_not_allow_let_declaration_with_the_same_name_as_a_local_reference_defined_after_it()
 {
    let env = setup_let_declarations();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @let value = 1;
              <input #value>
              {{value}}
            `,
          })
          export class Main {}
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Cannot declare @let called 'value' as there is another symbol in the template with the same name."
    );
}

#[test]
fn let_declarations_should_not_allow_let_declaration_with_the_same_name_as_a_template_variable() {
    let env = setup_let_declarations();
    env.write(
        "test.ts",
        r#"
            import {Component} from '@angular/core';
            import {CommonModule} from '@angular/common';

            @Component({
              template: `
                <div *ngIf="x as value">
                  @let value = 1;
                  {{value}}
                </div>
              `,
                imports: [CommonModule],
            })
            export class Main {
              x!: unknown;
            }
          "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Cannot declare @let called 'value' as there is another symbol in the template with the same name."
    );
}

#[test]
fn let_declarations_should_allow_let_declaration_with_the_same_name_as_a_local_reference_defined_in_a_parent_view()
 {
    let env = setup_let_declarations();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              <input #value>

              @if (true) {
                @let value = 1;
                {{value}}
              }
            `,
          })
          export class Main {}
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn let_declarations_should_not_allow_a_let_declaration_to_be_referenced_before_it_is_defined() {
    let env = setup_let_declarations();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              {{value}}
              @let value = 1;
            `,
          })
          export class Main {}
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Cannot read @let declaration 'value' before it has been defined."
    );
}

#[test]
fn let_declarations_should_not_allow_a_let_declaration_to_be_referenced_before_it_is_defined_inside_a_child_view()
 {
    let env = setup_let_declarations();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              <ng-template>
                {{value}}
                @let value = 1;
              </ng-template>
            `,
          })
          export class Main {
          }
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Cannot read @let declaration 'value' before it has been defined."
    );
}

#[test]
fn let_declarations_should_not_be_able_to_access_let_declarations_via_this() {
    let env = setup_let_declarations();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @let value = 1;
              {{this.value}}
            `,
          })
          export class Main {
          }
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Property 'value' does not exist on type 'Main'."
    );
}

#[test]
fn let_declarations_should_not_allow_a_let_declaration_to_refer_to_itself() {
    let env = setup_let_declarations();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @let value = value;
            `,
          })
          export class Main {
          }
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Cannot read @let declaration 'value' before it has been defined."
    );
}

#[test]
fn let_declarations_should_produce_a_single_diagnostic_if_a_let_declaration_refers_to_properties_on_itself()
 {
    let env = setup_let_declarations();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @let value = value.a.b.c;
            `,
          })
          export class Main {}
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Cannot read @let declaration 'value' before it has been defined."
    );
}

#[test]
fn let_declarations_should_produce_a_single_diagnostic_if_a_let_declaration_invokes_itself() {
    let env = setup_let_declarations();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @let value = value();
            `,
          })
          export class Main {}
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Cannot read @let declaration 'value' before it has been defined."
    );
}

#[test]
fn let_declarations_should_allow_event_listeners_to_refer_to_a_declaration_before_it_has_been_defined()
 {
    let env = setup_let_declarations();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            template: `
              <button (click)="expectsString(value)">Click me</button>
              @let value = 1;
            `,
          })
          export class Main {
            expectsString(value: string) {}
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Argument of type 'number' is not assignable to parameter of type 'string'."
    );
}

#[test]
fn let_declarations_should_allow_child_views_to_refer_to_a_declaration_before_it_has_been_defined()
{
    let env = setup_let_declarations();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @if (true) {
                {{value}}
              }

              @let value = 1;
            `,
          })
          export class Main {
            expectsString(value: string) {}
          }
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn let_declarations_should_not_allow_a_let_declaration_value_to_be_changed() {
    let env = setup_let_declarations();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @let value = 1;
              <button (click)="value = 2">Click me</button>
            `,
          })
          export class Main {
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Cannot assign to @let declaration 'value'."
    );
}

#[test]
fn let_declarations_should_not_allow_a_let_declaration_value_to_be_changed_through_update_operators()
 {
    let env = setup_let_declarations();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @let value = 1;
              <button (click)="value++">Click me</button>
              <button (click)="--value">Click me</button>
            `,
          })
          export class Main {
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2);
    assert_eq!(
        top_level_message(&diags[0]),
        "Cannot assign to @let declaration 'value'."
    );
    assert_eq!(
        top_level_message(&diags[1]),
        "Cannot assign to @let declaration 'value'."
    );
}

#[test]
fn let_declarations_should_not_allow_update_operators_to_be_used_on_a_readonly_signal() {
    let env = setup_let_declarations();
    env.write(
        "test.ts",
        r#"
          import {Component, signal} from '@angular/core';

          @Component({
            template: `
              <button (click)="count++">Click me</button>
              <button (click)="--count">Click me</button>
            `,
          })
          export class Main {
            readonly count = signal(0);
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags
        .iter()
        .map(|d| top_level_message(d).to_owned())
        .collect();
    assert_eq!(
        msgs,
        vec![
            "Cannot assign to 'count' because it is a read-only property.",
            "Cannot assign to 'count' because it is a read-only property.",
        ]
    );
}

#[test]
fn let_declarations_should_not_allow_a_let_declaration_value_to_be_changed_through_a_this_access() {
    let env = setup_let_declarations();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @let value = 1;
              <button (click)="this.value = 2">Click me</button>
            `,
          })
          export class Main {
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Property 'value' does not exist on type 'Main'."
    );
}

#[test]
fn let_declarations_should_not_be_able_to_write_to_let_declaration_in_a_two_way_binding() {
    let env = setup_let_declarations();
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, Input, Output, EventEmitter} from '@angular/core';

          @Directive({selector: '[twoWayDir]'})
          export class TwoWayDir {
            @Input() value: number = 0;
            @Output() valueChange: EventEmitter<number> = new EventEmitter();
          }
          @Component({
            template: `
              @let nonWritable = 1;
              <button twoWayDir [(value)]="nonWritable"></button>
            `,
            imports: [TwoWayDir]
          })
          export class Main {
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(
        msgs,
        vec![
            "Cannot use non-signal @let declaration 'nonWritable' in a two-way binding expression. @let declarations are read-only."
        ]
    );
}

#[test]
fn let_declarations_should_allow_two_way_bindings_to_signal_based_let_declarations() {
    let env = setup_let_declarations();
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, Input, Output, EventEmitter, signal} from '@angular/core';

          @Directive({selector: '[twoWayDir]'})
          export class TwoWayDir {
            @Input() value: number = 0;
            @Output() valueChange: EventEmitter<number> = new EventEmitter();
          }

          @Component({
            template: `
              @let writable = signalValue;
              <button twoWayDir [(value)]="writable"></button>
            `,
            imports: [TwoWayDir]
          })
          export class Main {
            signalValue = signal(1);
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn let_declarations_should_report_let_declaration_used_in_the_expression_of_a_if_block_before_it_is_defined()
 {
    let env = setup_let_declarations();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @if (value) {
                Hello
              }
              @let value = 123;
            `,
          })
          export class Main {}
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Cannot read @let declaration 'value' before it has been defined."
    );
}

#[test]
fn let_declarations_should_report_let_declaration_used_in_the_expression_of_a_for_block_before_it_is_defined()
 {
    let env = setup_let_declarations();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @for (current of value; track $index) {
                {{current}}
              }

              @let value = [1, 2, 3];
            `,
          })
          export class Main {}
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Cannot read @let declaration 'value' before it has been defined."
    );
}

#[test]
fn let_declarations_should_report_let_declaration_used_in_the_expression_of_a_switch_block_before_it_is_defined()
 {
    let env = setup_let_declarations();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @switch (value) {
                @case (123) {
                  Hello
                }
              }

              @let value = [1, 2, 3];
            `,
          })
          export class Main {}
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Cannot read @let declaration 'value' before it has been defined."
    );
}
