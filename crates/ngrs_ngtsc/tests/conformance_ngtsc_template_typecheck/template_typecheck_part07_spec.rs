// 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/template_typecheck_spec.ts`
// (lines 5728-6899).

use ngrs_ngtsc::diagnostics::NgDiagnostic;
use serde_json::json;

use super::test_support::{NgtscTestEnvironment, top_level_message};

// ---- describe('host directives') ----

#[test]
fn host_directives_should_check_bindings_to_host_directive_inputs() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, NgModule, Input} from '@angular/core';

          @Directive()
          class HostDir {
            @Input() input: number;
            @Input() otherInput: string;
          }

          @Directive({
            selector: '[dir]',
            hostDirectives: [{directive: HostDir, inputs: ['input', 'otherInput: alias']}],
            standalone: false,
          })
          class Dir {}

          @Component({
            selector: 'test',
            template: '<div dir [input]="person.name" [alias]="person.age"></div>',
            standalone: false,
          })
          class TestCmp {
            person: {
              name: string;
              age: number;
            };
          }

          @NgModule({
            declarations: [TestCmp, Dir],
          })
          class Module {}
        "#,
    );

    let messages: Vec<String> = env
        .drive_diagnostics()
        .iter()
        .map(|d| top_level_message(d).to_owned())
        .collect();

    assert_eq!(
        messages,
        vec![
            "Type 'string' is not assignable to type 'number'.",
            "Type 'number' is not assignable to type 'string'.",
        ]
    );
}

#[test]
fn host_directives_should_check_bindings_to_host_directive_outputs() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, NgModule, Output, EventEmitter} from '@angular/core';

          @Directive()
          class HostDir {
            @Output() stringEvent = new EventEmitter<string>();
            @Output() numberEvent = new EventEmitter<number>();
          }

          @Directive({
            selector: '[dir]',
            hostDirectives: [
              {directive: HostDir, outputs: ['stringEvent', 'numberEvent: numberAlias']}
            ],
            standalone: false,
          })
          class Dir {}

          @Component({
            selector: 'test',
            template: `
              <div
                dir
                (numberAlias)="handleStringEvent($event)"
                (stringEvent)="handleNumberEvent($event)"></div>
            `,
            standalone: false,
          })
          class TestCmp {
            handleStringEvent(event: string): void {}
            handleNumberEvent(event: number): void {}
          }

          @NgModule({
            declarations: [TestCmp, Dir],
          })
          class Module {}
        "#,
    );

    let messages: Vec<String> = env
        .drive_diagnostics()
        .iter()
        .map(|d| top_level_message(d).to_owned())
        .collect();

    assert_eq!(
        messages,
        vec![
            "Argument of type 'number' is not assignable to parameter of type 'string'.",
            "Argument of type 'string' is not assignable to parameter of type 'number'.",
        ]
    );
}

#[test]
fn host_directives_should_not_pick_up_host_directive_inputs_outputs_that_have_not_been_exposed() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, NgModule, Input, Output} from '@angular/core';

          @Directive()
          class HostDir {
            @Input() input: number;
            @Output() output: string;
          }

          @Directive({
            selector: '[dir]',
            hostDirectives: [HostDir],
            standalone: false,
          })
          class Dir {}

          @Component({
            selector: 'test',
            template: '<div dir [input]="person.name" (output)="handleStringEvent($event)"></div>',
            standalone: false,
          })
          class TestCmp {
            person: {
              name: string;
            };
            handleStringEvent(event: string): void {}
          }

          @NgModule({
            declarations: [TestCmp, Dir],
          })
          class Module {}
        "#,
    );

    let mut messages: Vec<String> = env
        .drive_diagnostics()
        .iter()
        .map(|d| top_level_message(d).to_owned())
        .collect();
    messages.sort();

    assert_eq!(messages.len(), 2);
    assert_eq!(
        messages[0],
        "Argument of type 'Event' is not assignable to parameter of type 'string'."
    );
    assert!(
        messages[1].starts_with(
            "Can't bind to 'input' since it isn't a known property of 'div'. Find more at "
        ),
        "Unexpected message: {}",
        messages[1]
    );
}

