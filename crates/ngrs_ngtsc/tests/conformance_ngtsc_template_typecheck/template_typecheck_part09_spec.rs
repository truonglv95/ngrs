// 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/template_typecheck_spec.ts`
// (lines 7918-9209).

use serde_json::json;

use super::test_support::{NgtscTestEnvironment, flatten_diagnostic_message_with};

// ---- describe('for loop blocks') (part 2) ----

#[test]
fn for_loop_blocks_should_allow_nullable_values_in_loop_expression() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component, Pipe} from '@angular/core';

          @Pipe({name: 'fakeAsync'})
          export class FakeAsyncPipe {
            transform<T>(value: Iterable<T>): Iterable<T> | null | undefined {
              return null;
            }
          }

          @Component({
            template: `
              @for (item of items | fakeAsync; track item) {
                {{item}}
              }
            `,
            imports: [FakeAsyncPipe]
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
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn for_loop_blocks_should_enforce_that_the_loop_expression_is_iterable() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @for (item of items; track item) {
                {{item}}
              }
            `,
          })
          export class Main {
            items = 123;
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
        vec!["Type 'number' must have a '[Symbol.iterator]()' method that returns an iterator."]
    );
}

#[test]
fn for_loop_blocks_should_report_diagnostics_within_sub_expressions_of_compound_for_loop_expressions()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @for (item of items && does_not_exist; track item) {
                {{item}}
              }
            `,
          })
          export class Main {
            items = [1, 2, 3];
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
fn for_loop_blocks_should_report_diagnostics_on_invalid_arguments_in_compound_for_loop_expressions()
{
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @for (item of items && items.slice('not_a_number'); track item) {
                {{item}}
              }
            `,
          })
          export class Main {
            items = [1, 2, 3];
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
fn for_loop_blocks_should_report_diagnostics_on_ternary_expressions_in_for_loop_expressions() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @for (item of condition ? not_found : items; track item) {
                {{item}}
              }
            `,
          })
          export class Main {
            condition = true;
            items = [1, 2, 3];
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
        vec!["Property 'not_found' does not exist on type 'Main'."]
    );
}

#[test]
fn for_loop_blocks_should_report_diagnostics_on_nested_property_reads_in_for_loop_expressions() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @for (item of nested.does_not_exist; track item) {
                {{item}}
              }
            `,
          })
          export class Main {
            nested = {a: 1};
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
        vec!["Property 'does_not_exist' does not exist on type '{ a: number; }'."]
    );
}

#[test]
fn for_loop_blocks_should_report_diagnostics_when_calling_functions_with_invalid_arguments_in_for_loop_expressions()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @for (item of getItems('invalid'); track item) {
                {{item}}
              }
            `,
          })
          export class Main {
            getItems(count: number): string[] {
              return [];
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
fn for_loop_blocks_should_report_diagnostics_when_iterating_over_an_un_narrowed_async_pipe_result_with_empty_array_fallback()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component, Pipe} from '@angular/core';

          interface Subscribable<T> {
            subscribe(observer: any): any;
          }

          @Pipe({name: 'async'})
          export class AsyncPipe {
            transform<T>(value: Subscribable<T> | Promise<T> | null | undefined): T | null {
              return null;
            }
          }

          @Component({
            template: `
              @for (a of (x | async) || []; track a) {
                {{a}}
              }
            `,
            imports: [AsyncPipe],
          })
          export class Main {
            x: any;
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
        vec!["Type '{}' must have a '[Symbol.iterator]()' method that returns an iterator."]
    );
}

#[test]
fn for_loop_blocks_should_not_report_diagnostics_when_iterating_over_a_typed_async_pipe_result_with_empty_array_fallback()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component, Pipe} from '@angular/core';

          interface Subscribable<T> {
            subscribe(observer: any): any;
          }

          @Pipe({name: 'async'})
          export class AsyncPipe {
            transform<T>(value: Subscribable<T> | Promise<T> | null | undefined): T | null {
              return null;
            }
          }

          @Component({
            template: `
              @for (a of (x | async) || []; track a) {
                {{a}}
              }
            `,
            imports: [AsyncPipe],
          })
          export class Main {
            x!: Subscribable<number[]>;
          }
        ",
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(msgs, Vec::<String>::new());
}

