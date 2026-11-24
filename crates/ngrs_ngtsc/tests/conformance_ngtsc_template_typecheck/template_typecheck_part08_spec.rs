// 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/template_typecheck_spec.ts`
// (lines 6900-7917).

use super::test_support::{
    NgtscTestEnvironment, flatten_diagnostic_message_with, top_level_message,
};

// ---- describe('conditional blocks') (part 2: `@switch` & `@else if`) ----

#[test]
fn conditional_blocks_should_produce_a_single_diagnostic_for_an_invalid_expression_of_an_if_block_containing_a_event_listener()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
           import {Component} from '@angular/core';

           @Component({
             template: `
               @if (does_not_exist) {
                 <button (click)="test()"></button>
               }
             `,
            })
           export class Main {
             test() {}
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
        vec!["Property 'does_not_exist' does not exist on type 'Main'."]
    );
}

#[test]
fn conditional_blocks_should_check_bindings_inside_switch_blocks() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @switch (expr) {
                @case (1) {
                  {{does_not_exist_one}}
                }
                @case (2) {
                  {{does_not_exist_two}}
                }
                @default {
                  {{does_not_exist_default}}
                }
              }
            `,
          })
          export class Main {
            expr: any;
          }
        ",
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(
        msgs,
        vec![
            "Property 'does_not_exist_one' does not exist on type 'Main'.",
            "Property 'does_not_exist_two' does not exist on type 'Main'.",
            "Property 'does_not_exist_default' does not exist on type 'Main'.",
        ]
    );
}

#[test]
fn conditional_blocks_should_check_expressions_of_switch_blocks() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @switch (does_not_exist_main) {
                @case (does_not_exist_case) {
                  One
                }
              }
            `,
          })
          export class Main {}
        ",
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(
        msgs,
        vec![
            "Property 'does_not_exist_main' does not exist on type 'Main'.",
            "Property 'does_not_exist_case' does not exist on type 'Main'.",
        ]
    );
}

#[test]
fn conditional_blocks_should_only_produce_one_diagnostic_if_the_switch_expression_has_an_error() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @switch (does_not_exist_main) {
                @case (1) {
                  One
                }

                @case (2) {
                  Two
                }
              }
            `,
          })
          export class Main {}
        ",
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(
        msgs,
        vec!["Property 'does_not_exist_main' does not exist on type 'Main'."]
    );
}

#[test]
fn conditional_blocks_should_only_produce_one_diagnostic_if_the_case_expression_has_an_error_and_it_contains_an_event_listener()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
              import {Component} from '@angular/core';

              @Component({
                template: `
                  @switch (value) {
                    @case (does_not_exist) {
                      <button (click)="test()"></button>
                    }

                    @default {
                      <button (click)="test()"></button>
                    }
                  }
                `,
              })
              export class Main {
                value = 'zero';
                test() {}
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
        vec!["Property 'does_not_exist' does not exist on type 'Main'."]
    );
}

#[test]
fn conditional_blocks_should_check_a_switch_block_that_only_has_a_default_case() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @switch (expr) {
                @default {
                  {{acceptsNumber(expr)}}
                }
              }
            `,
          })
          export class Main {
            expr: 'hello' | 1 = 'hello';

            acceptsNumber(value: number) {
              return value;
            }
          }
        ",
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(
        msgs,
        vec![
            "Argument of type 'string | number' is not assignable to parameter of type 'number'.  Type 'string' is not assignable to type 'number'."
        ]
    );
}

#[test]
fn conditional_blocks_should_narrow_the_type_inside_switch_cases() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @switch (expr) {
                @case (1) {
                  One
                }
                @default {
                  {{acceptsNumber(expr)}}
                }
              }
            `,
          })
          export class Main {
            expr: 'hello' | 1 = 'hello';

            acceptsNumber(value: number) {
              return value;
            }
          }
        ",
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(
        msgs,
        vec!["Argument of type 'string' is not assignable to parameter of type 'number'."]
    );
}

#[test]
fn conditional_blocks_should_narrow_the_switch_type_based_on_a_field() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          export interface Base {
            type: 'foo' | 'bar'
          }

          export interface Foo extends Base {
            type: 'foo';
            foo: string;
          }

          export interface Bar extends Base {
            type: 'bar';
            bar: number;
          }

          @Component({
            template: `
              @switch (value.type) {
                @case ('foo') {
                  {{ acceptsNumber(value.foo) }}
                }
              }
            `,
          })
          export class Main {
            value: Foo | Bar = { type: 'foo', foo: 'foo' };

            acceptsNumber(value: number) {
              return value;
            }
          }
        ",
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(
        msgs,
        vec!["Argument of type 'string' is not assignable to parameter of type 'number'."]
    );
}

#[test]
fn conditional_blocks_should_produce_a_diagnostic_if_switch_and_case_have_different_types() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @switch (expr) {
                @case (1) {
                  {{expr}}
                }
              }
            `,
          })
          export class Main {
            expr = true;
          }
        ",
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(
        msgs,
        vec!["Type 'number' is not comparable to type 'boolean'."]
    );
}