#[test]
fn host_directives_should_check_references_to_host_directives() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, NgModule, Output, EventEmitter} from '@angular/core';

          @Directive({
            exportAs: 'hostDir',
          })
          class HostDir {}

          @Directive({
            selector: '[dir]',
            hostDirectives: [HostDir],
            standalone: false,
          })
          class Dir {}

          @Component({
            selector: 'test',
            template: '<div dir #hostDir="hostDir">{{ render(hostDir) }}</div>',
            standalone: false,
          })
          class TestCmp {
            render(input: string): string { return input; }
          }

          @NgModule({
            declarations: [TestCmp, Dir],
          })
          class Module {}
        "#,
    );

    let messages: Vec<String> = env
        .drive_diagnostics()
        .iter()
        .map(|d| top_level_message(d).to_owned())
        .collect();

    assert_eq!(
        messages,
        vec!["Argument of type 'HostDir' is not assignable to parameter of type 'string'."]
    );
}

#[test]
fn host_directives_should_check_bindings_to_inherited_host_directive_inputs() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, NgModule, Input} from '@angular/core';

          @Directive()
          class HostDirParent {
            @Input() input: number;
            @Input() otherInput: string;
          }

          @Directive()
          class HostDir extends HostDirParent {}

          @Directive({
            selector: '[dir]',
            hostDirectives: [{directive: HostDir, inputs: ['input', 'otherInput: alias']}],
            standalone: false,
          })
          class Dir {}

          @Component({
            selector: 'test',
            template: '<div dir [input]="person.name" [alias]="person.age"></div>',
            standalone: false,
          })
          class TestCmp {
            person: {
              name: string;
              age: number;
            };
          }

          @NgModule({
            declarations: [TestCmp, Dir],
          })
          class Module {}
        "#,
    );

    let messages: Vec<String> = env
        .drive_diagnostics()
        .iter()
        .map(|d| top_level_message(d).to_owned())
        .collect();

    assert_eq!(
        messages,
        vec![
            "Type 'string' is not assignable to type 'number'.",
            "Type 'number' is not assignable to type 'string'.",
        ]
    );
}

#[test]
fn host_directives_should_check_bindings_to_inherited_host_directive_outputs() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, NgModule, Output, EventEmitter} from '@angular/core';

          @Directive()
          class HostDirParent {
            @Output() stringEvent = new EventEmitter<string>();
            @Output() numberEvent = new EventEmitter<number>();
          }

          @Directive()
          class HostDir extends HostDirParent {}

          @Directive({
            selector: '[dir]',
            hostDirectives: [
              {directive: HostDir, outputs: ['stringEvent', 'numberEvent: numberAlias']}
            ],
            standalone: false,
          })
          class Dir {}

          @Component({
            selector: 'test',
            template: `
              <div
                dir
                (numberAlias)="handleStringEvent($event)"
                (stringEvent)="handleNumberEvent($event)"></div>
            `,
            standalone: false,
          })
          class TestCmp {
            handleStringEvent(event: string): void {}
            handleNumberEvent(event: number): void {}
          }

          @NgModule({
            declarations: [TestCmp, Dir],
          })
          class Module {}
        "#,
    );

    let messages: Vec<String> = env
        .drive_diagnostics()
        .iter()
        .map(|d| top_level_message(d).to_owned())
        .collect();

    assert_eq!(
        messages,
        vec![
            "Argument of type 'number' is not assignable to parameter of type 'string'.",
            "Argument of type 'string' is not assignable to parameter of type 'number'.",
        ]
    );
}

#[test]
fn host_directives_should_check_bindings_to_aliased_host_directive_inputs() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, NgModule, Input} from '@angular/core';

          @Directive()
          class HostDir {
            @Input('ownInputAlias') input: number;
            @Input('ownOtherInputAlias') otherInput: string;
          }

          @Directive({
            selector: '[dir]',
            hostDirectives: [{directive: HostDir, inputs: ['ownInputAlias', 'ownOtherInputAlias: customAlias']}],
            standalone: false,
          })
          class Dir {}

          @Component({
            selector: 'test',
            template: '<div dir [ownInputAlias]="person.name" [customAlias]="person.age"></div>',
            standalone: false,
          })
          class TestCmp {
            person: {
              name: string;
              age: number;
            };
          }

          @NgModule({
            declarations: [TestCmp, Dir],
          })
          class Module {}
        "#,
    );

    let messages: Vec<String> = env
        .drive_diagnostics()
        .iter()
        .map(|d| top_level_message(d).to_owned())
        .collect();

    assert_eq!(
        messages,
        vec![
            "Type 'string' is not assignable to type 'number'.",
            "Type 'number' is not assignable to type 'string'.",
        ]
    );
}