#[test]
fn for_loop_blocks_should_check_for_loop_variables_with_the_same_name_as_built_in_globals() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, Input} from '@angular/core';

          @Directive({
            selector: '[dir]'
          })
          export class Dir {
            @Input('dir') value!: string;
          }

          @Component({
            imports: [Dir],
            template: `
              @for (document of documents; track document) {
                <button [dir]="document" (click)="$event.stopPropagation()"></button>
              }
            `,
          })
          export class Main {
            documents = [1, 2, 3];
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
        vec!["Type 'number' is not assignable to type 'string'."]
    );
}

#[test]
fn for_loop_blocks_should_type_check_a_for_loop_without_a_track_expression() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @for (item of items) {
                {{does_not_exist}}
              }
            `,
          })
          export class Main {
            items = [];
          }
        ",
    );

    let diags = env.drive_diagnostics();
    let mut msgs: Vec<String> = diags
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    msgs.sort();
    assert_eq!(
        msgs,
        vec![
            "@for loop must have a \"track\" expression",
            "Property 'does_not_exist' does not exist on type 'Main'.",
        ]
    );
}

// ---- describe('control flow content projection diagnostics') ----

#[test]
fn content_projection_should_report_when_an_if_block_prevents_an_element_from_being_projected() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'comp',
            template: '<ng-content/> <ng-content select="bar, [foo]"/>',
          })
          class Comp {}

          @Component({
            imports: [Comp],
            template: `
              <comp>
                @if (true) {
                  <div foo></div>
                  breaks projection
                }
              </comp>
            `,
          })
          class TestCmp {}
        "#,
    );

    let diags: Vec<String> = env
        .drive_diagnostics()
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(diags.len(), 1);
    assert!(diags[0].contains(
        "Node matches the \"bar, [foo]\" slot of the \"Comp\" component, but will not be projected into the specific slot because the surrounding @if has more than one node at its root."
    ));
}

#[test]
fn content_projection_should_suggest_ng_project_as_in_the_error_message_for_targeted_slots() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'comp',
            template: '<ng-content select="[foo]"/> <ng-content/>',
          })
          class Comp {}

          @Component({
            imports: [Comp],
            template: `
              <comp>
                @if (true) {
                  <div foo></div>
                  <span>other content</span>
                }
              </comp>
            `,
          })
          class TestCmp {}
        "#,
    );

    let diags: Vec<String> = env
        .drive_diagnostics()
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(diags.len(), 1);
    assert!(diags[0].contains("ngProjectAs=\"[foo]\""));
    assert!(diags[0].contains("all nodes in the block should be projected into the same slot"));
    assert!(diags[0].contains("nodes in the block target different slots"));
}

#[test]
fn content_projection_should_report_when_an_if_block_prevents_a_template_from_being_projected() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'comp',
            template: '<ng-content/> <ng-content select="bar, [foo]"/>',
          })
          class Comp {}

          @Component({
            imports: [Comp],
            template: `
              <comp>
                @if (true) {
                  <ng-template foo></ng-template>
                  breaks projection
                }
              </comp>
            `,
          })
          class TestCmp {}
        "#,
    );

    let diags: Vec<String> = env
        .drive_diagnostics()
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(diags.len(), 1);
    assert!(diags[0].contains(
        "Node matches the \"bar, [foo]\" slot of the \"Comp\" component, but will not be projected into the specific slot because the surrounding @if has more than one node at its root."
    ));
}

#[test]
fn content_projection_should_report_when_an_else_block_prevents_content_projection() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'comp',
            template: '<ng-content select="[foo]"/> <ng-content select="[bar]"/>',
          })
          class Comp {}

          @Component({
            imports: [Comp],
            template: `
              <comp>
                @if (expr) {
                  <div foo></div>
                } @else {
                  <div bar></div>
                  breaks projection
                }
              </comp>
            `,
          })
          class TestCmp {
            expr = 0;
          }
        "#,
    );

    let diags: Vec<String> = env
        .drive_diagnostics()
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(diags.len(), 1);
    assert!(diags[0].contains(
        "Node matches the \"[bar]\" slot of the \"Comp\" component, but will not be projected into the specific slot because the surrounding @else has more than one node at its root."
    ));
}

#[test]
fn content_projection_should_report_when_an_else_if_block_prevents_content_projection() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'comp',
            template: '<ng-content select="[foo]"/> <ng-content select="[bar]"/> <ng-content select="[baz]"/>',
          })
          class Comp {}

          @Component({
            imports: [Comp],
            template: `
              <comp>
                @if (expr === 1) {
                  <div foo></div>
                } @else if (expr === 2) {
                  <div bar></div>
                  breaks projection
                } @else {
                  <div baz></div>
                }
              </comp>
            `,
          })
          class TestCmp {
            expr = 0;
          }
        "#,
    );

    let diags: Vec<String> = env
        .drive_diagnostics()
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(diags.len(), 1);
    assert!(diags[0].contains(
        "Node matches the \"[bar]\" slot of the \"Comp\" component, but will not be projected into the specific slot because the surrounding @else if has more than one node at its root."
    ));
}

#[test]
fn content_projection_should_report_when_an_for_block_prevents_content_from_being_projected() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'comp',
            template: '<ng-content/> <ng-content select="bar, [foo]"/>',
          })
          class Comp {}

          @Component({
            imports: [Comp],
            template: `
              <comp>
                @for (i of [1, 2, 3]; track i) {
                  <div foo></div>
                  breaks projection
                }
              </comp>
            `,
          })
          class TestCmp {}
        "#,
    );

    let diags: Vec<String> = env
        .drive_diagnostics()
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(diags.len(), 1);
    assert!(diags[0].contains(
        "Node matches the \"bar, [foo]\" slot of the \"Comp\" component, but will not be projected into the specific slot because the surrounding @for has more than one node at its root."
    ));
}

#[test]
fn content_projection_should_report_when_an_empty_block_prevents_content_from_being_projected() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'comp',
            template: '<ng-content/> <ng-content select="bar, [foo]"/>',
          })
          class Comp {}

          @Component({
            imports: [Comp],
            template: `
              <comp>
                @for (i of [1, 2, 3]; track i) {

                } @empty {
                  <div foo></div>
                  breaks projection
                }
              </comp>
            `,
          })
          class TestCmp {}
        "#,
    );

    let diags: Vec<String> = env
        .drive_diagnostics()
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(diags.len(), 1);
    assert!(diags[0].contains(
        "Node matches the \"bar, [foo]\" slot of the \"Comp\" component, but will not be projected into the specific slot because the surrounding @empty has more than one node at its root."
    ));
}

#[test]
fn content_projection_should_report_nodes_that_are_targeting_different_slots_but_cannot_be_projected()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'comp',
            template: '<ng-content select="[foo]"/> <ng-content select="[bar]"/>',
          })
          class Comp {}

          @Component({
            imports: [Comp],
            template: `
              <comp>
                @if (true) {
                  <div foo></div>
                  <div bar></div>
                }
              </comp>
            `,
          })
          class TestCmp {}
        "#,
    );

    let diags: Vec<String> = env
        .drive_diagnostics()
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(diags.len(), 2);
    assert!(
        diags[0]
            .contains("Node matches the \"[foo]\" slot of the \"Comp\" component, but will not be projected")
    );
    assert!(
        diags[1]
            .contains("Node matches the \"[bar]\" slot of the \"Comp\" component, but will not be projected")
    );
}

#[test]
fn content_projection_should_report_nodes_that_are_targeting_the_same_slot_but_cannot_be_projected()
{
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'comp',
            template: '<ng-content select="[foo]"/>',
          })
          class Comp {}

          @Component({
            imports: [Comp],
            template: `
              <comp>
                @if (true) {
                  <div foo></div>
                  <span foo></span>
                }
              </comp>
            `,
          })
          class TestCmp {}
        "#,
    );

    let diags: Vec<String> = env
        .drive_diagnostics()
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(diags.len(), 2);
    assert!(
        diags[0]
            .contains("Node matches the \"[foo]\" slot of the \"Comp\" component, but will not be projected")
    );
    assert!(
        diags[1]
            .contains("Node matches the \"[foo]\" slot of the \"Comp\" component, but will not be projected")
    );
}

#[test]
fn content_projection_should_report_when_preserve_whitespaces_may_affect_content_projection() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'comp',
            template: '<ng-content select="[foo]"/>',
          })
          class Comp {}

          @Component({
            imports: [Comp],
            preserveWhitespaces: true,
            template: `
              <comp>
                @if (true) {
                  <div foo></div>
                }
              </comp>
            `,
          })
          class TestCmp {}
        "#,
    );

    let diags: Vec<String> = env
        .drive_diagnostics()
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(diags.len(), 1);
    assert!(diags[0].contains("Node matches the \"[foo]\" slot of the \"Comp\" component"));
    assert!(diags[0].contains(
        "Note: the host component has `preserveWhitespaces: true` which may cause whitespace to affect content projection."
    ));
}

#[test]
fn content_projection_should_not_report_when_there_is_only_one_root_node() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'comp',
            template: '<ng-content select="[foo]"/>',
          })
          class Comp {}

          @Component({
            imports: [Comp],
            template: `
              <comp>
                @if (true) {
                  <div foo></div>
                }
              </comp>
            `,
          })
          class TestCmp {}
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn content_projection_should_not_report_when_there_are_comments_at_the_root_of_the_control_flow_node()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'comp',
            template: '<ng-content select="[foo]"/>',
          })
          class Comp {}

          @Component({
            imports: [Comp],
            template: `
              <comp>
                @if (true) {
                  <!-- before -->
                  <div foo></div>
                  <!-- after -->
                }
              </comp>
            `,
          })
          class TestCmp {}
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn content_projection_should_not_report_when_there_are_let_declarations_at_the_root_of_the_control_flow_node()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'comp',
            template: '<ng-content/> <ng-content select="[foo]"/>',
          })
          class Comp {}

          @Component({
            imports: [Comp],
            template: `
              <comp>
                @if (true) {
                  @let value = 1;
                  <div foo>{{value}}</div>
                }
              </comp>
            `,
          })
          class TestCmp {}
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn content_projection_should_report_when_there_are_let_declarations_and_multiple_nodes_at_the_root_of_the_control_flow_node()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'comp',
            template: '<ng-content/> <ng-content select="[foo]"/>',
          })
          class Comp {}

          @Component({
            imports: [Comp],
            template: `
              <comp>
                @if (true) {
                  @let value = 1;
                  <div foo>{{value}}</div>
                  breaks projection
                }
              </comp>
            `,
          })
          class TestCmp {}
        "#,
    );

    let diags: Vec<String> = env
        .drive_diagnostics()
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(diags.len(), 1);
    assert!(diags[0].contains(
        "Node matches the \"[foo]\" slot of the \"Comp\" component, but will not be projected into the specific slot because the surrounding @if has more than one node at its root."
    ));
}

#[test]
fn content_projection_should_not_report_when_the_component_only_has_a_catch_all_slot() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            selector: 'comp',
            template: '<ng-content/>',
          })
          class Comp {}

          @Component({
            imports: [Comp],
            template: `
              <comp>
                @if (true) {
                  <div foo></div>
                  breaks projection
                }
              </comp>
            `,
          })
          class TestCmp {}
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn content_projection_should_allow_the_content_projection_diagnostic_to_be_disabled_individually() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({
            "strictTemplates": true,
            "extendedDiagnostics": {
                "checks": {
                    "controlFlowPreventingContentProjection": "suppress",
                },
            },
        }),
        None,
        None,
    );
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'comp',
            template: '<ng-content/> <ng-content select="bar, [foo]"/>',
          })
          class Comp {}

          @Component({
            imports: [Comp],
            template: `
              <comp>
                @if (true) {
                  <div foo></div>
                  breaks projection
                }
              </comp>
            `,
          })
          class TestCmp {}
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn content_projection_should_allow_the_content_projection_diagnostic_to_be_disabled_via_default_category()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({
            "strictTemplates": true,
            "extendedDiagnostics": {
                "defaultCategory": "suppress",
            },
        }),
        None,
        None,
    );
    env.write(
        "test.ts",
        r#"
              import {Component} from '@angular/core';

              @Component({
                selector: 'comp',
                template: '<ng-content/> <ng-content select="bar, [foo]"/>',
              })
              class Comp {}

              @Component({
                imports: [Comp],
                template: `
                  <comp>
                    @if (true) {
                      <div foo></div>
                      breaks projection
                    }
                  </comp>
                `,
              })
              class TestCmp {}
            "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn content_projection_should_report_when_an_case_block_prevents_an_element_from_being_projected() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'comp',
            template: '<ng-content/> <ng-content select="bar, [foo]"/>',
          })
          class Comp {}

          @Component({
            imports: [Comp],
            template: `
              <comp>
                @switch (expr) {
                  @case (1) {
                    <div foo></div>
                    breaks projection
                  }
                }
              </comp>
            `,
          })
          class TestCmp {
            expr = 1;
          }
        "#,
    );

    let diags: Vec<String> = env
        .drive_diagnostics()
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(diags.len(), 1);
    assert!(diags[0].contains(
        "Node matches the \"bar, [foo]\" slot of the \"Comp\" component, but will not be projected into the specific slot because the surrounding @case has more than one node at its root."
    ));
}

#[test]
fn content_projection_should_report_when_an_default_block_prevents_an_element_from_being_projected()
{
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'comp',
            template: '<ng-content select="[foo]"/> <ng-content select="[bar]"/>',
          })
          class Comp {}

          @Component({
            imports: [Comp],
            template: `
              <comp>
                @switch (expr) {
                  @case (1) {
                    <div foo></div>
                  }
                  @default {
                    <div bar></div>
                    breaks projection
                  }
                }
              </comp>
            `,
          })
          class TestCmp {
            expr = 2;
          }
        "#,
    );

    let diags: Vec<String> = env
        .drive_diagnostics()
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(diags.len(), 1);
    assert!(diags[0].contains(
        "Node matches the \"[bar]\" slot of the \"Comp\" component, but will not be projected into the specific slot because the surrounding @default has more than one node at its root."
    ));
}

#[test]
fn content_projection_should_report_when_an_boundary_block_prevents_an_element_from_being_projected()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'comp',
            template: '<ng-content/> <ng-content select="bar, [foo]"/>',
          })
          class Comp {}

          @Component({
            imports: [Comp],
            template: `
              <comp>
                @boundary {
                  <div foo></div>
                  breaks projection
                }
              </comp>
            `,
          })
          class TestCmp {}
        "#,
    );

    let diags: Vec<String> = env
        .drive_diagnostics()
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(diags.len(), 1);
    assert!(diags[0].contains(
        "Node matches the \"bar, [foo]\" slot of the \"Comp\" component, but will not be projected into the specific slot because the surrounding @boundary has more than one node at its root."
    ));
}

#[test]
fn content_projection_should_not_report_when_an_boundary_block_has_only_one_root_node() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'comp',
            template: '<ng-content/> <ng-content select="bar, [foo]"/>',
          })
          class Comp {}

          @Component({
            imports: [Comp],
            template: `
              <comp>
                @boundary {
                  <div foo></div>
                }
              </comp>
            `,
          })
          class TestCmp {}
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn content_projection_should_not_report_when_an_boundary_block_with_one_root_node_has_an_error_block()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'comp',
            template: '<ng-content/> <ng-content select="bar, [foo]"/>',
          })
          class Comp {}

          @Component({
            imports: [Comp],
            template: `
              <comp>
                @boundary {
                  <div foo></div>
                } @error {
                  <div foo></div>
                  fallback
                }
              </comp>
            `,
          })
          class TestCmp {}
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn content_projection_should_report_when_the_component_being_projected_into_is_declared_in_another_file()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "comp.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'comp',
            template: '<ng-content/> <ng-content select="bar, [foo]"/>',
          })
          export class Comp {}
        "#,
    );
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';
          import {Comp} from './comp';

          @Component({
            imports: [Comp],
            template: `
              <comp>
                @if (true) {
                  <div foo></div>
                  breaks projection
                }
              </comp>
            `,
          })
          class TestCmp {}
        ",
    );

    let diags: Vec<String> = env
        .drive_diagnostics()
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(diags.len(), 1);
    assert!(diags[0].contains(
        "Node matches the \"bar, [foo]\" slot of the \"Comp\" component, but will not be projected into the specific slot because the surrounding @if has more than one node at its root."
    ));
}

#[test]
fn content_projection_should_report_when_the_component_being_projected_into_has_an_external_template()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write("comp.html", r#"<ng-content/> <ng-content select="bar, [foo]"/>"#);
    env.write(
        "comp.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            selector: 'comp',
            templateUrl: './comp.html',
          })
          export class Comp {}
        ",
    );
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';
          import {Comp} from './comp';

          @Component({
            imports: [Comp],
            template: `
              <comp>
                @if (true) {
                  <div foo></div>
                  breaks projection
                }
              </comp>
            `,
          })
          class TestCmp {}
        ",
    );

    let diags: Vec<String> = env
        .drive_diagnostics()
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(diags.len(), 1);
    assert!(diags[0].contains(
        "Node matches the \"bar, [foo]\" slot of the \"Comp\" component, but will not be projected into the specific slot because the surrounding @if has more than one node at its root."
    ));
}

#[test]
fn content_projection_should_report_when_the_component_being_projected_into_comes_from_a_d_ts_file()
{
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "node_modules/external/index.d.ts",
        r#"
          import * as i0 from '@angular/core';

          export declare class Comp {
            static ɵcmp: i0.ɵɵComponentDeclaration<Comp, "comp", never, {}, {}, never, ["*", "bar, [foo]"], true, never>;
          }
        "#,
    );
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';
          import {Comp} from 'external';

          @Component({
            imports: [Comp],
            template: `
              <comp>
                @if (true) {
                  <div foo></div>
                  breaks projection
                }
              </comp>
            `,
          })
          class TestCmp {}
        ",
    );

    let diags: Vec<String> = env
        .drive_diagnostics()
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(diags.len(), 1);
    assert!(diags[0].contains(
        "Node matches the \"bar, [foo]\" slot of the \"Comp\" component, but will not be projected into the specific slot because the surrounding @if has more than one node at its root."
    ));
}

#[test]
fn content_projection_should_work_with_switch_block_declared_in_an_ng_template_with_template_scoped_variables()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"import {Component} from '@angular/core';
           import {CommonModule} from '@angular/common';

          @Component({
            imports: [CommonModule],
            template: `
                <ng-template #template let-foo="fooValue" let-bar="fooValue">
                  @switch (bar) {
                    @case (foo) {
                      {{bar}}
                    }
                  }
                </ng-template>

                <ng-container *ngTemplateOutlet="template; context: {fooValue: expr}"></ng-container>
            `,
          })
          class TestCmp {
            expr = 2;
          }
        "#,
    );
    let diags: Vec<String> = env
        .drive_diagnostics()
        .iter()
        .map(|d| flatten_diagnostic_message_with(d, ""))
        .collect();
    assert_eq!(diags.len(), 0);
}