#[test]
fn conditional_blocks_should_narrow_the_type_in_listener_inside_switch_cases_with_expressions() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';
          @Component({
            template: `
              @switch (expr) {
                @case ('hello') {
                  <button (click)="acceptsNumber(expr)"></button>
                }
              }
            `,
          })
          export class Main {
            expr: 'hello' | 1 = 'hello';
            acceptsNumber(value: number) {
              return value;
            }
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
        vec!["Argument of type 'string' is not assignable to parameter of type 'number'."]
    );
}

#[test]
fn conditional_blocks_should_narrow_the_type_in_listener_inside_switch_default_case() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';
          @Component({
            template: `
              @switch (expr) {
                @case (1) {
                  One
                }
                @case (2) {
                  Two
                }
                @default {
                  <button (click)="acceptsNumber(expr)"></button>
                }
              }
            `,
          })
          export class Main {
            expr: 1 | 2 | 'hello' = 'hello';
            acceptsNumber(value: number) {
              return value;
            }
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
        vec!["Argument of type 'string' is not assignable to parameter of type 'number'."]
    );
}

#[test]
fn conditional_blocks_should_narrow_the_type_of_the_else_if_alias() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @if (typeof value === 'number') {
                {{acceptsNumber(value)}}
              } @else if (typeof value === 'string'; as alias) {
                {{acceptsNumber(alias)}}
              }
            `,
          })
          export class Main {
            value: string | number;

            acceptsNumber(value: number) {
              return value;
            }
          }
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Argument of type 'boolean' is not assignable to parameter of type 'number'."
    );
}

#[test]
fn conditional_blocks_should_handle_same_alias_name_for_if_and_else_if() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @if (value; as alias) {
                {{acceptsNumber(value)}}
              } @else if (value; as alias) {
                {{acceptsBoolean(alias)}}
              }
            `,
          })
          export class Main {
            value: boolean | string;

            acceptsNumber(value: number) {
              return value;
            }

            acceptsBoolean(value: boolean) {
              return value;
            }
          }
        ",
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(
        msgs,
        vec![
            "Argument of type 'string | true' is not assignable to parameter of type 'number'.  Type 'string' is not assignable to type 'number'.",
            "Argument of type 'string | true' is not assignable to parameter of type 'boolean'.  Type 'string' is not assignable to type 'boolean'.",
        ]
    );
}

// ---- describe('for loop blocks') (part 1) ----

#[test]
fn for_loop_blocks_should_check_bindings_inside_of_for_loop_blocks() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @for (item of items; track item) {
                {{does_not_exist_main}}
              } @empty {
                {{does_not_exist_empty}}
              }
            `,
          })
          export class Main {
            items = [];
          }
        ",
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(
        msgs,
        vec![
            "Property 'does_not_exist_main' does not exist on type 'Main'.",
            "Property 'does_not_exist_empty' does not exist on type 'Main'.",
        ]
    );
}

#[test]
fn for_loop_blocks_should_check_the_expression_of_a_for_loop_block() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: '@for (item of does_not_exist; track item) {hello}',
          })
          export class Main {}
        ",
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(
        msgs,
        vec!["Property 'does_not_exist' does not exist on type 'Main'."]
    );
}

#[test]
fn for_loop_blocks_should_check_the_type_of_the_item_of_a_for_loop_block() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: '@for (item of items; track item) { {{acceptsString(item)}} }',
          })
          export class Main {
            items = [1, 2, 3];

            acceptsString(value: string) {
              return value;
            }
          }
        ",
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(
        msgs,
        vec!["Argument of type 'number' is not assignable to parameter of type 'string'."]
    );
}

#[test]
fn for_loop_blocks_should_check_the_type_of_implicit_variables_for_loop_block() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @for (item of items; track item) {
                {{acceptsString($index)}}
                {{acceptsString($first)}}
                {{acceptsString($last)}}
                {{acceptsString($even)}}
                {{acceptsString($odd)}}
                {{acceptsString($count)}}
              }
            `,
          })
          export class Main {
            items = [];

            acceptsString(value: string) {
              return value;
            }
          }
        ",
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(
        msgs,
        vec![
            "Argument of type 'number' is not assignable to parameter of type 'string'.",
            "Argument of type 'boolean' is not assignable to parameter of type 'string'.",
            "Argument of type 'boolean' is not assignable to parameter of type 'string'.",
            "Argument of type 'boolean' is not assignable to parameter of type 'string'.",
            "Argument of type 'boolean' is not assignable to parameter of type 'string'.",
            "Argument of type 'number' is not assignable to parameter of type 'string'.",
        ]
    );
}