#[test]
fn host_directives_should_check_bindings_to_aliased_host_directive_outputs() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, NgModule, Output, EventEmitter} from '@angular/core';

          @Directive()
          class HostDir {
            @Output('ownStringAlias') stringEvent = new EventEmitter<string>();
            @Output('ownNumberAlias') numberEvent = new EventEmitter<number>();
          }

          @Directive({
            selector: '[dir]',
            hostDirectives: [
              {directive: HostDir, outputs: ['ownStringAlias', 'ownNumberAlias: customNumberAlias']}
            ],
            standalone: false,
          })
          class Dir {}

          @Component({
            selector: 'test',
            template: `
              <div
                dir
                (customNumberAlias)="handleStringEvent($event)"
                (ownStringAlias)="handleNumberEvent($event)"></div>
            `,
            standalone: false,
          })
          class TestCmp {
            handleStringEvent(event: string): void {}
            handleNumberEvent(event: number): void {}
          }

          @NgModule({
            declarations: [TestCmp, Dir],
          })
          class Module {}
        "#,
    );

    let messages: Vec<String> = env
        .drive_diagnostics()
        .iter()
        .map(|d| top_level_message(d).to_owned())
        .collect();

    assert_eq!(
        messages,
        vec![
            "Argument of type 'number' is not assignable to parameter of type 'string'.",
            "Argument of type 'string' is not assignable to parameter of type 'number'.",
        ]
    );
}

#[test]
fn host_directives_generates_diagnostic_when_the_library_does_not_export_the_host_directive() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({
            "strictTemplates": true,
            "_enableTemplateTypeChecker": true,
        }),
        Some(json!({
            "paths": { "post": ["./dist/post"] }
        })),
        None,
    );

    env.write(
        "dist/post/index.d.ts",
        r"
            export { PostComponent, PostModule } from './lib/post.component';
          ",
    );

    env.write(
        "dist/post/lib/post.component.d.ts",
        r#"
            import * as i0 from "@angular/core";
            export declare class HostBindDirective {
                static ɵdir: i0.ɵɵDirectiveDeclaration<HostBindDirective, never, never, {}, {}, never, never, true, never>;
            }
            export declare class PostComponent {
                static ɵcmp: i0.ɵɵComponentDeclaration<PostComponent, "lib-post", never, {}, {}, never, never, false, [{ directive: typeof HostBindDirective; inputs: {}; outputs: {}; }]>;
            }
            export declare class PostModule {
                static ɵmod: i0.ɵɵNgModuleDeclaration<PostModule, [typeof PostComponent], never, [typeof PostComponent]>;
                static ɵinj: i0.ɵɵInjectorDeclaration<PostModule>;
            }
        "#,
    );
    env.write(
        "test.ts",
        r"
            import {Component} from '@angular/core';
            import {PostModule} from 'post';

            @Component({
              template: '<lib-post />',
              imports: [PostModule],
            })
            export class Main { }
       ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        diags[0]
            .flatten_message()
            .contains("Unable to import symbol HostBindDirective")
    );
}

#[test]
fn host_directives_should_check_bindings_to_inherited_host_directive_inputs_2() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, NgModule, Input} from '@angular/core';

          @Directive()
          class HostDir {
            @Input() input: number;
            @Input() otherInput: string;
          }

          @Directive({
            hostDirectives: [{directive: HostDir, inputs: ['input', 'otherInput: alias']}],
            standalone: false,
          })
          class Parent {}

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          class Dir extends Parent {}

          @Component({
            selector: 'test',
            template: '<div dir [input]="person.name" [alias]="person.age"></div>',
            standalone: false,
          })
          class TestCmp {
            person: {
              name: string;
              age: number;
            };
          }

          @NgModule({
            declarations: [TestCmp, Dir],
          })
          class Module {}
        "#,
    );

    let messages: Vec<String> = env
        .drive_diagnostics()
        .iter()
        .map(|d| top_level_message(d).to_owned())
        .collect();

    assert_eq!(
        messages,
        vec![
            "Type 'string' is not assignable to type 'number'.",
            "Type 'number' is not assignable to type 'string'.",
        ]
    );
}

#[test]
fn host_directives_should_check_bindings_to_inherited_host_directive_outputs_2() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, NgModule, Output, EventEmitter} from '@angular/core';

          @Directive()
          class HostDir {
            @Output() stringEvent = new EventEmitter<string>();
            @Output() numberEvent = new EventEmitter<number>();
          }

          @Directive({
            hostDirectives: [
              {directive: HostDir, outputs: ['stringEvent', 'numberEvent: numberAlias']}
            ],
            standalone: false,
          })
          class Parent {}

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          class Dir extends Parent {}

          @Component({
            selector: 'test',
            template: `
              <div
                dir
                (numberAlias)="handleStringEvent($event)"
                (stringEvent)="handleNumberEvent($event)"></div>
            `,
            standalone: false,
          })
          class TestCmp {
            handleStringEvent(event: string): void {}
            handleNumberEvent(event: number): void {}
          }

          @NgModule({
            declarations: [TestCmp, Dir],
          })
          class Module {}
        "#,
    );

    let messages: Vec<String> = env
        .drive_diagnostics()
        .iter()
        .map(|d| top_level_message(d).to_owned())
        .collect();

    assert_eq!(
        messages,
        vec![
            "Argument of type 'number' is not assignable to parameter of type 'string'.",
            "Argument of type 'string' is not assignable to parameter of type 'number'.",
        ]
    );
}

// ---- describe('deferred blocks') ----

#[test]
fn deferred_blocks_should_check_bindings_inside_deferred_blocks() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @defer {
                {{does_not_exist_main}}
              } @placeholder {
                {{does_not_exist_placeholder}}
              } @loading {
                {{does_not_exist_loading}}
              } @error {
                {{does_not_exist_error}}
              }
            `,
          })
          export class Main {}
        ",
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags.iter().map(NgDiagnostic::flatten_message).collect();
    assert_eq!(
        msgs,
        vec![
            "Property 'does_not_exist_main' does not exist on type 'Main'.",
            "Property 'does_not_exist_placeholder' does not exist on type 'Main'.",
            "Property 'does_not_exist_loading' does not exist on type 'Main'.",
            "Property 'does_not_exist_error' does not exist on type 'Main'.",
        ]
    );
}

#[test]
fn deferred_blocks_should_check_when_trigger_expression() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @defer (when isVisible() || does_not_exist) {Hello}
            `,
          })
          export class Main {
            isVisible() {
              return true;
            }
          }
        ",
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags.iter().map(NgDiagnostic::flatten_message).collect();
    assert_eq!(
        msgs,
        vec!["Property 'does_not_exist' does not exist on type 'Main'."]
    );
}

#[test]
fn deferred_blocks_should_check_prefetch_when_trigger_expression() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @defer (on idle; prefetch when isVisible() || does_not_exist) {Hello}
            `,
          })
          export class Main {
            isVisible() {
              return true;
            }
          }
        ",
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags.iter().map(NgDiagnostic::flatten_message).collect();
    assert_eq!(
        msgs,
        vec!["Property 'does_not_exist' does not exist on type 'Main'."]
    );
}

#[test]
fn deferred_blocks_should_check_hydrate_when_trigger_expression() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @defer (on idle; hydrate when isVisible() || does_not_exist) {Hello}
            `,
          })
          export class Main {
            isVisible() {
              return true;
            }
          }
        ",
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags.iter().map(NgDiagnostic::flatten_message).collect();
    assert_eq!(
        msgs,
        vec!["Property 'does_not_exist' does not exist on type 'Main'."]
    );
}

#[test]
fn deferred_blocks_should_check_that_functions_are_invoked_in_when_trigger() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component, signal} from '@angular/core';

          @Component({
            template: `@defer (when flag) {Hello}`,
          })
          export class Main {
            flag = signal(false);
          }
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(top_level_message(&diags[0]).contains("always return true"));
}