#[test]
fn for_loop_blocks_should_check_the_type_of_aliased_implicit_variables_for_loop_block() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @for (item of items; track item; let i = $index, f = $first, l = $last, e = $even, o = $odd, c = $count) {
                {{acceptsString(i)}}
                {{acceptsString(f)}}
                {{acceptsString(l)}}
                {{acceptsString(e)}}
                {{acceptsString(o)}}
                {{acceptsString(c)}}
              }
            `,
          })
          export class Main {
            items = [];

            acceptsString(value: string) {
              return value;
            }
          }
        ",
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(
        msgs,
        vec![
            "Argument of type 'number' is not assignable to parameter of type 'string'.",
            "Argument of type 'boolean' is not assignable to parameter of type 'string'.",
            "Argument of type 'boolean' is not assignable to parameter of type 'string'.",
            "Argument of type 'boolean' is not assignable to parameter of type 'string'.",
            "Argument of type 'boolean' is not assignable to parameter of type 'string'.",
            "Argument of type 'number' is not assignable to parameter of type 'string'.",
        ]
    );
}

#[test]
fn for_loop_blocks_should_not_expose_variables_from_the_main_block_to_the_empty_block() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @for (item of items; track item) {
                Hello
              } @empty {
                {{item}} {{$index}}
              }
            `,
          })
          export class Main {
            items = [];
          }
        ",
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(
        msgs,
        vec![
            "Property 'item' does not exist on type 'Main'. Did you mean 'items'?",
            "Property '$index' does not exist on type 'Main'.",
        ]
    );
}

#[test]
fn for_loop_blocks_should_continue_exposing_implicit_loop_variables_under_their_old_names_when_they_are_aliased()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
            import {Component} from '@angular/core';

            @Component({
              template: '@for (item of items; track item; let alias = $index) { {{acceptsString($index)}} }',
            })
            export class Main {
              items = [];
              acceptsString(str: string) {}
            }
          ",
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(
        msgs,
        vec!["Argument of type 'number' is not assignable to parameter of type 'string'."]
    );
}

#[test]
fn for_loop_blocks_should_not_be_able_to_write_to_loop_template_variables() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @for (item of items; track item) {
                <button (click)="$index = 1"></button>
              }
            `,
          })
          export class Main {
            items = [];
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
            "Cannot use variable '$index' as the left-hand side of an assignment expression. Template variables are read-only."
        ]
    );
}

#[test]
fn for_loop_blocks_should_not_be_able_to_write_to_loop_template_variables_in_a_two_way_binding() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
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
              @for (item of items; track item) {
                <button twoWayDir [(value)]="$index"></button>
              }
            `,
            imports: [TwoWayDir]
          })
          export class Main {
            items = [];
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
            "Cannot use a non-signal variable '$index' in a two-way binding expression. Template variables are read-only."
        ]
    );
}