#[test]
fn deferred_blocks_should_check_that_functions_are_invoked_in_prefetch_when_trigger() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component, signal} from '@angular/core';

          @Component({
            template: `@defer (on idle; prefetch when flag) {Hello}`,
          })
          export class Main {
            flag = signal(false);
          }
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(top_level_message(&diags[0]).contains("always return true"));
}

#[test]
fn deferred_blocks_should_check_that_functions_are_invoked_in_hydrate_when_trigger() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component, signal} from '@angular/core';

          @Component({
            template: `@defer (hydrate when flag) {Hello}`,
          })
          export class Main {
            flag = signal(false);
          }
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(top_level_message(&diags[0]).contains("always return true"));
}

#[test]
fn deferred_blocks_should_report_if_a_deferred_trigger_reference_does_not_exist() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @defer (on viewport(does_not_exist)) {Hello}
            `,
          })
          export class Main {}
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        diags[0]
            .flatten_message()
            .contains("Trigger cannot find reference \"does_not_exist\".")
    );
}

#[test]
fn deferred_blocks_should_report_if_a_deferred_trigger_reference_is_in_a_different_embedded_view() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @defer (on viewport(trigger)) {Hello}

              <ng-template>
                <button #trigger></button>
              </ng-template>
            `,
          })
          export class Main {}
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        diags[0]
            .flatten_message()
            .contains("Trigger cannot find reference \"trigger\".")
    );
}

#[test]
fn deferred_blocks_should_check_the_options_of_the_viewport_trigger() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @defer (on viewport({trigger: target, rootMargin: '10px', scrollMargin: '20px', doesNotExist: true})) {
                Content
              }

              <div #target></div>
            `,
          })
          export class Main {}
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Object literal may only specify known properties, and '\"doesNotExist\"' does not exist in type 'IntersectionObserverInit'."
    );
}

// ---- describe('conditional blocks') (part 1: `@if` / `@else if` / `@else`) ----

#[test]
fn conditional_blocks_should_check_bindings_inside_if_blocks() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @if (expr) {
                {{does_not_exist_main}}
              } @else if (expr1) {
                {{does_not_exist_one}}
              } @else if (expr2) {
                {{does_not_exist_two}}
              } @else {
                {{does_not_exist_else}}
              }
            `,
          })
          export class Main {
            expr = false;
            expr1 = false;
            expr2 = false;
          }
        ",
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags.iter().map(NgDiagnostic::flatten_message).collect();
    assert_eq!(
        msgs,
        vec![
            "Property 'does_not_exist_main' does not exist on type 'Main'.",
            "Property 'does_not_exist_one' does not exist on type 'Main'.",
            "Property 'does_not_exist_two' does not exist on type 'Main'.",
            "Property 'does_not_exist_else' does not exist on type 'Main'.",
        ]
    );
}

#[test]
fn conditional_blocks_should_check_bindings_of_if_block_expressions() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @if (does_not_exist_main) {
                main
              } @else if (does_not_exist_one) {
                one
              } @else if (does_not_exist_two) {
                two
              }
            `,
          })
          export class Main {}
        ",
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags.iter().map(NgDiagnostic::flatten_message).collect();
    assert_eq!(
        msgs,
        vec![
            "Property 'does_not_exist_main' does not exist on type 'Main'.",
            "Property 'does_not_exist_one' does not exist on type 'Main'.",
            "Property 'does_not_exist_two' does not exist on type 'Main'.",
        ]
    );
}

#[test]
fn conditional_blocks_should_check_aliased_if_block_expression() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `@if (value === 1; as alias) {
              {{acceptsNumber(alias)}}
            }`,
          })
          export class Main {
            value = 1;

            acceptsNumber(value: number) {
              return value;
            }
          }
        ",
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags.iter().map(NgDiagnostic::flatten_message).collect();
    assert_eq!(
        msgs,
        vec!["Argument of type 'boolean' is not assignable to parameter of type 'number'."]
    );
}

#[test]
fn conditional_blocks_should_narrow_the_type_of_the_if_alias() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `@if (value; as alias) {
              {{acceptsNumber(alias)}}
            }`,
          })
          export class Main {
            value: 'one' | 0 = 0;

            acceptsNumber(value: number) {
              return value;
            }
          }
        ",
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags.iter().map(NgDiagnostic::flatten_message).collect();
    assert_eq!(
        msgs,
        vec!["Argument of type 'string' is not assignable to parameter of type 'number'."]
    );
}

#[test]
fn conditional_blocks_should_narrow_the_type_of_the_if_alias_used_in_a_listener() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            template: `@if (value; as alias) {
              <button (click)="acceptsNumber(alias)"></button>
            }`,
          })
          export class Main {
            value: 'one' | 0 = 0;

            acceptsNumber(value: number) {
              return value;
            }
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags.iter().map(NgDiagnostic::flatten_message).collect();
    assert_eq!(
        msgs,
        vec!["Argument of type 'string' is not assignable to parameter of type 'number'."]
    );
}

#[test]
fn conditional_blocks_should_narrow_types_inside_the_expression_even_if_aliased() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';
          @Component({
            template: `@if (value; as alias) {
              {{ value.length }}
            }`,
          })
          export class Main {
            value!: string|undefined;
          }
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn conditional_blocks_should_narrow_signal_reads_when_aliased() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';
          @Component({
            template: `@if (value(); as alias) {
              {{ alias.length }}
            }`,
          })
          export class Main {
            value!: () => string|undefined;
          }
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn conditional_blocks_should_not_expose_the_aliased_expression_outside_of_the_current_block() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @if (value === 0; as alias) {
                main block
              } @else {
                {{alias}}
              }
            `,
          })
          export class Main {
            value = 1;
          }
        ",
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags.iter().map(NgDiagnostic::flatten_message).collect();
    assert_eq!(
        msgs,
        vec!["Property 'alias' does not exist on type 'Main'."]
    );
}

#[test]
fn conditional_blocks_should_expose_alias_to_nested_if_blocks() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @if (value === 1; as alias) {
                @if (alias) {
                  {{acceptsNumber(alias)}}
                }
              }
            `,
          })
          export class Main {
            value = 1;

            acceptsNumber(value: number) {
              return value;
            }
          }
        ",
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags.iter().map(NgDiagnostic::flatten_message).collect();
    assert_eq!(
        msgs,
        vec!["Argument of type 'boolean' is not assignable to parameter of type 'number'."]
    );
}

#[test]
fn conditional_blocks_should_narrow_the_type_inside_if_blocks() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @if (expr === 1) {
                main block
              } @else {
                {{acceptsNumber(expr)}}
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
    let msgs: Vec<String> = diags.iter().map(NgDiagnostic::flatten_message).collect();
    assert_eq!(
        msgs,
        vec!["Argument of type 'string' is not assignable to parameter of type 'number'."]
    );
}

#[test]
fn conditional_blocks_should_narrow_the_type_in_listeners_inside_if_blocks() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @if (expr === 'hello') {
                <button (click)="acceptsNumber(expr)"></button>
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
    let msgs: Vec<String> = diags.iter().map(NgDiagnostic::flatten_message).collect();
    assert_eq!(
        msgs,
        vec!["Argument of type 'string' is not assignable to parameter of type 'number'."]
    );
}

#[test]
fn conditional_blocks_should_narrow_the_type_in_listeners_inside_else_if_blocks() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @if (expr === 1) {
                One
              } @else if (expr === 'hello') {
                <button (click)="acceptsNumber(expr)"></button>
              }
            `,
          })
          export class Main {
            expr: 'hello' | 1 | 2 = 'hello';

            acceptsNumber(value: number) {
              return value;
            }
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags.iter().map(NgDiagnostic::flatten_message).collect();
    assert_eq!(
        msgs,
        vec!["Argument of type 'string' is not assignable to parameter of type 'number'."]
    );
}

#[test]
fn conditional_blocks_should_narrow_the_type_in_listeners_inside_else_blocks() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            template: `
              @if (expr === 1) {
                One
              } @else if (expr === 2) {
                Two
              } @else {
                <button (click)="acceptsNumber(expr)"></button>
              }
            `,
          })
          export class Main {
            expr: 'hello' | 1 | 2 = 'hello';

            acceptsNumber(value: number) {
              return value;
            }
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    let msgs: Vec<String> = diags.iter().map(NgDiagnostic::flatten_message).collect();
    assert_eq!(
        msgs,
        vec!["Argument of type 'string' is not assignable to parameter of type 'number'."]
    );
}