#[test]
fn for_loop_blocks_should_allow_writes_to_signal_based_template_variables_in_two_way_bindings() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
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
              @for (current of signals; track current) {
                <button twoWayDir [(value)]="current"></button>
              }
            `,
            imports: [TwoWayDir]
          })
          export class Main {
            signals = [signal(1)];
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn for_loop_blocks_should_check_the_track_expression_of_a_for_loop_block() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: '@for (item of items; track does_not_exist) {}',
          })
          export class Main {
            items = [];
          }
        ",
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(
        msgs,
        vec!["Property 'does_not_exist' does not exist on type 'Main'."]
    );
}

#[test]
fn for_loop_blocks_should_check_the_item_in_the_tracking_expression() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: '@for (item of items; track trackingFn(item)) {}',
          })
          export class Main {
            items = [1, 2, 3];

            trackingFn(value: string) {
              return value;
            }
          }
        ",
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(
        msgs,
        vec!["Argument of type 'number' is not assignable to parameter of type 'string'."]
    );
}

#[test]
fn for_loop_blocks_should_check_index_in_the_tracking_expression() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: '@for (item of items; track trackingFn($index)) {}',
          })
          export class Main {
            items = [];

            trackingFn(value: string) {
              return value;
            }
          }
        ",
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(
        msgs,
        vec!["Argument of type 'number' is not assignable to parameter of type 'string'."]
    );
}

#[test]
fn for_loop_blocks_should_check_an_aliased_index_in_the_tracking_expression() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: '@for (item of items; let i = $index; track trackingFn(i)) {}',
          })
          export class Main {
            items = [];

            trackingFn(value: string) {
              return value;
            }
          }
        ",
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(
        msgs,
        vec!["Argument of type 'number' is not assignable to parameter of type 'string'."]
    );
}

#[test]
fn for_loop_blocks_should_not_allow_usages_of_loop_context_variables_inside_the_tracking_expression()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "/test.ts",
        r"
          import { Component } from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template: '@for (item of items; track $index + $count) {}',
          })
          export class TestCmp {
            items = [];
          }
        ",
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(
        msgs,
        vec![
            "Cannot access '$count' inside of a track expression. Only 'item', '$index' and properties on the containing component are available to this expression."
        ]
    );
}

#[test]
fn for_loop_blocks_should_not_allow_usages_of_aliased_loop_context_variables_inside_the_tracking_expression()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "/test.ts",
        r"
              import { Component } from '@angular/core';

              @Component({
                selector: 'test-cmp',
                template: '@for (item of items; let c = $count; track $index + c) {}',
              })
              export class TestCmp {
                items = [];
              }
            ",
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(
        msgs,
        vec![
            "Cannot access 'c' inside of a track expression. Only 'item', '$index' and properties on the containing component are available to this expression."
        ]
    );
}

#[test]
fn for_loop_blocks_should_not_allow_usages_of_local_references_within_the_same_template_inside_the_tracking_expression()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "/test.ts",
        r"
            import { Component } from '@angular/core';

            @Component({
              selector: 'test-cmp',
              template: `
                <input #ref/>
                @for (item of items; track $index + ref.value) {}
              `,
            })
            export class TestCmp {
              items = [];
            }
          ",
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(
        msgs,
        vec![
            "Cannot access 'ref' inside of a track expression. Only 'item', '$index' and properties on the containing component are available to this expression."
        ]
    );
}

#[test]
fn for_loop_blocks_should_not_allow_usages_of_local_references_outside_of_the_template_in_the_tracking_expression()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "/test.ts",
        r"
            import { Component } from '@angular/core';

            @Component({
              selector: 'test-cmp',
              template: `
                <input #ref/>

                <ng-template>
                  @for (item of items; track $index + ref.value) {}
                </ng-template>
              `,
            })
            export class TestCmp {
              items = [];
            }
          ",
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(
        msgs,
        vec![
            "Cannot access 'ref' inside of a track expression. Only 'item', '$index' and properties on the containing component are available to this expression."
        ]
    );
}

#[test]
fn for_loop_blocks_should_not_allow_usages_of_parent_template_variables_inside_the_tracking_expression()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "/test.ts",
        r"
            import { Component } from '@angular/core';

            @Component({
              selector: 'test-cmp',
              template: `
                <ng-template let-foo>
                  @for (item of items; track $index + foo.value) {}
                </ng-template>
              `,
            })
            export class TestCmp {
              items: {value: number}[] = [];
            }
          ",
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(
        msgs,
        vec![
            "Cannot access 'foo' inside of a track expression. Only 'item', '$index' and properties on the containing component are available to this expression."
        ]
    );
}

#[test]
fn for_loop_blocks_should_not_allow_usages_of_parent_loop_variables_inside_the_tracking_expression()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "/test.ts",
        r"
          import { Component } from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template: `
              @for (parent of items; track $index) {
                @for (item of parent.items; track parent) {}
              }
            `,
          })
          export class TestCmp {
            items: {items: any[]}[] = [];
          }
        ",
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(
        msgs,
        vec![
            "Cannot access 'parent' inside of a track expression. Only 'item', '$index' and properties on the containing component are available to this expression."
        ]
    );
}

#[test]
fn for_loop_blocks_should_not_allow_usages_of_aliased_if_block_variables_inside_the_tracking_expression()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "/test.ts",
        r"
            import { Component } from '@angular/core';

            @Component({
              selector: 'test-cmp',
              template: `
                @if (expr; as alias) {
                  @for (item of items; track $index + alias) {}
                }
              `,
            })
            export class TestCmp {
              expr = 1;
              items = [];
            }
          ",
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(
        msgs,
        vec![
            "Cannot access 'alias' inside of a track expression. Only 'item', '$index' and properties on the containing component are available to this expression."
        ]
    );
}

#[test]
fn for_loop_blocks_should_not_allow_usages_of_pipes_inside_the_tracking_expression() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "/test.ts",
        r"
          import { Component, Pipe } from '@angular/core';

          @Pipe({name: 'test'})
          export class TestPipe {
            transform(value: any) {
              return value;
            }
          }

          @Component({
            selector: 'test-cmp',
            imports: [TestPipe],
            template: '@for (item of items; track item | test) {}',
          })
          export class TestCmp {
            items = [];
          }
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(top_level_message(&diags[0]).contains("Cannot use pipes in track expressions"));
}
