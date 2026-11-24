//! 1:1 conformance specs for `_submodules/angular/packages/compiler-cli/test/ngtsc/template_typecheck_spec.ts`.

use ngrs_ngtsc::diagnostics::{ErrorCode, NgDiagnostic, ng_error_code};
use serde_json::json;

use super::test_support::{
    NgtscTestEnvironment, flatten_diagnostic_message_text, flatten_diagnostic_message_with,
    get_diagnostic_lines, get_source_code_for_diagnostic, get_source_code_for_related,
    top_level_message,
};

#[test]
fn should_check_a_simple_component() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
        import {Component, NgModule} from '@angular/core';

        @Component({
          selector: 'test',
          template: 'I am a simple template with no type info',
          standalone: false,
        })
        class TestCmp {}

        @NgModule({
          declarations: [TestCmp],
        })
        class Module {}
      ",
    );

    env.drive_main();
}

#[test]
fn should_have_accurate_diagnostics_in_a_template_using_crlf_line_endings() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test',
          templateUrl: './test.html',
          standalone: false,
        })
        class TestCmp {}
      ",
    );
    env.write("test.html", "<span>\r\n{{does_not_exist}}\r\n</span>");

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "does_not_exist");
}

#[test]
fn should_type_check_templates_using_a_non_exported_dependency_from_the_same_file() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component, input} from '@angular/core';

        @Component({
          selector: 'sub-cmp',
          template: '',
        })
        class Sub { // intentionally not exported
          someInput = input.required<string>();
        }

        @Component({
          template: `<sub-cmp [someInput]="''" />`,
          imports: [Sub],
        })
        export class MyComponent {}
      "#,
    );

    assert!(env.drive_diagnostics().is_empty());
}

#[test]
fn should_report_binding_errors_on_a_non_exported_dependency_from_the_same_file() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component, input} from '@angular/core';

        @Component({
          selector: 'sub-cmp',
          template: '',
        })
        class Sub { // intentionally not exported
          someInput = input.required<string>();
        }

        @Component({
          template: `<sub-cmp [someInput]="1" />`,
          imports: [Sub],
        })
        export class MyComponent {}
      "#,
    );

    let diagnostics = env.drive_diagnostics();
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(
        top_level_message(&diagnostics[0]),
        "Type 'number' is not assignable to type 'string'."
    );
}

#[test]
fn should_check_regular_attributes_that_are_directive_inputs() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({
            "strictTemplates": true,
            "strictInputTypes": true,
            "strictAttributeTypes": true
        }),
        None,
        None,
    );
    env.write(
        "test.ts",
        r#"
        import {Component, Directive, NgModule, Input} from '@angular/core';

        @Component({
          selector: 'test',
          template: '<div dir foo="2"></div>',
          standalone: false,
        })
        class TestCmp {}

        @Directive({
          selector: '[dir]',
          standalone: false,
        })
        class TestDir {
          @Input() foo: number;
        }

        @NgModule({
          declarations: [TestCmp, TestDir],
        })
        class Module {}
      "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Type 'string' is not assignable to type 'number'."
    );
    assert!(diags[0].code > 0);
}

#[test]
fn should_support_inputs_and_outputs_with_names_that_are_not_javascript_identifiers() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({
            "strictTemplates": true,
            "strictInputTypes": true,
            "strictOutputEventTypes": true
        }),
        None,
        None,
    );
    env.write(
        "test.ts",
        r#"
        import {Component, Directive, NgModule, EventEmitter} from '@angular/core';

        @Component({
          selector: 'test',
          template: '<div dir [some-input.xs]="2" (some-output)="handleEvent($event)"></div>',
          standalone: false,
        })
        class TestCmp {
          handleEvent(event: number): void {}
        }

        @Directive({
          selector: '[dir]',
          inputs: ['some-input.xs'],
          outputs: ['some-output'],
          standalone: false,
        })
        class TestDir {
          'some-input.xs': string;
          'some-output': EventEmitter<string>;
        }

        @NgModule({
          declarations: [TestCmp, TestDir],
        })
        class Module {}
      "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2);
    assert_eq!(
        top_level_message(&diags[0]),
        "Type 'number' is not assignable to type 'string'."
    );
    assert_eq!(
        top_level_message(&diags[1]),
        "Argument of type 'string' is not assignable to parameter of type 'number'."
    );
}

#[test]
fn should_check_event_bindings() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictOutputEventTypes": true }),
        None,
        None,
    );
    env.write(
        "test.ts",
        r#"
        import {Component, Directive, EventEmitter, NgModule, Output} from '@angular/core';

        @Component({
          selector: 'test',
          template: '<div dir (update)="update($event); updated = true" (focus)="update($event); focused = true"></div>',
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

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 4);
    assert_eq!(
        top_level_message(&diags[0]),
        "Argument of type 'number' is not assignable to parameter of type 'string'."
    );
    assert_eq!(
        top_level_message(&diags[1]),
        "Property 'updated' does not exist on type 'TestCmp'. Did you mean 'update'?"
    );
    assert_eq!(
        top_level_message(&diags[2]),
        "Argument of type 'FocusEvent' is not assignable to parameter of type 'string'."
    );
    assert_eq!(
        top_level_message(&diags[3]),
        "Property 'focused' does not exist on type 'TestCmp'."
    );
}

#[test]
fn ng_if_should_narrow_on_output_types() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {CommonModule} from '@angular/common';
        import {Component, NgModule} from '@angular/core';

        @Component({
          selector: 'test',
          template: '<div *ngIf="person" (click)="handleEvent(person.name)"></div>',
          standalone: false,
        })
        class TestCmp {
          person?: { name: string; };
          handleEvent(name: string) {}
        }

        @NgModule({
          imports: [CommonModule],
          declarations: [TestCmp],
        })
        class Module {}
      "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn ng_if_should_narrow_on_output_types_across_multiple_guards() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {CommonModule} from '@angular/common';
        import {Component, NgModule} from '@angular/core';

        @Component({
          selector: 'test',
          template: '<div *ngIf="person"><div *ngIf="person.name" (click)="handleEvent(person.name)"></div></div>',
          standalone: false,
        })
        class TestCmp {
          person?: { name?: string; };
          handleEvent(name: string) {}
        }

        @NgModule({
          imports: [CommonModule],
          declarations: [TestCmp],
        })
        class Module {}
      "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_support_a_directive_being_used_in_its_own_input_expression() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component, Directive, NgModule, Input} from '@angular/core';

        @Component({
          selector: 'test',
          template: '<target-cmp #ref [foo]="ref.bar"></target-cmp>',
          standalone: false,
        })
        export class TestCmp {}

        @Component({
          template: '',
          selector: 'target-cmp',
          standalone: false,
        })
        export class TargetCmp {
          readonly bar = 'test';
          @Input() foo: string;
        }

        @NgModule({
          declarations: [TestCmp, TargetCmp],
        })
        export class Module {}
      "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_support_separate_write_types_on_inputs() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r"
        import {Component, NgModule, Input} from '@angular/core';

        @Component({
          selector: 'test',
          template: '<target-cmp disabled></target-cmp>',
          standalone: false,
        })
        export class TestCmp {}

        @Component({
          template: '',
          selector: 'target-cmp',
          standalone: false,
        })
        export class TargetCmp {
          @Input()
          get disabled(): boolean { return this._disabled; }
          set disabled(value: string|boolean) { this._disabled = value === '' || !!value; }
          private _disabled = false;
        }

        @NgModule({
          declarations: [TestCmp, TargetCmp],
        })
        export class Module {}
      ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_check_split_two_way_binding() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component, Input, NgModule} from '@angular/core';

        @Component({
          selector: 'test',
          template: '<child-cmp [(value)]="counterValue"></child-cmp>',
          standalone: false,
        })

        export class TestCmp {
          counterValue = 0;
        }

        @Component({
          selector: 'child-cmp',
          template: '',
          standalone: false,
        })

        export class ChildCmp {
          @Input() value = 0;
        }

        @NgModule({
          declarations: [TestCmp, ChildCmp],
        })
        export class Module {}
      "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, ng_error_code(ErrorCode::SplitTwoWayBinding));
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "value");
    assert_eq!(diags[0].related_information.len(), 2);
    assert_eq!(
        get_source_code_for_related(&diags[0].related_information[0]),
        "ChildCmp"
    );
    assert_eq!(
        get_source_code_for_related(&diags[0].related_information[1]),
        "child-cmp"
    );
}

#[test]
fn when_input_and_output_go_to_different_directives() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component, Input, NgModule, Output, Directive} from '@angular/core';

        @Component({
          selector: 'test',
          template: '<child-cmp [(value)]="counterValue"></child-cmp>',
          standalone: false,
        })
        export class TestCmp {
          counterValue = 0;
        }

        @Directive({
          selector: 'child-cmp',
          standalone: false,
        })
        export class ChildCmpDir {
          @Output() valueChange: any;
        }

        @Component({
          selector: 'child-cmp',
          template: '',
          standalone: false,
        })
        export class ChildCmp {
          @Input() value = 0;
        }

        @NgModule({
          declarations: [TestCmp, ChildCmp, ChildCmpDir],
        })
        export class Module {}
      "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, ng_error_code(ErrorCode::SplitTwoWayBinding));
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "value");
    assert_eq!(diags[0].related_information.len(), 2);
    assert_eq!(
        get_source_code_for_related(&diags[0].related_information[0]),
        "ChildCmp"
    );
    assert_eq!(
        get_source_code_for_related(&diags[0].related_information[1]),
        "ChildCmpDir"
    );
}

#[test]
fn should_type_check_a_two_way_binding_to_a_generic_property() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component, Directive, Input, Output, EventEmitter} from '@angular/core';

        @Directive({selector: '[dir]'})
        export class Dir<T extends {id: string}> {
          @Input() val!: T;
          @Output() valChange = new EventEmitter<T>();
        }

        @Component({
          template: '<input dir [(val)]="invalidType">',
          imports: [Dir],
        })
        export class FooCmp {
          invalidType = {id: 1};
        }
      "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Type '{ id: number; }' is not assignable to type '{ id: string; }'."
    );
}

#[test]
fn should_use_the_setter_type_when_assigning_using_a_two_way_binding_to_an_input_with_different_getter_and_setter_types()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
            import {Component, Directive, Input, Output, EventEmitter} from '@angular/core';

            @Directive({selector: '[dir]'})
            export class Dir {
              @Input()
              set val(value: string | null | undefined) {
                this._val = value as string;
              }
              get val(): string {
                return this._val;
              }
              private _val: string;

              @Output() valChange = new EventEmitter<string>();
            }

            @Component({
              template: '<input dir [(val)]="nullableType">',
              imports: [Dir],
            })
            export class FooCmp {
              nullableType: string | null = null;
            }
          "#,
    );

    let diags = env.drive_diagnostics();
    assert!(diags.is_empty());
}

#[test]
fn should_type_check_a_two_way_binding_to_a_function_value() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component, Directive, Input, Output, EventEmitter} from '@angular/core';

        type TestFn = (val: number | null | undefined) => string;

        @Directive({selector: '[dir]'})
        export class Dir {
          @Input() val!: TestFn;
          @Output() valChange = new EventEmitter<TestFn>();
        }

        @Component({
          template: '<input dir [(val)]="invalidType">',
          imports: [Dir],
        })
        export class FooCmp {
          invalidType = (val: string) => 0;
        }
      "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Type '(val: string) => number' is not assignable to type 'TestFn'."
    );
}

#[test]
fn should_be_able_to_cast_to_any_in_a_two_way_binding() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component, Directive, Input, Output, EventEmitter} from '@angular/core';

        @Directive({selector: '[dir]'})
        export class Dir {
          @Input() val!: number;
          @Output() valChange = new EventEmitter<number>();
        }

        @Component({
          template: '<input dir [(val)]="$any(invalidType)">',
          imports: [Dir],
        })
        export class FooCmp {
          invalidType = 'hello';
        }
      "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_check_the_fallback_content_of_ng_content() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          template: `
            <ng-content>
              <button (click)="acceptsNumber('hello')"></button>
            </ng-content>
          `,
        })
        class TestCmp {
          acceptsNumber(value: number) {}
        }
      "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        flatten_diagnostic_message_text(&diags[0])
            .contains("Argument of type 'string' is not assignable to parameter of type 'number'.")
    );
}

#[test]
fn should_not_allow_references_to_the_default_content_of_ng_content() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          template: `
            <ng-content>
              <input #input/>
            </ng-content>

            {{input.value}}
          `,
        })
        class TestCmp {
        }
      ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        flatten_diagnostic_message_text(&diags[0])
            .contains("Property 'input' does not exist on type 'TestCmp'.")
    );
}

#[test]
fn should_error_on_non_valid_typeof_expressions() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          template: ` {{typeof {} === 'foobar'}} `,
        })
        class TestCmp {
        }
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        flatten_diagnostic_message_text(&diags[0])
            .contains("This comparison appears to be unintentional")
    );
}

#[test]
fn should_error_on_misused_logical_not_in_typeof_expressions() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          // should be !(typeof {} === 'object')
          template: ` {{!typeof {} === 'object'}} `,
        })
        class TestCmp {
        }
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        flatten_diagnostic_message_text(&diags[0])
            .contains("This comparison appears to be unintentional")
    );
}

#[test]
fn should_error_on_invalid_in_binary_expressions() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          template: ` {{'foo' in 'foobar'}} `,
        })
        class TestCmp {
        }
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        flatten_diagnostic_message_text(&diags[0])
            .contains("Type 'string' is not assignable to type 'object'")
    );
}

#[test]
fn should_error_on_invalid_instanceof_binary_expressions() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';
        @Component({
          template: ` {{'foo' instanceof String}} `,
        })
        class TestCmp {
        }
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2);
    assert!(
        flatten_diagnostic_message_text(&diags[0]).contains(
            "The left-hand side of an 'instanceof' expression must be of type 'any', an object type or a type parameter."
        )
    );
}

// ---- describe('strictInputTypes') ----

fn setup_strict_input_types() -> NgtscTestEnvironment {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, NgModule, Input} from '@angular/core';

          @Component({
            selector: 'test',
            template: '<div dir [foo]="!!invalid"></div>',
            standalone: false,
          })
          class TestCmp {}

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          class TestDir {
            @Input() foo: string;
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
fn strict_input_types_should_check_expressions_and_their_type_when_enabled() {
    let env = setup_strict_input_types();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictInputTypes": true }),
        None,
        None,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2);
    assert_eq!(
        top_level_message(&diags[0]),
        "Type 'boolean' is not assignable to type 'string'."
    );
    assert_eq!(
        top_level_message(&diags[1]),
        "Property 'invalid' does not exist on type 'TestCmp'."
    );
}

#[test]
fn strict_input_types_should_check_expressions_and_their_type_when_overall_strictness_is_enabled() {
    let env = setup_strict_input_types();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2);
    assert_eq!(
        top_level_message(&diags[0]),
        "Type 'boolean' is not assignable to type 'string'."
    );
    assert_eq!(
        top_level_message(&diags[1]),
        "Property 'invalid' does not exist on type 'TestCmp'."
    );
}

#[test]
fn strict_input_types_should_check_expressions_but_not_their_type_when_not_enabled() {
    let env = setup_strict_input_types();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictInputTypes": false }),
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

// ---- describe('strictNullInputTypes') ----

fn setup_strict_null_input_types() -> NgtscTestEnvironment {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, NgModule, Input} from '@angular/core';

          @Component({
            selector: 'test',
            template: '<div dir [foo]="!!invalid && nullable"></div>',
            standalone: false,
          })
          class TestCmp {
            nullable: boolean | null | undefined;
          }

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          class TestDir {
            @Input() foo: boolean;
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
fn strict_null_input_types_should_check_expressions_and_their_nullability_when_enabled() {
    let env = setup_strict_null_input_types();
    env.tsconfig(
        json!({
            "strictTemplates": true,
            "strictInputTypes": true,
            "strictNullInputTypes": true
        }),
        None,
        None,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2);
    assert_eq!(
        top_level_message(&diags[0]),
        "Type 'boolean | null | undefined' is not assignable to type 'boolean'."
    );
    assert_eq!(
        top_level_message(&diags[1]),
        "Property 'invalid' does not exist on type 'TestCmp'."
    );
}

#[test]
fn strict_null_input_types_should_check_expressions_and_their_nullability_when_overall_strictness_is_enabled()
 {
    let env = setup_strict_null_input_types();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2);
    assert_eq!(
        top_level_message(&diags[0]),
        "Type 'boolean | null | undefined' is not assignable to type 'boolean'."
    );
    assert_eq!(
        top_level_message(&diags[1]),
        "Property 'invalid' does not exist on type 'TestCmp'."
    );
}

#[test]
fn strict_null_input_types_should_check_expressions_but_not_their_nullability_when_not_enabled() {
    let env = setup_strict_null_input_types();
    env.tsconfig(
        json!({
            "strictTemplates": true,
            "strictInputTypes": true,
            "strictNullInputTypes": false
        }),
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

// ---- describe('strictSafeNavigationTypes') ----

fn setup_strict_safe_navigation_types() -> NgtscTestEnvironment {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, NgModule, Input} from '@angular/core';

          @Component({
            selector: 'test',
            template: '<div dir [foo]="!!invalid && user?.isMember"></div>',
            standalone: false,
          })
          class TestCmp {
            user?: {isMember: boolean};
          }

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          class TestDir {
            @Input() foo: boolean;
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
fn strict_safe_navigation_types_should_infer_result_type_for_safe_navigation_expressions_when_enabled()
 {
    let env = setup_strict_safe_navigation_types();
    env.tsconfig(
        json!({
            "strictTemplates": true,
            "strictInputTypes": true,
            "strictNullInputTypes": true,
            "strictSafeNavigationTypes": true
        }),
        None,
        None,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2);
    assert_eq!(
        top_level_message(&diags[0]),
        "Type 'boolean | undefined' is not assignable to type 'boolean'."
    );
    assert_eq!(
        top_level_message(&diags[1]),
        "Property 'invalid' does not exist on type 'TestCmp'."
    );
}

#[test]
fn strict_safe_navigation_types_should_infer_result_type_for_safe_navigation_expressions_when_overall_strictness_is_enabled()
 {
    let env = setup_strict_safe_navigation_types();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2);
    assert_eq!(
        top_level_message(&diags[0]),
        "Type 'boolean | undefined' is not assignable to type 'boolean'."
    );
    assert_eq!(
        top_level_message(&diags[1]),
        "Property 'invalid' does not exist on type 'TestCmp'."
    );
}

#[test]
fn strict_safe_navigation_types_should_not_infer_result_type_for_safe_navigation_expressions_when_not_enabled()
 {
    let env = setup_strict_safe_navigation_types();
    env.tsconfig(
        json!({
            "strictTemplates": true,
            "strictSafeNavigationTypes": false,
            "strictInputTypes": true
        }),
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

#[test]
fn strict_safe_navigation_types_should_narrow_the_type_of_safe_navigation_expressions_in_an_if_guard_when_enabled()
 {
    let env = setup_strict_safe_navigation_types();
    env.tsconfig(
        json!({
            "fullTemplateTypeCheck": true,
            "strictInputTypes": true,
            "strictNullInputTypes": true,
            "strictSafeNavigationTypes": true
        }),
        None,
        None,
    );

    env.write(
        "test.ts",
        r"
          import {Component, NgModule} from '@angular/core';

          @Component({
            selector: 'test',
            template: '@if (user?.isMember) { {{user.isMember}} }',
            standalone: false,
          })
          class TestCmp {
            user?: {isMember: boolean};
          }

          @NgModule({
            declarations: [TestCmp],
          })
          class Module {}
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn strict_safe_navigation_types_should_properly_short_circuit_safe_navigation_chains() {
    let env = setup_strict_safe_navigation_types();
    env.tsconfig(
        json!({
            "fullTemplateTypeCheck": true,
            "strictTemplates": true,
            "strictSafeNavigationTypes": true
        }),
        None,
        None,
    );

    env.write(
        "test.ts",
        r#"
          import {Component, NgModule} from '@angular/core';

          type MyType = {
            data: {
              foo: {
                bar: () => boolean;
              };
              0: {
                bar: boolean;
              };
            };
          };

          @Component({
            selector: 'test',
            template: '{{ value?.data.foo.bar() }} {{ value?.data["foo"] }} {{ value?.data[0].bar }}',
            standalone: false,
          })
          class TestCmp {
            value: MyType | null = null;
          }

          @NgModule({
            declarations: [TestCmp],
          })
          class Module {}
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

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

#[test]
fn should_check_basic_usage_of_ng_if() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
    import {CommonModule} from '@angular/common';
    import {Component, NgModule} from '@angular/core';

    @Component({
      selector: 'test',
      template: '<div *ngIf="user">{{user.name}}</div>',
      standalone: false,
    })
    class TestCmp {
      user: {name: string}|null;
    }

    @NgModule({
      declarations: [TestCmp],
      imports: [CommonModule],
    })
    class Module {}
    "#,
    );

    env.drive_main();
}

#[test]
fn should_check_usage_of_ng_if_with_explicit_non_null_guard() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
    import {CommonModule} from '@angular/common';
    import {Component, NgModule} from '@angular/core';

    @Component({
      selector: 'test',
      template: '<div *ngIf="user !== null">{{user.name}}</div>',
      standalone: false,
    })
    class TestCmp {
      user: {name: string}|null;
    }

    @NgModule({
      declarations: [TestCmp],
      imports: [CommonModule],
    })
    class Module {}
    "#,
    );

    env.drive_main();
}

#[test]
fn should_check_usage_of_ng_if_when_using_let_to_capture_implicit_context_variable() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
    import {CommonModule} from '@angular/common';
    import {Component, NgModule} from '@angular/core';

    @Component({
      selector: 'test',
      template: '<div *ngIf="user; let u">{{u.name}}</div>',
      standalone: false,
    })
    class TestCmp {
      user: {name: string}|null|false;
    }

    @NgModule({
      declarations: [TestCmp],
      imports: [CommonModule],
    })
    class Module {}
    "#,
    );

    env.drive_main();
}

#[test]
fn should_check_usage_of_ng_if_when_using_as_to_capture_ng_if_context_variable() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
    import {CommonModule} from '@angular/common';
    import {Component, NgModule} from '@angular/core';

    @Component({
      selector: 'test',
      template: '<div *ngIf="user as u">{{u.name}}</div>',
      standalone: false,
    })
    class TestCmp {
      user: {name: string}|null|false;
    }

    @NgModule({
      declarations: [TestCmp],
      imports: [CommonModule],
    })
    class Module {}
    "#,
    );

    env.drive_main();
}

#[test]
fn should_check_basic_usage_of_ng_for() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
    import {CommonModule} from '@angular/common';
    import {Component, NgModule} from '@angular/core';

    @Component({
      selector: 'test',
      template: '<div *ngFor="let user of users">{{user.name}}</div>',
      standalone: false,
    })
    class TestCmp {
      users: {name: string}[];
    }

    @NgModule({
      declarations: [TestCmp],
      imports: [CommonModule],
    })
    class Module {}
    "#,
    );

    env.drive_main();
}

#[test]
fn should_report_an_error_inside_the_ng_for_template() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictInputTypes": true }),
        None,
        None,
    );
    env.write(
        "test.ts",
        r#"
    import {CommonModule} from '@angular/common';
    import {Component, NgModule} from '@angular/core';

    @Component({
      selector: 'test',
      template: '<div *ngFor="let user of users">{{user.does_not_exist}}</div>',
      standalone: false,
    })
    export class TestCmp {
      users: {name: string}[];
    }

    @NgModule({
      declarations: [TestCmp],
      imports: [CommonModule],
    })
    export class Module {}
    "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Property 'does_not_exist' does not exist on type '{ name: string; }'."
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "does_not_exist");
}

#[test]
fn should_accept_an_ng_for_iteration_over_an_any_typed_value() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
    import {CommonModule} from '@angular/common';
    import {Component, NgModule} from '@angular/core';

    @Component({
      selector: 'test',
      template: '<div *ngFor="let user of users">{{user.name}}</div>',
      standalone: false,
    })
    export class TestCmp {
      users: any;
    }

    @NgModule({
      declarations: [TestCmp],
      imports: [CommonModule],
    })
    export class Module {}
    "#,
    );

    env.drive_main();
}

#[test]
fn should_accept_ng_for_iteration_over_a_query_list() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {CommonModule} from '@angular/common';
        import {Component, NgModule, QueryList} from '@angular/core';

        @Component({
          selector: 'test',
          template: '<div *ngFor="let user of users">{{user.name}}</div>',
          standalone: false,
        })
        class TestCmp {
          users!: QueryList<{name: string}>;
        }

        @NgModule({
          declarations: [TestCmp],
          imports: [CommonModule],
        })
        class Module {}
    "#,
    );

    env.drive_main();
}

#[test]
fn should_accept_ng_for_iteration_when_track_by_is_used_with_a_wider_type() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {CommonModule} from '@angular/common';
        import {Component, NgModule} from '@angular/core';

        interface Base {
          id: string;
        }

        interface Derived extends Base {
          name: string;
        }

        @Component({
          selector: 'test',
          template: '<div *ngFor="let derived of derivedList; trackBy: trackByBase">{{derived.name}}</div>',
          standalone: false,
        })
        class TestCmp {
          derivedList!: Derived[];

          trackByBase(index: number, item: Base): string {
            return item.id;
          }
        }

        @NgModule({
          declarations: [TestCmp],
          imports: [CommonModule],
        })
        class Module {}
    "#,
    );

    env.drive_main();
}

#[test]
fn should_accept_ng_for_iteration_when_track_by_is_used_with_an_any_array() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {CommonModule} from '@angular/common';
        import {Component, NgModule} from '@angular/core';

        interface ItemType {
          id: string;
        }

        @Component({
          selector: 'test',
          template: '<div *ngFor="let item of anyList; trackBy: trackByBase">{{item.name}}</div>',
          standalone: false,
        })
        class TestCmp {
          anyList!: any[];

          trackByBase(index: number, item: ItemType): string {
            return item.id;
          }
        }

        @NgModule({
          declarations: [TestCmp],
          imports: [CommonModule],
        })
        class Module {}
    "#,
    );

    env.drive_main();
}

#[test]
fn should_reject_ng_for_iteration_when_track_by_is_incompatible_with_item_type() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {CommonModule} from '@angular/common';
        import {Component, NgModule} from '@angular/core';

        interface ItemType {
          id: string;
        }

        interface UnrelatedType {
          name: string;
        }

        @Component({
          selector: 'test',
          template: '<div *ngFor="let item of unrelatedList; trackBy: trackByBase">{{item.name}}</div>',
          standalone: false,
        })
        class TestCmp {
          unrelatedList!: UnrelatedType[];

          trackByBase(index: number, item: ItemType): string {
            return item.id;
          }
        }

        @NgModule({
          declarations: [TestCmp],
          imports: [CommonModule],
        })
        class Module {}
    "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        top_level_message(&diags[0])
            .contains("is not assignable to type 'TrackByFunction<UnrelatedType>'.")
    );
}

#[test]
fn should_infer_the_context_of_ng_for() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {CommonModule} from '@angular/common';
        import {Component, NgModule} from '@angular/core';

        @Component({
          selector: 'test',
          template: '<div *ngFor="let user of users as all">{{all.length}}</div>',
          standalone: false,
        })
        class TestCmp {
          users: {name: string}[];
        }

        @NgModule({
          declarations: [TestCmp],
          imports: [CommonModule],
        })
        class Module {}
      "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_allow_the_implicit_value_of_an_ng_for_to_be_invoked() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictInputTypes": true }),
        None,
        None,
    );
    env.write(
        "test.ts",
        r#"
        import {CommonModule} from '@angular/common';
        import {Component, NgModule} from '@angular/core';

        @Component({
          selector: 'test',
          template: '<div *ngFor="let fn of functions">{{fn()}}</div>',
          standalone: false,
        })
        class TestCmp {
          functions = [() => 1, () => 2];
        }

        @NgModule({
          declarations: [TestCmp],
          imports: [CommonModule],
        })
        class Module {}
    "#,
    );

    env.drive_main();
}

#[test]
fn should_infer_the_context_of_ng_if() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {CommonModule} from '@angular/common';
        import {Component, NgModule} from '@angular/core';
        @Component({
          selector: 'test',
          template: '<div *ngIf="getUser(); let user">{{user.nonExistingProp}}</div>',
          standalone: false,
        })
        class TestCmp {
          getUser(): {name: string} {
            return {name: 'frodo'};
          }
        }
        @NgModule({
          declarations: [TestCmp],
          imports: [CommonModule],
        })
        class Module {}
      "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Property 'nonExistingProp' does not exist on type '{ name: string; }'."
    );
}

#[test]
fn should_report_an_error_with_an_unknown_local_ref_target() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
        import {Component, NgModule} from '@angular/core';

        @Component({
          selector: 'test',
          template: '<div #ref="unknownTarget"></div>',
          standalone: false,
        })
        class TestCmp {}

        @NgModule({
          declarations: [TestCmp],
        })
        class Module {}
      "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        top_level_message(&diags[0])
            .starts_with("No directive found with exportAs 'unknownTarget'. Find more at ")
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "unknownTarget");
}

#[test]
fn should_treat_an_unknown_local_ref_target_as_type_any() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
        import {Component, NgModule} from '@angular/core';

        @Component({
          selector: 'test',
          template: '<div #ref="unknownTarget">{{ use(ref) }}</div>',
          standalone: false,
        })
        class TestCmp {
          use(ref: string): string { return ref; }
        }

        @NgModule({
          declarations: [TestCmp],
        })
        class Module {}
      "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        top_level_message(&diags[0])
            .starts_with("No directive found with exportAs 'unknownTarget'. Find more at ")
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "unknownTarget");
}

#[test]
fn should_report_an_error_with_an_unknown_pipe() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
        import {Component, NgModule} from '@angular/core';

        @Component({
          selector: 'test',
          template: '{{expr | unknown}}',
          standalone: false,
        })
        class TestCmp {
          expr = 3;
        }

        @NgModule({
          declarations: [TestCmp],
        })
        class Module {}
      ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "No pipe found with name 'unknown'."
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "unknown");
}

#[test]
fn should_report_an_error_with_an_unknown_pipe_even_if_strict_templates_is_disabled() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": false }), None, None);
    env.write(
        "test.ts",
        r"
          import {Component, NgModule} from '@angular/core';

          @Component({
            selector: 'test',
            template: '{{expr | unknown}}',
            standalone: false,
          })
          class TestCmp {
            expr = 3;
          }

          @NgModule({
            declarations: [TestCmp],
          })
          class Module {}
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "No pipe found with name 'unknown'."
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "unknown");
}

#[test]
fn should_report_an_error_with_pipe_bindings() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
    import {CommonModule} from '@angular/common';
    import {Component, NgModule} from '@angular/core';

    @Component({
      selector: 'test',
      template: `
        checking the input type to the pipe:
        {{user | index: 1}}

        checking the return type of the pipe:
        {{(users | index: 1).does_not_exist}}

        checking the argument type:
        {{users | index: 'test'}}

        checking the argument count:
        {{users | index: 1:2}}
      `,
      standalone: false,
    })
    class TestCmp {
      user: {name: string};
      users: {name: string}[];
    }

    @NgModule({
      declarations: [TestCmp],
      imports: [CommonModule],
    })
    class Module {}
    ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 4);

    let all_errors = [
        "'does_not_exist' does not exist on type '{ name: string; }'",
        "Expected 2 arguments, but got 3.",
        "Argument of type 'string' is not assignable to parameter of type 'number'",
        "Argument of type '{ name: string; }' is not assignable to parameter of type 'unknown[]'",
    ];

    for expected in all_errors {
        assert!(
            diags
                .iter()
                .any(|d| flatten_diagnostic_message_text(d).contains(expected)),
            "Expected a diagnostic message with text: {expected}, got: {:#?}",
            diags
                .iter()
                .map(flatten_diagnostic_message_text)
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn should_constrain_types_using_type_parameter_bounds() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({
            "strictTemplates": true,
            "strictInputTypes": true,
            "strictContextGenerics": true
        }),
        None,
        None,
    );
    env.write(
        "test.ts",
        r#"
    import {CommonModule} from '@angular/common';
    import {Component, Input, NgModule} from '@angular/core';

    @Component({
      selector: 'test',
      template: '<div *ngFor="let user of users">{{user.does_not_exist}}</div>',
      standalone: false,
    })
    class TestCmp<T extends {name: string}> {
      @Input() users: T[];
    }

    @NgModule({
      declarations: [TestCmp],
      imports: [CommonModule],
    })
    class Module {}
    "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Property 'does_not_exist' does not exist on type 'T'."
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "does_not_exist");
}

#[test]
fn should_type_check_increment_decrement_operations() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({template: '<button (click)="name++"></button>'})
        class TestCmp {
          name = 'frodo';
        }
      "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "An arithmetic operand must be of type 'any', 'number', 'bigint' or an enum type."
    );
}

#[test]
fn should_type_check_increment_decrement_targets() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({template: '<button (click)="doesNotExist++"></button>'})
        class TestCmp {}
      "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Property 'doesNotExist' does not exist on type 'TestCmp'."
    );
}

// ---- describe('microsyntax variables') ----

fn setup_microsyntax_variables() -> NgtscTestEnvironment {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {CommonModule} from '@angular/common';
          import {Component, NgModule} from '@angular/core';

          @Component({
            selector: 'test',
            template: `<div *ngFor="let foo of foos as foos">
              {{foo.name}} of {{foos.nonExistingProp}}
            </div>
            `,
            standalone: false,
          })
          export class TestCmp {
            foos: {name: string}[];
          }

          @NgModule({
            declarations: [TestCmp],
            imports: [CommonModule],
          })
          export class Module {}
        "#,
    );
    env
}

#[test]
fn microsyntax_variables_should_be_treated_as_any_without_strict_templates() {
    let env = setup_microsyntax_variables();
    env.tsconfig(json!({ "strictTemplates": false }), None, None);

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn microsyntax_variables_should_be_correctly_inferred_under_strict_templates() {
    let env = setup_microsyntax_variables();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Property 'nonExistingProp' does not exist on type '{ name: string; }[]'."
    );
}

#[test]
fn should_properly_type_check_inherited_directives() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictInputTypes": true }),
        None,
        None,
    );
    env.write(
        "test.ts",
        r#"
    import {Component, Directive, Input, NgModule} from '@angular/core';

    @Directive()
    class AbstractDir {
      @Input() fromAbstract!: number;
    }

    @Directive({
      selector: '[base]',
      standalone: false,
    })
    class BaseDir extends AbstractDir {
      @Input() fromBase!: string;
    }

    @Directive({
      selector: '[child]',
      standalone: false,
    })
    class ChildDir extends BaseDir {
      @Input() fromChild!: boolean;
    }

    @Component({
      selector: 'test',
      template: '<div child [fromAbstract]="true" [fromBase]="3" [fromChild]="4"></div>',
      standalone: false,
    })
    class TestCmp {}

    @NgModule({
      declarations: [TestCmp, ChildDir],
    })
    class Module {}
    "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 3);
    assert_eq!(
        top_level_message(&diags[0]),
        "Type 'boolean' is not assignable to type 'number'."
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "fromAbstract");
    assert_eq!(
        top_level_message(&diags[1]),
        "Type 'number' is not assignable to type 'string'."
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[1]), "fromBase");
    assert_eq!(
        top_level_message(&diags[2]),
        "Type 'number' is not assignable to type 'boolean'."
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[2]), "fromChild");
}

#[test]
fn should_properly_type_check_inherited_directives_from_external_libraries() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictInputTypes": true }),
        None,
        None,
    );

    env.write(
        "node_modules/external/index.d.ts",
        r"
        import * as i0 from '@angular/core';

        export declare class AbstractDir {
          fromAbstract: number;

          static ɵdir: i0.ɵɵDirectiveDeclaration<AbstractDir, never, never, {'fromAbstract': 'fromAbstract'}, never, never>;
        }

        export declare class BaseDir extends AbstractDir {
          fromBase: string;

          static ɵdir: i0.ɵɵDirectiveDeclaration<BaseDir, '[base]', never, {'fromBase': 'fromBase'}, never, never>;
        }

        export declare class ExternalModule {
          static ɵmod: i0.ɵɵNgModuleDeclaration<ExternalModule, [typeof BaseDir], never, [typeof BaseDir]>;
        }
      ",
    );

    env.write(
        "test.ts",
        r#"
        import {Component, Directive, Input, NgModule} from '@angular/core';
        import {BaseDir, ExternalModule} from 'external';

        @Directive({
          selector: '[child]',
          standalone: false,
        })
        class ChildDir extends BaseDir {
          @Input() fromChild!: boolean;
        }

        @Component({
          selector: 'test',
          template: '<div child [fromAbstract]="true" [fromBase]="3" [fromChild]="4"></div>',
          standalone: false,
        })
        class TestCmp {}

        @NgModule({
          declarations: [TestCmp, ChildDir],
          imports: [ExternalModule],
        })
        class Module {}
      "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 3);
    assert_eq!(
        top_level_message(&diags[0]),
        "Type 'boolean' is not assignable to type 'number'."
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "fromAbstract");
    assert_eq!(
        top_level_message(&diags[1]),
        "Type 'number' is not assignable to type 'string'."
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[1]), "fromBase");
    assert_eq!(
        top_level_message(&diags[2]),
        "Type 'number' is not assignable to type 'boolean'."
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[2]), "fromChild");
}

#[test]
fn should_detect_an_illegal_write_to_a_template_variable() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
        import {Component, NgModule} from '@angular/core';
        import {CommonModule} from '@angular/common';

        @Component({
          selector: 'test',
          template: `
            <div *ngIf="x as y">
              <button (click)="y = !y">Toggle</button>
            </div>
          `,
          standalone: false,
        })
        export class TestCmp {
          x!: boolean;
        }

        @NgModule({
          declarations: [TestCmp],
          imports: [CommonModule],
        })
        export class Module {}
      "#,
    );

    let mut diags: Vec<(String, String)> = env
        .drive_diagnostics()
        .iter()
        .map(|d| {
            (
                get_source_code_for_diagnostic(d),
                top_level_message(d).to_owned(),
            )
        })
        .collect();
    diags.sort_by(|a, b| a.1.cmp(&b.1));
    assert_eq!(
        diags,
        vec![
            (
                "y = !y".to_owned(),
                "Cannot use variable 'y' as the left-hand side of an assignment expression. Template variables are read-only.".to_owned(),
            ),
            (
                "y".to_owned(),
                "Type 'false' is not assignable to type 'true'.".to_owned(),
            ),
        ]
    );
}

#[test]
fn should_detect_an_illegal_write_to_a_template_variable_through_update_operators() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';
        import {CommonModule} from '@angular/common';

        @Component({
          template: `
            <div *ngIf="x as y">
              <button (click)="y++">Increment</button>
              <button (click)="--y">Decrement</button>
            </div>
          `,
          imports: [CommonModule]
        })
        export class TestCmp {
          x!: number;
        }
      "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2);
    assert_eq!(
        diags
            .iter()
            .map(get_source_code_for_diagnostic)
            .collect::<Vec<_>>(),
        vec!["y++", "--y"]
    );
    assert_eq!(
        diags.iter().map(top_level_message).collect::<Vec<_>>(),
        vec![
            "Cannot use variable 'y' as the left-hand side of an assignment expression. Template variables are read-only.",
            "Cannot use variable 'y' as the left-hand side of an assignment expression. Template variables are read-only.",
        ]
    );
}

#[test]
fn should_detect_an_illegal_write_to_a_template_variable_through_an_update_operator_on_the_right_hand_side_of_an_assignment()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';
        import {CommonModule} from '@angular/common';

        @Component({
          template: `
            <div *ngIf="x as y">
              <button (click)="prop = y++">Increment</button>
            </div>
          `,
          imports: [CommonModule]
        })
        export class TestCmp {
          x!: number;
          prop = 0;
        }
      "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "prop = y++");
    assert_eq!(
        top_level_message(&diags[0]),
        "Cannot use variable 'y' as the left-hand side of an assignment expression. Template variables are read-only."
    );
}

// ---- describe('foreign component template semantics') ----

const FOREIGN_SETUP_CODE: &str = r"
        // We must redeclare foreignImports and ForeignComponent to test them since they are marked @internal.
        declare module '@angular/core' {
          export interface ForeignComponent<TProps> {}
          export function foreignImport<TProps>(render: (props: TProps) => any): ForeignComponent<TProps>;

          interface Component {
            foreignImports?: ForeignComponent<any>[];
          }
        }

        import {Component, ForeignComponent, foreignImport} from '@angular/core';


        function FancyButton() {}

        function frameworkImport(component: unknown): ForeignComponent<any> {
          return foreignImport(() => {});
        }
      ";

#[test]
fn foreign_component_should_detect_an_unsupported_event_binding_on_a_foreign_component() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        &format!(
            r#"
          {FOREIGN_SETUP_CODE}

          @Component({{
            selector: 'test',
            template: '<FancyButton (click)="click()"></FancyButton>',
            foreignImports: [frameworkImport(FancyButton)],
          }})
          export class TestCmp {{
            click() {{}}
          }}
        "#
        ),
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::ForeignComponentUnsupportedBinding)
    );
    assert_eq!(
        top_level_message(&diags[0]),
        "Foreign components do not support event bindings."
    );
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        "<FancyButton (click)=\"click()\"></FancyButton>"
    );
}

#[test]
fn foreign_component_should_detect_an_unsupported_template_reference_on_a_foreign_component() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        &format!(
            r"
          {FOREIGN_SETUP_CODE}

          @Component({{
            selector: 'test',
            template: '<FancyButton #btn></FancyButton>',
            foreignImports: [frameworkImport(FancyButton)],
          }})
          export class TestCmp {{}}
        "
        ),
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::ForeignComponentUnsupportedBinding)
    );
    assert_eq!(
        top_level_message(&diags[0]),
        "Foreign components do not support references."
    );
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        "<FancyButton #btn></FancyButton>"
    );
}

#[test]
fn foreign_component_should_detect_unsupported_non_property_bindings_on_a_foreign_component() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        &format!(
            r#"
          {FOREIGN_SETUP_CODE}

          @Component({{
            selector: 'test',
            template: '<FancyButton [class.blue]="true"></FancyButton>',
            foreignImports: [frameworkImport(FancyButton)],
          }})
          export class TestCmp {{}}
        "#
        ),
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::ForeignComponentUnsupportedBinding)
    );
    assert_eq!(
        top_level_message(&diags[0]),
        "Foreign components only support static attributes and property bindings."
    );
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        "<FancyButton [class.blue]=\"true\"></FancyButton>"
    );
}

#[test]
fn foreign_component_should_allow_static_attributes_and_property_bindings_on_a_foreign_component() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        &format!(
            r#"
          {FOREIGN_SETUP_CODE}

          @Component({{
            selector: 'test',
            template: '<FancyButton title="Click me" [disabled]="false"></FancyButton>',
            foreignImports: [frameworkImport(FancyButton)],
          }})
          export class TestCmp {{}}
        "#
        ),
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn foreign_component_should_support_import_aliases_for_matching_foreign_components() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write("original.ts", "export function Original() {}");
    env.write(
        "test.ts",
        &format!(
            r"
          {FOREIGN_SETUP_CODE}
          import {{Original as Alias}} from './original';

          @Component({{
            selector: 'test',
            template: '<Alias />',
            foreignImports: [frameworkImport(Alias)],
          }})
          export class TestCmp {{}}
        "
        ),
    );
    env.drive_main();
}

#[test]
fn foreign_component_should_allow_content_block_when_used_as_a_direct_child_of_a_foreign_component()
{
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        &format!(
            r"
          {FOREIGN_SETUP_CODE}

          @Component({{
            selector: 'test',
            template: '<FancyButton> @content (icon) {{}} </FancyButton>',
            foreignImports: [frameworkImport(FancyButton)],
          }})
          export class TestCmp {{}}
        "
        ),
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn foreign_component_should_detect_content_block_used_outside_of_a_foreign_component() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        &format!(
            r"
          {FOREIGN_SETUP_CODE}

          @Component({{
            selector: 'test',
            template: '<div> @content (icon) {{}} </div>',
            foreignImports: [frameworkImport(FancyButton)],
          }})
          export class TestCmp {{}}
        "
        ),
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::InvalidContentPlacement)
    );
    assert_eq!(
        top_level_message(&diags[0]),
        "@content blocks are only valid as direct children of foreign components."
    );
}

#[test]
fn foreign_component_should_detect_content_block_nested_inside_a_foreign_component_but_not_as_a_direct_child()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        &format!(
            r"
          {FOREIGN_SETUP_CODE}

          @Component({{
            selector: 'test',
            template: '<FancyButton> <div> @content (icon) {{}} </div> </FancyButton>',
            foreignImports: [frameworkImport(FancyButton)],
          }})
          export class TestCmp {{}}
        "
        ),
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::InvalidContentPlacement)
    );
    assert_eq!(
        top_level_message(&diags[0]),
        "@content blocks are only valid as direct children of foreign components."
    );
}

#[test]
fn foreign_component_should_detect_content_block_nested_inside_a_block_like_if_within_a_foreign_component()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        &format!(
            r"
          {FOREIGN_SETUP_CODE}

          @Component({{
            selector: 'test',
            template: '<FancyButton> @if (true) {{ @content (icon) {{}} }} </FancyButton>',
            foreignImports: [frameworkImport(FancyButton)],
          }})
          export class TestCmp {{}}
        "
        ),
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::InvalidContentPlacement)
    );
    assert_eq!(
        top_level_message(&diags[0]),
        "@content blocks are only valid as direct children of foreign components."
    );
}

#[test]
fn foreign_component_should_detect_unnecessary_content_children_block_on_a_foreign_component() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        &format!(
            r"
          {FOREIGN_SETUP_CODE}

          @Component({{
            selector: 'test',
            template: '<FancyButton> @content (children) {{}} </FancyButton>',
            foreignImports: [frameworkImport(FancyButton)],
          }})
          export class TestCmp {{}}
        "
        ),
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::ForeignComponentContentUnnecessaryForChildren)
    );
    assert_eq!(
        top_level_message(&diags[0]),
        "Defining a @content (children) block with no parameters is unnecessary. Pass children as direct nested content of the foreign component instead."
    );
}

#[test]
fn foreign_component_should_allow_content_children_let_with_parameters() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        &format!(
            r"
          {FOREIGN_SETUP_CODE}

          @Component({{
            selector: 'test',
            template: '<FancyButton> @content (children; let arg) {{}} </FancyButton>',
            foreignImports: [frameworkImport(FancyButton)],
          }})
          export class TestCmp {{}}
        "
        ),
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn foreign_component_should_detect_duplicate_content_blocks_under_the_same_foreign_component() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        &format!(
            r"
          {FOREIGN_SETUP_CODE}

          @Component({{
            selector: 'test',
            template: '<FancyButton> @content (icon) {{}} @content (icon) {{}} </FancyButton>',
            foreignImports: [frameworkImport(FancyButton)],
          }})
          export class TestCmp {{}}
        "
        ),
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::ConflictingContentDeclaration)
    );
    assert_eq!(
        top_level_message(&diags[0]),
        "A @content block with the name 'icon' has already been defined for this component."
    );
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        "@content (icon) {}"
    );
    assert_eq!(diags[0].related_information.len(), 1);
    assert_eq!(
        diags[0].related_information[0].message_text,
        "The @content block 'icon' was first defined here."
    );
}

#[test]
fn foreign_component_should_allow_the_same_content_block_name_under_different_foreign_components() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        &format!(
            r"
          {FOREIGN_SETUP_CODE}

          @Component({{
            selector: 'test',
            template: `
              <FancyButton> @content (icon) {{}} </FancyButton>
              <FancyButton> @content (icon) {{}} </FancyButton>
            `,
            foreignImports: [frameworkImport(FancyButton)],
          }})
          export class TestCmp {{}}
        "
        ),
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn foreign_component_should_detect_a_conflict_between_a_content_block_name_and_an_input_property_binding()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        &format!(
            r#"
          {FOREIGN_SETUP_CODE}

          @Component({{
            selector: 'test',
            template: '<FancyButton [icon]="myIcon"> @content (icon) {{square}} </FancyButton>',
            foreignImports: [frameworkImport(FancyButton)],
          }})
          export class TestCmp {{
            myIcon = document.createTextNode('circle');
          }}
        "#
        ),
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::ConflictingContentAndProperty)
    );
    assert_eq!(
        top_level_message(&diags[0]),
        "A @content block with the name 'icon' conflicts with a property on the parent component."
    );
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        "@content (icon) {square}"
    );
    assert_eq!(diags[0].related_information.len(), 1);
    assert_eq!(
        diags[0].related_information[0].message_text,
        "The property 'icon' is defined here."
    );
}

#[test]
fn foreign_component_should_detect_a_conflict_between_a_content_block_name_and_a_static_attribute()
{
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        &format!(
            r#"
          {FOREIGN_SETUP_CODE}

          @Component({{
            selector: 'test',
            template: '<FancyButton icon="circle"> @content (icon) {{square}} </FancyButton>',
            foreignImports: [frameworkImport(FancyButton)],
          }})
          export class TestCmp {{}}
        "#
        ),
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::ConflictingContentAndProperty)
    );
    assert_eq!(
        top_level_message(&diags[0]),
        "A @content block with the name 'icon' conflicts with a property on the parent component."
    );
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        "@content (icon) {square}"
    );
    assert_eq!(diags[0].related_information.len(), 1);
    assert_eq!(
        diags[0].related_information[0].message_text,
        "The property 'icon' is defined here."
    );
}

#[test]
fn foreign_component_should_detect_a_conflict_between_implicit_children_and_a_children_property_binding()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        &format!(
            r#"
          {FOREIGN_SETUP_CODE}

          @Component({{
            selector: 'test',
            template: '<FancyButton [children]="myChildren"> <div>child</div> </FancyButton>',
            foreignImports: [frameworkImport(FancyButton)],
          }})
          export class TestCmp {{
            myChildren = [];
          }}
        "#
        ),
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::ConflictingContentAndProperty)
    );
    assert_eq!(
        top_level_message(&diags[0]),
        "A foreign component cannot have both a 'children' property and child nodes."
    );
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        "[children]=\"myChildren\""
    );
    assert_eq!(diags[0].related_information.len(), 1);
    assert_eq!(
        diags[0].related_information[0].message_text,
        "Child nodes are defined here."
    );
}

#[test]
fn foreign_component_should_detect_a_conflict_between_implicit_children_and_a_children_static_attribute()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        &format!(
            r#"
          {FOREIGN_SETUP_CODE}

          @Component({{
            selector: 'test',
            template: '<FancyButton children="Hello, property!">Hello, content!</FancyButton>',
            foreignImports: [frameworkImport(FancyButton)],
          }})
          export class TestCmp {{}}
        "#
        ),
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::ConflictingContentAndProperty)
    );
    assert_eq!(
        top_level_message(&diags[0]),
        "A foreign component cannot have both a 'children' property and child nodes."
    );
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        "children=\"Hello, property!\""
    );
    assert_eq!(diags[0].related_information.len(), 1);
    assert_eq!(
        diags[0].related_information[0].message_text,
        "Child nodes are defined here."
    );
}

#[test]
fn foreign_component_should_detect_duplicate_content_blocks_in_an_external_template() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        &format!(
            r"
          {FOREIGN_SETUP_CODE}

          @Component({{
            selector: 'test',
            templateUrl: './test.html',
            foreignImports: [frameworkImport(FancyButton)],
          }})
          export class TestCmp {{}}
        "
        ),
    );
    env.write(
        "test.html",
        "<FancyButton> @content (icon) {} @content (icon) {} </FancyButton>",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::ConflictingContentDeclaration)
    );
    assert!(
        diags[0]
            .file
            .expect("file")
            .file_name()
            .ends_with("test.html")
    );
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        "@content (icon) {}"
    );
    assert_eq!(diags[0].related_information.len(), 2);
    assert!(
        diags[0].related_information[0]
            .file
            .expect("file")
            .file_name()
            .ends_with("test.html")
    );
    assert_eq!(
        get_source_code_for_related(&diags[0].related_information[0]),
        "@content (icon) {}"
    );
    assert_eq!(
        diags[0].related_information[0].message_text,
        "The @content block 'icon' was first defined here."
    );
}

#[test]
fn foreign_component_should_detect_a_conflict_between_a_content_block_and_property_binding_in_an_external_template()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        &format!(
            r"
          {FOREIGN_SETUP_CODE}

          @Component({{
            selector: 'test',
            templateUrl: './test.html',
            foreignImports: [frameworkImport(FancyButton)],
          }})
          export class TestCmp {{
            myIcon = document.createTextNode('circle');
          }}
        "
        ),
    );
    env.write(
        "test.html",
        "<FancyButton [icon]=\"myIcon\"> @content (icon) {square} </FancyButton>",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::ConflictingContentAndProperty)
    );
    assert!(
        diags[0]
            .file
            .expect("file")
            .file_name()
            .ends_with("test.html")
    );
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        "@content (icon) {square}"
    );
    assert_eq!(diags[0].related_information.len(), 2);
    assert!(
        diags[0].related_information[0]
            .file
            .expect("file")
            .file_name()
            .ends_with("test.html")
    );
    assert_eq!(
        get_source_code_for_related(&diags[0].related_information[0]),
        "[icon]=\"myIcon\""
    );
    assert_eq!(
        diags[0].related_information[0].message_text,
        "The property 'icon' is defined here."
    );
}

#[test]
fn foreign_component_should_detect_a_conflict_between_implicit_children_and_children_binding_in_an_external_template()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        &format!(
            r"
          {FOREIGN_SETUP_CODE}

          @Component({{
            selector: 'test',
            templateUrl: './test.html',
            foreignImports: [frameworkImport(FancyButton)],
          }})
          export class TestCmp {{
            myChildren = [];
          }}
        "
        ),
    );
    env.write(
        "test.html",
        "<FancyButton [children]=\"myChildren\"> <div>child</div> </FancyButton>",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::ConflictingContentAndProperty)
    );
    assert!(
        diags[0]
            .file
            .expect("file")
            .file_name()
            .ends_with("test.html")
    );
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        "[children]=\"myChildren\""
    );
    assert_eq!(diags[0].related_information.len(), 2);
    assert!(
        diags[0].related_information[0]
            .file
            .expect("file")
            .file_name()
            .ends_with("test.html")
    );
    assert_eq!(
        get_source_code_for_related(&diags[0].related_information[0]),
        "<div>child</div>"
    );
    assert_eq!(
        diags[0].related_information[0].message_text,
        "Child nodes are defined here."
    );
}

#[test]
fn should_detect_a_duplicate_variable_declaration() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
        import {Component, NgModule} from '@angular/core';
        import {CommonModule} from '@angular/common';

        @Component({
          selector: 'test',
          template: `
            <div *ngFor="let i of items; let i = index">
              {{i}}
            </div>
          `,
          standalone: false,
        })
        export class TestCmp {
          items!: string[];
        }

        @NgModule({
          declarations: [TestCmp],
          imports: [CommonModule],
        })
        export class Module {}
      "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::DuplicateVariableDeclaration)
    );
    assert!(get_source_code_for_diagnostic(&diags[0]).contains("let i = index"));
}

#[test]
fn should_still_type_check_when_file_to_module_name_aliasing_is_enabled_but_alias_exports_are_not_in_the_d_ts_file()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({
            "_useHostForImportGeneration": true,
            "strictTemplates": true
        }),
        None,
        None,
    );

    env.write(
        "alpha.d.ts",
        r#"
          import {ɵɵDirectiveDeclaration, ɵɵNgModuleDeclaration} from '@angular/core';

          export declare class ExternalDir {
            input: string;
            static ɵdir: ɵɵDirectiveDeclaration<ExternalDir, '[test]', never, { 'input': "input" }, never, never>;
          }

          export declare class AlphaModule {
            static ɵmod: ɵɵNgModuleDeclaration<AlphaModule, [typeof ExternalDir], never, [typeof ExternalDir]>;
          }
         "#,
    );

    env.write(
        "beta.d.ts",
        r"
          import {ɵɵNgModuleDeclaration} from '@angular/core';
          import {AlphaModule} from './alpha';

          export declare class BetaModule {
            static ɵmod: ɵɵNgModuleDeclaration<BetaModule, never, never, [typeof AlphaModule]>;
          }
         ",
    );

    env.write(
        "test.ts",
        r#"
          import {Component, NgModule} from '@angular/core';
          import {BetaModule} from './beta';

          @Component({
            selector: 'cmp',
            template: '<div test input="value"></div>',
            standalone: false,
          })
          export class Cmp {}

          @NgModule({
            declarations: [Cmp],
            imports: [BetaModule],
          })
          export class Module {}
         "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

// ---- describe('input coercion') ----

fn setup_input_coercion() -> NgtscTestEnvironment {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictInputTypes": true }),
        None,
        None,
    );
    env.write(
        "node_modules/@angular/material/index.d.ts",
        r"
        import * as i0 from '@angular/core';

        export declare class MatInput {
          value: string;
          static ɵdir: i0.ɵɵDirectiveDeclaration<MatInput, '[matInput]', never, {'value': 'value'}, {}, never>;
          static ngAcceptInputType_value: string|number;
        }

        export declare class MatInputModule {
          static ɵmod: i0.ɵɵNgModuleDeclaration<MatInputModule, [typeof MatInput], never, [typeof MatInput]>;
        }
        ",
    );
    env
}

#[test]
fn input_coercion_should_coerce_an_input_using_a_transform_function_if_provided() {
    let env = setup_input_coercion();
    env.write(
        "test.ts",
        r#"
          import {Component, NgModule} from '@angular/core';
          import {MatInputModule} from '@angular/material';

          @Component({
            selector: 'blah',
            template: '<input matInput [value]="someNumber">',
            standalone: false,
          })
          export class FooCmp {
            someNumber = 3;
          }

          @NgModule({
            declarations: [FooCmp],
            imports: [MatInputModule],
          })
          export class FooModule {}
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn input_coercion_should_apply_coercion_members_of_base_classes() {
    let env = setup_input_coercion();
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, Input, NgModule} from '@angular/core';

          @Directive()
          export class BaseDir {
            @Input()
            value: string;

            static ngAcceptInputType_value: string|number;
          }

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class MyDir extends BaseDir {}

          @Component({
            selector: 'blah',
            template: '<input dir [value]="someNumber">',
            standalone: false,
          })
          export class FooCmp {
            someNumber = 3;
          }

          @NgModule({
            declarations: [MyDir, FooCmp],
          })
          export class FooModule {}
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn input_coercion_should_give_an_error_if_the_binding_expression_type_is_not_accepted_by_the_coercion_function()
 {
    let env = setup_input_coercion();
    env.write(
        "test.ts",
        r#"
            import {Component, NgModule, Input, Directive} from '@angular/core';
            import {MatInputModule} from '@angular/material';

            @Component({
              selector: 'blah',
              template: '<input matInput [value]="invalidType">',
              standalone: false,
            })
            export class FooCmp {
              invalidType = true;
            }

            @NgModule({
              declarations: [FooCmp],
              imports: [MatInputModule],
            })
            export class FooModule {}
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Type 'boolean' is not assignable to type 'string | number'."
    );
}

#[test]
fn input_coercion_should_give_an_error_for_undefined_bindings_into_regular_inputs_when_coercion_members_are_present()
 {
    let env = setup_input_coercion();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
            import {Component, Directive, NgModule, Input} from '@angular/core';

            @Component({
              selector: 'blah',
              template: '<input dir [regular]="undefined" [coerced]="1">',
              standalone: false,
            })
            export class FooCmp {
              invalidType = true;
            }

            @Directive({
              selector: '[dir]',
              standalone: false,
            })
            export class CoercionDir {
              @Input() regular: string;
              @Input() coerced: boolean;

              static ngAcceptInputType_coerced: boolean|number;
            }

            @NgModule({
              declarations: [FooCmp, CoercionDir],
            })
            export class FooModule {}
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Type 'undefined' is not assignable to type 'string'."
    );
}

#[test]
fn input_coercion_should_type_check_using_the_first_parameter_type_of_a_simple_transform_function()
{
    let env = setup_input_coercion();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, Input} from '@angular/core';

          export function toNumber(val: boolean | string) { return 1; }

          @Directive({selector: '[dir]'})
          export class CoercionDir {
            @Input({transform: toNumber}) val!: number;
          }

          @Component({
            template: '<input dir [val]="invalidType">',
            imports: [CoercionDir],
          })
          export class FooCmp {
            invalidType = 1;
          }
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Type 'number' is not assignable to type 'string | boolean'."
    );
}

#[test]
fn input_coercion_should_type_checking_using_the_first_parameter_type_of_a_simple_inline_transform_function()
 {
    let env = setup_input_coercion();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
            import {Component, Directive, Input} from '@angular/core';

            @Directive({selector: '[dir]'})
            export class CoercionDir {
              @Input({transform: (val: boolean | string) => 1}) val!: number;
            }

            @Component({
              template: '<input dir [val]="invalidType">',
              imports: [CoercionDir],
            })
            export class FooCmp {
              invalidType = 1;
            }
          "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Type 'number' is not assignable to type 'string | boolean'."
    );
}

#[test]
fn input_coercion_should_type_check_using_the_transform_function_specified_in_the_inputs_array() {
    let env = setup_input_coercion();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, Input} from '@angular/core';

          export function toNumber(val: boolean | string) { return 1; }

          @Directive({
            selector: '[dir]',
            inputs: [{
              name: 'val',
              transform: toNumber
            }]
          })
          export class CoercionDir {
            val!: number;
          }

          @Component({
            template: '<input dir [val]="invalidType">',
            imports: [CoercionDir],
          })
          export class FooCmp {
            invalidType = 1;
          }
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Type 'number' is not assignable to type 'string | boolean'."
    );
}

#[test]
fn input_coercion_should_type_check_using_the_first_parameter_type_of_a_built_in_function() {
    let env = setup_input_coercion();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, Input} from '@angular/core';

          @Directive({selector: '[dir]'})
          export class CoercionDir {
            @Input({transform: parseInt}) val!: number;
          }

          @Component({
            template: '<input dir [val]="invalidType">',
            imports: [CoercionDir],
          })
          export class FooCmp {
            invalidType = 1;
          }
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Type 'number' is not assignable to type 'string'."
    );
}

#[test]
fn input_coercion_should_type_check_an_imported_transform_function_with_a_complex_type() {
    let env = setup_input_coercion();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);

    env.write(
        "types.ts",
        r"
          export class ComplexObjValue {
            foo: boolean;
          }

          export interface ComplexObj {
            value: ComplexObjValue;
          }
        ",
    );

    env.write(
        "utils.ts",
        r"
          import {ComplexObj} from './types';

          export type ToNumberType = string | boolean | ComplexObj;

          export function toNumber(val: ToNumberType) { return 1; }
        ",
    );

    env.write(
        "test.ts",
        r#"
          import {Component, Directive, Input} from '@angular/core';
          import {toNumber} from './utils';

          @Directive({selector: '[dir]'})
          export class CoercionDir {
            @Input({transform: toNumber}) val!: number;
          }

          @Component({
            template: '<input dir [val]="invalidType">',
            imports: [CoercionDir],
          })
          export class FooCmp {
            invalidType = {
              value: {
                foo: 'hello'
              }
            };
          }
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        get_diagnostic_lines(&diags[0]),
        vec![
            "Type '{ value: { foo: string; }; }' is not assignable to type 'ToNumberType'.",
            "  Type '{ value: { foo: string; }; }' is not assignable to type 'ComplexObj'.",
            "    The types of 'value.foo' are incompatible between these types.",
            "      Type 'string' is not assignable to type 'boolean'.",
        ]
    );
}

#[test]
fn input_coercion_should_type_check_an_imported_transform_function_with_a_complex_type_from_an_external_library()
 {
    let env = setup_input_coercion();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);

    env.write(
        "node_modules/external/index.d.ts",
        r"
              export class ExternalComplexObjValue {
                foo: boolean;
              }

              export interface ExternalComplexObj {
                value: ExternalComplexObjValue;
              }

              export type ExternalToNumberType = string | boolean | ExternalComplexObj;

              export declare function externalToNumber(val: ExternalToNumberType): number;
            ",
    );

    env.write(
        "test.ts",
        r#"
              import {Component, Directive, Input} from '@angular/core';
              import {externalToNumber} from 'external';

              @Directive({selector: '[dir]'})
              export class CoercionDir {
                @Input({transform: externalToNumber}) val!: number;
              }

              @Component({
                template: '<input dir [val]="invalidType">',
                imports: [CoercionDir],
              })
              export class FooCmp {
                invalidType = {
                  value: {
                    foo: 'hello'
                  }
                };
              }
            "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        get_diagnostic_lines(&diags[0]),
        vec![
            "Type '{ value: { foo: string; }; }' is not assignable to type 'ExternalToNumberType'.",
            "  Type '{ value: { foo: string; }; }' is not assignable to type 'ExternalComplexObj'.",
            "    The types of 'value.foo' are incompatible between these types.",
            "      Type 'string' is not assignable to type 'boolean'.",
        ]
    );
}

#[test]
fn input_coercion_should_type_check_an_input_with_a_generic_transform_type() {
    let env = setup_input_coercion();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);

    env.write(
        "generics.ts",
        r"
          export interface GenericWrapper<T> {
            value: T;
          }
        ",
    );

    env.write(
        "types.ts",
        r"
          export class ExportedClass {
            foo: boolean;
          }
        ",
    );

    env.write(
        "test.ts",
        r#"
          import {Component, Directive, Input} from '@angular/core';
          import {GenericWrapper} from './generics';
          import {ExportedClass} from './types';

          export interface LocalInterface {
            foo: string;
          }

          @Directive({selector: '[dir]'})
          export class CoercionDir {
            @Input({transform: (val: GenericWrapper<ExportedClass>) => 1}) importedVal!: number;
            @Input({transform: (val: GenericWrapper<LocalInterface>) => 1}) localVal!: number;
          }

          @Component({
            template: '<input dir [importedVal]="invalidType" [localVal]="invalidType">',
            imports: [CoercionDir],
          })
          export class FooCmp {
            invalidType = {
              value: {
                foo: 1
              }
            };
          }
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2);
    assert_eq!(
        get_diagnostic_lines(&diags[0]),
        vec![
            "Type '{ value: { foo: number; }; }' is not assignable to type 'GenericWrapper<ExportedClass>'.",
            "  The types of 'value.foo' are incompatible between these types.",
            "    Type 'number' is not assignable to type 'boolean'.",
        ]
    );
    assert_eq!(
        get_diagnostic_lines(&diags[1]),
        vec![
            "Type '{ value: { foo: number; }; }' is not assignable to type 'GenericWrapper<LocalInterface>'.",
            "  The types of 'value.foo' are incompatible between these types.",
            "    Type 'number' is not assignable to type 'string'.",
        ]
    );
}

#[test]
fn input_coercion_should_type_check_an_input_with_a_generic_transform_union_type() {
    let env = setup_input_coercion();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "types.ts",
        r"
          interface GenericWrapper<T> {
            value: T;
          }

          export type CoercionType<T> = boolean | string | GenericWrapper<T>;
        ",
    );

    env.write(
        "test.ts",
        r#"
          import {Component, Directive, Input} from '@angular/core';
          import {CoercionType} from './types';

          @Directive({selector: '[dir]'})
          export class CoercionDir {
            @Input({transform: (val: CoercionType<string>) => 1}) val!: number;
          }

          @Component({
            template: '<input dir [val]="invalidType">',
            imports: [CoercionDir],
          })
          export class FooCmp {
            invalidType = {value: 1};
          }
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        get_diagnostic_lines(&diags[0]),
        vec![
            "Type '{ value: number; }' is not assignable to type 'CoercionType<string>'.",
            "  Type '{ value: number; }' is not assignable to type 'GenericWrapper<string>'.",
            "    Types of property 'value' are incompatible.",
            "      Type 'number' is not assignable to type 'string'.",
        ]
    );
}

#[test]
fn input_coercion_should_type_check_an_input_with_a_generic_transform_type_from_an_external_library()
 {
    let env = setup_input_coercion();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "node_modules/external/index.d.ts",
        r"
          export interface ExternalGenericWrapper<T> {
            value: T;
          }

          export declare class ExternalClass {
            foo: boolean;
          }
        ",
    );

    env.write(
        "test.ts",
        r#"
          import {Component, Directive, Input} from '@angular/core';
          import {ExternalGenericWrapper, ExternalClass} from 'external';

          @Directive({selector: '[dir]'})
          export class CoercionDir {
            @Input({transform: (val: ExternalGenericWrapper<ExternalClass>) => 1}) val!: number;
          }

          @Component({
            template: '<input dir [val]="invalidType">',
            imports: [CoercionDir],
          })
          export class FooCmp {
            invalidType = {
              value: {
                foo: 1
              }
            };
          }
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        get_diagnostic_lines(&diags[0]),
        vec![
            "Type '{ value: { foo: number; }; }' is not assignable to type 'ExternalGenericWrapper<ExternalClass>'.",
            "  The types of 'value.foo' are incompatible between these types.",
            "    Type 'number' is not assignable to type 'boolean'.",
        ]
    );
}

#[test]
fn input_coercion_should_allow_any_value_to_be_assigned_if_the_transform_function_has_no_parameters()
 {
    let env = setup_input_coercion();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
              import {Component, Directive, Input} from '@angular/core';

              @Directive({selector: '[dir]'})
              export class CoercionDir {
                @Input({transform: () => 1}) val!: number;
              }

              @Component({
                template: '<input dir [val]="invalidType">',
                imports: [CoercionDir],
              })
              export class FooCmp {
                invalidType = {};
              }
            "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn input_coercion_should_type_check_static_inputs_against_the_transform_function_type() {
    let env = setup_input_coercion();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, Input} from '@angular/core';

          export function toNumber(val: number | boolean) { return 1; }

          @Directive({selector: '[dir]'})
          export class CoercionDir {
            @Input({transform: toNumber}) val!: number;
          }

          @Component({
            template: '<input dir val="test">',
            imports: [CoercionDir],
          })
          export class FooCmp {}
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Type '\"test\"' is not assignable to type 'number | boolean'."
    );
}

#[test]
fn input_coercion_should_type_check_inputs_with_a_transform_function_coming_from_a_host_directive()
{
    let env = setup_input_coercion();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "host-dir.ts",
        r"
          import {Directive, Input} from '@angular/core';

          export interface HostDirType {
            value: number;
          }

          @Directive({standalone: true})
          export class HostDir {
            @Input({transform: (val: HostDirType) => 1}) val!: number;
          }
        ",
    );

    env.write(
        "test.ts",
        r#"
          import {Component, Directive, Input} from '@angular/core';
          import {HostDir} from './host-dir';

          @Directive({
            selector: '[dir]',
            hostDirectives: [{
              directive: HostDir,
              inputs: ['val']
            }]
          })
          export class CoercionDir {}

          @Component({
            template: '<input dir [val]="invalidType">',
            imports: [CoercionDir],
          })
          export class FooCmp {
            invalidType = {
              value: 'hello'
            };
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        get_diagnostic_lines(&diags[0]),
        vec![
            "Type '{ value: string; }' is not assignable to type 'HostDirType'.",
            "  Types of property 'value' are incompatible.",
            "    Type 'string' is not assignable to type 'number'.",
        ]
    );
}

#[test]
fn input_coercion_should_type_check_inputs_with_a_transform_inherited_from_a_parent_class() {
    let env = setup_input_coercion();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "host-dir.ts",
        r"
          import {Directive, Input} from '@angular/core';

          export interface ParentType {
            value: number;
          }

          @Directive({standalone: true})
          export class Parent {
            @Input({transform: (val: ParentType) => 1}) val!: number;
          }
        ",
    );

    env.write(
        "test.ts",
        r#"
          import {Component, Directive, Input} from '@angular/core';
          import {Parent} from './host-dir';

          @Directive({selector: '[dir]'})
          export class CoercionDir extends Parent {}

          @Component({
            template: '<input dir [val]="invalidType">',
            imports: [CoercionDir],
          })
          export class FooCmp {
            invalidType = {
              value: 'hello'
            };
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        get_diagnostic_lines(&diags[0]),
        vec![
            "Type '{ value: string; }' is not assignable to type 'ParentType'.",
            "  Types of property 'value' are incompatible.",
            "    Type 'string' is not assignable to type 'number'.",
        ]
    );
}

#[test]
fn input_coercion_should_type_check_inputs_with_transforms_referring_to_an_ambient_type() {
    let env = setup_input_coercion();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, NgModule, Input} from '@angular/core';

          export class ElementRef<T> {
            nativeElement: T;
          }

          @Directive({
            selector: '[dir]',
          })
          export class Dir {
            @Input({transform: (val: HTMLInputElement | ElementRef<HTMLInputElement>) => {
              return val instanceof ElementRef ? val.nativeElement.value : val.value;
            }})
            expectsInput: string | null = null;
          }

          @Component({
            imports: [Dir],
            template: '<div dir [expectsInput]="someDiv"></div>',
          })
          export class App {
            someDiv!: HTMLDivElement;
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    // Note: TypeScript 7 (`tsrs_checker`) orders union constituents as
    // `ElementRef<HTMLInputElement> | HTMLInputElement`.
    assert!(
        get_diagnostic_lines(&diags[0]).join("\n").contains(
            "Type 'HTMLDivElement' is not assignable to type 'ElementRef<HTMLInputElement> | HTMLInputElement'"
        )
    );
}

#[test]
fn input_coercion_should_type_check_a_two_way_binding_to_an_input_with_a_transform() {
    let env = setup_input_coercion();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, Input, Output, EventEmitter} from '@angular/core';

          export function toNumber(val: boolean | string) { return 1; }

          @Directive({selector: '[dir]'})
          export class CoercionDir {
            @Input({transform: toNumber}) val!: number;
            @Output() valChange = new EventEmitter<number>();
          }

          @Component({
            template: '<input dir [(val)]="invalidType">',
            imports: [CoercionDir],
          })
          export class FooCmp {
            invalidType = 1;
          }
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Type 'number' is not assignable to type 'string | boolean'."
    );
}

// ---- describe('restricted inputs') ----

const RESTRICTED_DIRECTIVE_DECLARATION: &str = r"
            @Directive({
              selector: '[dir]',
              standalone: false,
            })
            export class TestDir {
              @Input()
              protected protectedField!: string;
              @Input()
              private privateField!: string;
              @Input()
              readonly readonlyField!: string;
            }
      ";

fn correct_type_inputs_to_restricted_fields() -> String {
    format!(
        r#"
            import {{Component, NgModule, Input, Directive}} from '@angular/core';

            @Component({{
              selector: 'blah',
              template: '<div dir [readonlyField]="value" [protectedField]="value" [privateField]="value"></div>',
              standalone: false,
            }})
            export class FooCmp {{
              value = "value";
            }}

            {RESTRICTED_DIRECTIVE_DECLARATION}

            @NgModule({{
              declarations: [FooCmp, TestDir],
            }})
            export class FooModule {{}}
        "#
    )
}

fn correct_inputs_to_restricted_fields_from_base_class() -> String {
    format!(
        r#"
            import {{Component, NgModule, Input, Directive}} from '@angular/core';

            @Component({{
              selector: 'blah',
              template: '<div child-dir [readonlyField]="value" [protectedField]="value" [privateField]="value"></div>',
              standalone: false,
            }})
            export class FooCmp {{
              value = "value";
            }}

            {RESTRICTED_DIRECTIVE_DECLARATION}

            @Directive({{
              selector: '[child-dir]',
              standalone: false,
            }})
            export class ChildDir extends TestDir {{
            }}

            @NgModule({{
              declarations: [FooCmp, ChildDir],
            }})
            export class FooModule {{}}
        "#
    )
}

fn expect_illegal_assignment_errors(diags: &[ngrs_ngtsc::diagnostics::NgDiagnostic]) {
    assert_eq!(diags.len(), 3);
    let mut actual: Vec<String> = diags.iter().map(|d| top_level_message(d).to_owned()).collect();
    actual.sort();
    let mut expected = vec![
        "Property 'protectedField' is protected and only accessible within class 'TestDir' and its subclasses.".to_owned(),
        "Property 'privateField' is private and only accessible within class 'TestDir'.".to_owned(),
        "Cannot assign to 'readonlyField' because it is a read-only property.".to_owned(),
    ];
    expected.sort();
    assert_eq!(actual, expected);
}

#[test]
fn restricted_inputs_strict_access_modifiers_should_produce_diagnostics_for_inputs_which_assign_to_readonly_private_and_protected_fields()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({
            "strictTemplates": true,
            "strictInputTypes": true,
            "strictInputAccessModifiers": true
        }),
        None,
        None,
    );
    env.write("test.ts", &correct_type_inputs_to_restricted_fields());
    expect_illegal_assignment_errors(&env.drive_diagnostics());
}

#[test]
fn restricted_inputs_strict_access_modifiers_should_produce_diagnostics_for_inputs_inherited_from_a_base_class()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({
            "strictTemplates": true,
            "strictInputTypes": true,
            "strictInputAccessModifiers": true
        }),
        None,
        None,
    );
    env.write(
        "test.ts",
        &correct_inputs_to_restricted_fields_from_base_class(),
    );
    expect_illegal_assignment_errors(&env.drive_diagnostics());
}

#[test]
fn restricted_inputs_strict_access_modifiers_should_report_invalid_type_assignment_when_field_name_is_not_a_valid_js_identifier()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({
            "strictTemplates": true,
            "strictInputTypes": true,
            "strictInputAccessModifiers": true
        }),
        None,
        None,
    );
    env.write(
        "test.ts",
        r#"
            import {Component, NgModule, Input, Directive} from '@angular/core';

            @Component({
              selector: 'blah',
              template: '<div dir [private-input.xs]="value"></div>',
              standalone: false,
            })
            export class FooCmp {
              value = 5;
            }

            @Directive({
              selector: '[dir]',
              standalone: false,
            })
            export class TestDir {
              @Input()
              private 'private-input.xs'!: string;
            }

            @NgModule({
              declarations: [FooCmp, TestDir],
            })
            export class FooModule {}
          "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Type 'number' is not assignable to type 'string'."
    );
}

#[test]
fn restricted_inputs_with_strict_inputs_should_not_produce_diagnostics_for_correct_inputs() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictInputTypes": true }),
        None,
        None,
    );
    env.write("test.ts", &correct_type_inputs_to_restricted_fields());
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn restricted_inputs_with_strict_inputs_should_not_produce_diagnostics_for_correct_inputs_inherited_from_a_base_class()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictInputTypes": true }),
        None,
        None,
    );
    env.write(
        "test.ts",
        &correct_inputs_to_restricted_fields_from_base_class(),
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn restricted_inputs_with_strict_inputs_should_widen_the_inferred_literal_type_of_readonly_fields()
{
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictInputTypes": true }),
        None,
        None,
    );
    env.write(
        "test.ts",
        r#"
            import {Component, NgModule, Input, Directive} from '@angular/core';

            @Component({
              selector: 'blah',
              template: '<div dir [showBadge]="true"></div>',
              standalone: false,
            })
            export class FooCmp {}

            @Directive({
              selector: '[dir]',
              standalone: false,
            })
            export class TestDir {
              // Inferred as the literal type `false`; the binding must widen it to `boolean`.
              @Input() readonly showBadge = false;
            }

            @NgModule({
              declarations: [FooCmp, TestDir],
            })
            export class FooModule {}
          "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn restricted_inputs_with_strict_inputs_should_produce_diagnostics_when_assigning_incorrect_type_to_readonly_private_or_protected_fields()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictInputTypes": true }),
        None,
        None,
    );
    env.write(
        "test.ts",
        &format!(
            r#"
            import {{Component, NgModule, Input, Directive}} from '@angular/core';

            @Component({{
              selector: 'blah',
              template: '<div dir [readonlyField]="value" [protectedField]="value" [privateField]="value"></div>',
              standalone: false,
            }})
            export class FooCmp {{
              value = 1;
            }}

            {RESTRICTED_DIRECTIVE_DECLARATION}

            @NgModule({{
              declarations: [FooCmp, TestDir],
            }})
            export class FooModule {{}}
        "#
        ),
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 3);
    assert_eq!(
        top_level_message(&diags[0]),
        "Type 'number' is not assignable to type 'string'."
    );
    assert_eq!(
        top_level_message(&diags[1]),
        "Type 'number' is not assignable to type 'string'."
    );
    assert_eq!(
        top_level_message(&diags[2]),
        "Type 'number' is not assignable to type 'string'."
    );
}

#[test]
fn should_not_produce_diagnostics_for_undeclared_inputs() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictInputTypes": true }),
        None,
        None,
    );
    env.write(
        "test.ts",
        r#"
            import {Component, NgModule, Input, Directive} from '@angular/core';

            @Component({
              selector: 'blah',
              template: '<div dir [undeclared]="value"></div>',
              standalone: false,
            })
            export class FooCmp {
              value = "value";
            }

            @Directive({
              selector: '[dir]',
              inputs: ['undeclared'],
              standalone: false,
            })
            export class TestDir {
            }

            @NgModule({
              declarations: [FooCmp, TestDir],
            })
            export class FooModule {}
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_produce_diagnostics_for_invalid_expressions_when_assigned_into_an_undeclared_input() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictInputTypes": true }),
        None,
        None,
    );
    env.write(
        "test.ts",
        r#"
            import {Component, NgModule, Input, Directive} from '@angular/core';

            @Component({
              selector: 'blah',
              template: '<div dir [undeclared]="value"></div>',
              standalone: false,
            })
            export class FooCmp {
            }

            @Directive({
              selector: '[dir]',
              inputs: ['undeclared'],
              standalone: false,
            })
            export class TestDir {
            }

            @NgModule({
              declarations: [FooCmp, TestDir],
            })
            export class FooModule {}
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Property 'value' does not exist on type 'FooCmp'."
    );
}

#[test]
fn should_not_produce_diagnostics_for_undeclared_inputs_inherited_from_a_base_class() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictInputTypes": true }),
        None,
        None,
    );
    env.write(
        "test.ts",
        r#"
            import {Component, NgModule, Input, Directive} from '@angular/core';

            @Component({
              selector: 'blah',
              template: '<div dir [undeclaredBase]="value"></div>',
              standalone: false,
            })
            export class FooCmp {
              value = "value";
            }

            @Directive({
              inputs: ['undeclaredBase'],
              standalone: false,
            })
            export class BaseDir {
            }

            @Directive({
              selector: '[dir]',
              standalone: false,
            })
            export class TestDir extends BaseDir {
            }

            @NgModule({
              declarations: [FooCmp, TestDir],
            })
            export class FooModule {}
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_type_check_object_spread_assignments_in_templates() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test',
          template: '@let obj = {a: 1, ...foo}; {{checkObj(obj)}}',
        })
        export class TestCmp {
          foo = {b: 'two'};

          checkObj(obj: {a: number, b: number}) {}
        }
      ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    // Note: TypeScript 7 (`tsrs_checker`) preserves left-to-right property declaration order
    // `{ a: number; b: string; }` for `{ a: 1, ...foo }`.
    assert!(
        top_level_message(&diags[0]).contains(
            "Argument of type '{ a: number; b: string; }' is not assignable to parameter of type '{ a: number; b: number; }'."
        )
    );
}

#[test]
fn should_type_check_array_spread_elements_in_templates() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test',
          template: '@let array = [1, ...foo]; {{checkArray(array)}}',
        })
        export class TestCmp {
          foo = ['two'];

          checkArray(arr: number[]) {}
        }
      ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Argument of type '(string | number)[]' is not assignable to parameter of type 'number[]'."
    );
}

#[test]
fn should_type_check_rest_arguments_in_a_function_call() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test',
          template: `{{fn('one', ...rest)}}`,
        })
        export class TestCmp {
          rest = [2];
          fn(first: string, ...rest: string[]) {}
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

// ---- describe('template literals') ----

#[test]
fn template_literals_should_treat_template_literals_as_strings() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: 'Result: {{getValue(`foo`)}}',
          })
          export class Main {
            getValue(value: number) {
              return value;
            }
          }
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Argument of type 'string' is not assignable to parameter of type 'number'."
    );
}

#[test]
fn template_literals_should_check_interpolations_inside_template_literals() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: '{{`Hello ${getName(123)}`}}',
          })
          export class Main {
            getName(value: string) {
              return value;
            }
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
fn template_literals_should_check_template_literals_with_escaped_characters() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: '{{\`Hello \\`${check(name)}\\`\`}}',
          })
          export class Main {
            name = 'test';
            check(input: number): string {
              return String(input);
            }
          }
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Argument of type 'string' is not assignable to parameter of type 'number'."
    );
}

// ---- describe('tagged template literals') ----

#[test]
fn tagged_template_literals_should_not_produce_diagnostics_for_valid_tagged_literals() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            template: 'Result: {{ tag`foo` }} {{ tag`foo ${"bar"}` }}',
          })
          export class Main {
            tag(strings: TemplateStringsArray, ...args: string[]) {
              return '';
            }
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn tagged_template_literals_should_treat_tagged_template_literals_as_strings() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: 'Result: {{ getValue(tag`foo`) }}',
          })
          export class Main {
            getValue(value: number) {
              return value;
            }
            tag(strings: TemplateStringsArray, ...args: string[]) {
              return '';
            }
          }
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        get_diagnostic_lines(&diags[0]),
        vec!["Argument of type 'string' is not assignable to parameter of type 'number'."]
    );
}

#[test]
fn tagged_template_literals_should_produce_diagnostics_for_invalid_tag_function() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: 'Result: {{ null`foo` }}',
          })
          export class Main { }
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        get_diagnostic_lines(&diags[0]),
        vec![
            "This expression is not callable.",
            "  Type 'null' has no call signatures.",
        ]
    );
}

#[test]
fn tagged_template_literals_should_produce_diagnostics_for_invalid_tag_function_arguments() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            template: 'Result: {{ tag`foo${"str"}` }}',
          })
          export class Main {
            tag(strings: TemplateStringsArray, arg1: number, arg2: string) {
              return '';
            }
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        get_diagnostic_lines(&diags[0]),
        vec!["Expected 3 arguments, but got 2."]
    );
}

// ---- describe('legacy schema checking with the DOM schema') ----

#[test]
fn legacy_dom_schema_should_check_for_unknown_elements() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": false }), None, None);
    env.write(
        "test.ts",
        r"
        import {Component, NgModule} from '@angular/core';
        @Component({
          selector: 'blah',
          template: '<foo>test</foo>',
          standalone: false,
        })
        export class FooCmp {}
        @NgModule({
          declarations: [FooCmp],
        })
        export class FooModule {}
      ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        top_level_message(&diags[0]).starts_with(
            "'foo' is not a known element:\n1. If 'foo' is an Angular component, then verify that it is part of this module.\n2. To allow any element add 'NO_ERRORS_SCHEMA' to the '@NgModule.schemas' of this component. Find more at "
        )
    );
}

#[test]
fn legacy_dom_schema_should_check_for_unknown_elements_in_standalone_components() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": false }), None, None);
    env.write(
        "test.ts",
        r"
        import {Component, NgModule} from '@angular/core';
        @Component({
          selector: 'blah',
          template: '<foo>test</foo>',
        })
        export class FooCmp {}
        @NgModule({
          imports: [FooCmp],
        })
        export class FooModule {}
      ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        top_level_message(&diags[0]).starts_with(
            "'foo' is not a known element:\n1. If 'foo' is an Angular component, then verify that it is included in the '@Component.imports' of this component.\n2. To allow any element add 'NO_ERRORS_SCHEMA' to the '@Component.schemas' of this component. Find more at "
        )
    );
}

#[test]
fn legacy_dom_schema_should_check_for_unknown_properties_in_standalone_components() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": false }), None, None);
    env.write(
        "test.ts",
        r#"
          import {Component, NgModule} from '@angular/core';
          @Component({
            selector: 'my-comp',
            template: '...',
          })
          export class MyComp {}

          @Component({
            selector: 'blah',
            imports: [MyComp],
            template: '<my-comp [foo]="true"></my-comp>',
          })
          export class FooCmp {}
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        top_level_message(&diags[0]).contains(
            "Can't bind to 'foo' since it isn't a known property of 'my-comp'.\n1. If 'my-comp' is an Angular component and it has 'foo' input, then verify that it is included in the '@Component.imports' of this component.\n2. If 'my-comp' is a Web Component then add 'CUSTOM_ELEMENTS_SCHEMA' to the '@Component.schemas' of this component to suppress this message.\n3. To allow any property add 'NO_ERRORS_SCHEMA' to the '@Component.schemas' of this component."
        )
    );
}

#[test]
fn legacy_dom_schema_should_have_a_descriptive_error_for_unknown_elements_that_contain_a_dash() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": false }), None, None);
    env.write(
        "test.ts",
        r"
        import {Component, NgModule} from '@angular/core';
        @Component({
          selector: 'blah',
          template: '<my-foo>test</my-foo>',
          standalone: false,
        })
        export class FooCmp {}
        @NgModule({
          declarations: [FooCmp],
        })
        export class FooModule {}
      ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        top_level_message(&diags[0]).starts_with(
            "'my-foo' is not a known element:\n1. If 'my-foo' is an Angular component, then verify that it is part of this module.\n2. If 'my-foo' is a Web Component then add 'CUSTOM_ELEMENTS_SCHEMA' to the '@NgModule.schemas' of this component to suppress this message. Find more at "
        )
    );
}

#[test]
fn legacy_dom_schema_should_have_a_descriptive_error_for_unknown_elements_that_contain_a_dash_in_standalone_components()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": false }), None, None);
    env.write(
        "test.ts",
        r"
        import {Component, NgModule} from '@angular/core';
        @Component({
          selector: 'blah',
          template: '<my-foo>test</my-foo>',
        })
        export class FooCmp {}
        @NgModule({
          imports: [FooCmp],
        })
        export class FooModule {}
      ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        top_level_message(&diags[0]).starts_with(
            "'my-foo' is not a known element:\n1. If 'my-foo' is an Angular component, then verify that it is included in the '@Component.imports' of this component.\n2. If 'my-foo' is a Web Component then add 'CUSTOM_ELEMENTS_SCHEMA' to the '@Component.schemas' of this component to suppress this message. Find more at "
        )
    );
}

#[test]
fn legacy_dom_schema_should_check_for_unknown_properties() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": false }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component, NgModule} from '@angular/core';
        @Component({
          selector: 'blah',
          template: '<div [foo]="1">test</div>',
          standalone: false,
        })
        export class FooCmp {}
        @NgModule({
          declarations: [FooCmp],
        })
        export class FooModule {}
      "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        top_level_message(&diags[0])
            .starts_with("Can't bind to 'foo' since it isn't a known property of 'div'. Find more at ")
    );
}

#[test]
fn legacy_dom_schema_should_have_a_descriptive_error_for_unknown_properties_with_an_ng_prefix() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": false }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component, NgModule} from '@angular/core';
        @Component({
          selector: 'blah',
          template: '<div [foo]="1">test</div>',
          standalone: false,
        })
        export class FooCmp {}
        @NgModule({
          declarations: [FooCmp],
        })
        export class FooModule {}
      "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        top_level_message(&diags[0])
            .starts_with("Can't bind to 'foo' since it isn't a known property of 'div'. Find more at ")
    );
}

// ---- describe('strictNgTemplateTypes') (part 1) ----

#[test]
fn strict_ng_template_types_should_check_for_unknown_properties_on_an_ng_template() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictNgTemplateTypes": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';
        @Component({
          selector: 'blah',
          template: '<ng-template [foo]="1"></ng-template>',
        })
        export class FooCmp {}
      "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Can't bind to 'foo' since it isn't a known property of 'ng-template'.\n1. If 'foo' is an Angular directive, then add 'CommonModule' to the '@Component.imports' of this component.\n2. To allow any property add 'NO_ERRORS_SCHEMA' to the '@Component.schemas' of this component. Find more at https://next.angular.dev/errors/NG8002"
    );
}

#[test]
fn strict_ng_template_types_should_not_check_for_unknown_properties_on_an_ng_template_when_no_errors_schema_is_used()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictNgTemplateTypes": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component, NO_ERRORS_SCHEMA} from '@angular/core';
        @Component({
          selector: 'blah',
          template: '<ng-template [foo]="1"></ng-template>',
          schemas: [NO_ERRORS_SCHEMA],
        })
        export class FooCmp {}
      "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn strict_ng_template_types_should_not_report_properties_on_an_ng_template_that_are_claimed_by_a_directive()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictNgTemplateTypes": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component, Directive, Input} from '@angular/core';
        @Directive({selector: '[foo]'})
        export class FooDir {
          @Input() foo: number = 0;
        }
        @Component({
          selector: 'blah',
          imports: [FooDir],
          template: '<ng-template [foo]="1"></ng-template>',
        })
        export class FooCmp {}
      "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn strict_ng_template_types_should_not_report_a_binding_that_matches_a_directive_selector_without_a_corresponding_input()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictNgTemplateTypes": true }), None, None);
    env.write(
        "test.ts",
        r"
        import {Component, Directive} from '@angular/core';
        @Directive({selector: '[foobar]'})
        export class FoobarDirective {}
        @Component({
          selector: 'blah',
          imports: [FoobarDirective],
          template: '<ng-template #foo [foobar]>foo</ng-template>',
        })
        export class FooCmp {}
      ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn strict_ng_template_types_should_not_report_an_ng_template_inside_an_svg_element() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictNgTemplateTypes": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component, Directive} from '@angular/core';
        @Directive({selector: '[ngTemplateOutlet]'})
        export class NgTemplateOutlet {}
        @Component({
          selector: 'blah',
          imports: [NgTemplateOutlet],
          template: '<svg><ng-template [ngTemplateOutlet]="foo"></ng-template></svg>',
        })
        export class FooCmp {
          foo: any;
        }
      "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn strict_ng_template_types_should_type_check_the_bound_expression_even_when_the_binding_only_matches_a_directive_selector()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictNgTemplateTypes": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component, Directive} from '@angular/core';
        @Directive({selector: '[foobar]'})
        export class FoobarDirective {}
        @Component({
          selector: 'blah',
          imports: [FoobarDirective],
          template: '<ng-template [foobar]="missingProp"></ng-template>',
        })
        export class FooCmp {}
      "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        flatten_diagnostic_message_text(&diags[0])
            .contains("Property 'missingProp' does not exist on type 'FooCmp'")
    );
}

#[test]
fn strict_ng_template_types_should_type_check_inputs_on_directives_matching_namespaced_ng_template_elements()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictNgTemplateTypes": true }), None, None);
    env.write(
        "test.ts",
        r"
        import {Component, Directive, input} from '@angular/core';
        @Directive({selector: '[svgDir]'})
        export class SvgDir {
          readonly req = input.required<string>();
        }
        @Component({
          selector: 'blah',
          imports: [SvgDir],
          template: '<svg><ng-template svgDir></ng-template></svg>',
        })
        export class FooCmp {}
      ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        flatten_diagnostic_message_text(&diags[0])
            .contains("Required input 'req' from directive SvgDir must be specified")
    );
}

#[test]
fn strict_ng_template_types_should_report_standard_dom_properties_on_ng_template() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictNgTemplateTypes": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';
        @Component({
          selector: 'blah',
          template: '<ng-template [id]="\'my-id\'"></ng-template>',
        })
        export class FooCmp {}
      "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        flatten_diagnostic_message_text(&diags[0])
            .contains("Can't bind to 'id' since it isn't a known property of 'ng-template'")
    );
}

// ---- describe('strictNgTemplateTypes') (part 2) ----

#[test]
fn strict_ng_template_types_should_report_unknown_properties_on_ng_template_even_when_custom_elements_schema_is_present()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictNgTemplateTypes": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component, CUSTOM_ELEMENTS_SCHEMA} from '@angular/core';
        @Component({
          selector: 'blah',
          schemas: [CUSTOM_ELEMENTS_SCHEMA],
          template: '<ng-template [foo]="1"></ng-template>',
        })
        export class FooCmp {}
      "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        flatten_diagnostic_message_text(&diags[0])
            .contains("Can't bind to 'foo' since it isn't a known property of 'ng-template'")
    );
}

#[test]
fn strict_ng_template_types_should_check_nested_ng_template_schema_in_template_bodies_with_deep_schema_checks()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({
            "strictTemplates": false,
            "annotateForClosureCompiler": true,
            "strictNgTemplateTypes": true
        }),
        None,
        None,
    );
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';
        @Component({
          selector: 'blah',
          template: '<ng-template><ng-template [foo]="1"></ng-template></ng-template>',
        })
        export class FooCmp {}
      "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        flatten_diagnostic_message_text(&diags[0])
            .contains("Can't bind to 'foo' since it isn't a known property of 'ng-template'")
    );
}

#[test]
fn strict_ng_template_types_should_check_unclaimed_inputs_on_nested_ng_template_matching_a_directive_with_deep_schema_checks()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({
            "strictTemplates": false,
            "annotateForClosureCompiler": true,
            "strictNgTemplateTypes": true
        }),
        None,
        None,
    );
    env.write(
        "test.ts",
        r#"
        import {Component, Directive} from '@angular/core';
        @Directive({selector: '[myDir]'})
        export class MyDir {}
        @Component({
          selector: 'blah',
          imports: [MyDir],
          template: '<ng-template><ng-template myDir [foo]="1"></ng-template></ng-template>',
        })
        export class FooCmp {}
      "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        flatten_diagnostic_message_text(&diags[0])
            .contains("Can't bind to 'foo' since it isn't a known property of 'ng-template'")
    );
}

#[test]
fn strict_ng_template_types_should_not_report_an_ng_template_inside_an_xhtml_element() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictNgTemplateTypes": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component, Directive} from '@angular/core';
        @Directive({selector: '[ngIf]'})
        export class NgIf {}
        @Component({
          selector: 'blah',
          imports: [NgIf],
          template: '<xhtml:div xmlns:xhtml="http://www.w3.org/1999/xhtml"><ng-template [ngIf]="true"></ng-template></xhtml:div>',
        })
        export class FooCmp {}
      "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn strict_ng_template_types_should_not_report_an_ng_template_error_for_unknown_structural_directives()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictNgTemplateTypes": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';
        @Component({
          selector: 'blah',
          template: '<div *unknown="1"></div>',
        })
        export class FooCmp {}
      "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        flatten_diagnostic_message_text(&diags[0])
            .contains("A structural directive `unknown` was used in the template")
    );
}

#[test]
fn strict_ng_template_types_should_report_unclaimed_properties_on_an_ng_template_that_matches_a_directive()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictNgTemplateTypes": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component, Directive, Input} from '@angular/core';
        @Directive({selector: '[foo]'})
        export class FooDir {
          @Input() foo: number = 0;
        }
        @Component({
          selector: 'blah',
          imports: [FooDir],
          template: '<ng-template [foo]="1" [bar]="2"></ng-template>',
        })
        export class FooCmp {}
      "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Can't bind to 'bar' since it isn't a known property of 'ng-template'.\n1. If 'bar' is an Angular directive, then add 'CommonModule' to the '@Component.imports' of this component.\n2. To allow any property add 'NO_ERRORS_SCHEMA' to the '@Component.schemas' of this component. Find more at https://next.angular.dev/errors/NG8002"
    );
}

#[test]
fn strict_ng_template_types_should_not_report_properties_on_an_ng_template_inside_an_explicitly_namespaced_element()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictNgTemplateTypes": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';
        import {CommonModule} from '@angular/common';
        @Component({
          selector: 'blah',
          imports: [CommonModule],
          template: `
            <ng-template>
              <xhtml:div xmlns:xhtml="http://www.w3.org/1999/xhtml">
                <ng-template [ngIf]="true"> </ng-template>
              </xhtml:div>
            </ng-template>
          `,
        })
        export class FooCmp {}
      "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn strict_ng_template_types_should_not_report_properties_on_an_ng_template_inside_an_svg_element_with_common_module()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictNgTemplateTypes": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';
        import {CommonModule} from '@angular/common';
        @Component({
          selector: 'blah',
          imports: [CommonModule],
          template: `
            <ng-template #foo>foo</ng-template>
            <svg>
              <ng-template [ngTemplateOutlet]="foo"></ng-template>
            </svg>
          `,
        })
        export class FooCmp {}
      "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn legacy_dom_schema_should_convert_property_names_when_binding_special_properties() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": false }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component, NgModule} from '@angular/core';
        @Component({
          selector: 'blah',
          template: '<label [for]="test">',
          standalone: false,
        })
        export class FooCmp {
          test: string = 'test';
        }
        @NgModule({
          declarations: [FooCmp],
        })
        export class FooModule {}
      "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn legacy_dom_schema_should_produce_diagnostics_for_custom_elements_when_not_using_custom_elements_schema()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": false }), None, None);
    env.write(
        "test.ts",
        r#"
          import {Component, NgModule} from '@angular/core';
          @Component({
            selector: 'blah',
            template: '<custom-element [foo]="1">test</custom-element>',
            standalone: false,
          })
          export class FooCmp {}
          @NgModule({
            declarations: [FooCmp],
          })
          export class FooModule {}
      "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2);
    assert!(
        top_level_message(&diags[0]).starts_with(
            "'custom-element' is not a known element:\n1. If 'custom-element' is an Angular component, then verify that it is part of this module.\n2. If 'custom-element' is a Web Component then add 'CUSTOM_ELEMENTS_SCHEMA' to the '@NgModule.schemas' of this component to suppress this message. Find more at "
        )
    );
    assert!(
        top_level_message(&diags[1]).starts_with(
            "Can't bind to 'foo' since it isn't a known property of 'custom-element'.\n1. If 'custom-element' is an Angular component and it has 'foo' input, then verify that it is part of this module.\n2. If 'custom-element' is a Web Component then add 'CUSTOM_ELEMENTS_SCHEMA' to the '@NgModule.schemas' of this component to suppress this message.\n3. To allow any property add 'NO_ERRORS_SCHEMA' to the '@NgModule.schemas' of this component. Find more at "
        )
    );
}

#[test]
fn legacy_dom_schema_should_not_produce_diagnostics_for_custom_elements_when_using_custom_elements_schema()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": false }), None, None);
    env.write(
        "test.ts",
        r#"
            import {Component, NgModule, CUSTOM_ELEMENTS_SCHEMA} from '@angular/core';

            @Component({
              selector: 'blah',
              template: '<custom-element [foo]="1">test</custom-element>',
              standalone: false,
            })
            export class FooCmp {}

            @NgModule({
              declarations: [FooCmp],
              schemas: [CUSTOM_ELEMENTS_SCHEMA],
            })
            export class FooModule {}
          "#,
    );
    let diags = env.drive_diagnostics();
    assert!(diags.is_empty());
}

#[test]
fn should_report_unknown_element_error_when_matched_only_by_an_attribute_directive() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictUnknownElements": true }),
        None,
        None,
    );
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, Input} from '@angular/core';

          @Directive({
            selector: '[formControl]',
          })
          export class FormControlDir {
            @Input() formControl!: any;
          }

          @Component({
            selector: 'test-cmp',
            imports: [FormControlDir],
            template: '<tn-uploader [formControl]="ctrl"></tn-uploader>',
          })
          export class TestCmp {
            ctrl = {};
          }
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        top_level_message(&diags[0]).starts_with(
            "'tn-uploader' is not a known element:\n1. If 'tn-uploader' is an Angular component, then verify that it is included in the '@Component.imports' of this component.\n2. If 'tn-uploader' is a Web Component then add 'CUSTOM_ELEMENTS_SCHEMA' to the '@Component.schemas' of this component to suppress this message. Find more at "
        )
    );
}

#[test]
fn should_not_report_unknown_element_error_when_matched_by_a_directive_targeting_the_tag_name() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictUnknownElements": true }),
        None,
        None,
    );
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, Input} from '@angular/core';

          @Directive({
            selector: 'router-outlet',
          })
          export class RouterOutletDir {
            @Input() name: string = '';
          }

          @Component({
            selector: 'test-cmp',
            imports: [RouterOutletDir],
            template: '<router-outlet [name]="outletName"></router-outlet>',
          })
          export class TestCmp {
            outletName = 'main';
          }
        "#,
    );
    let diags = env.drive_diagnostics();
    assert!(diags.is_empty());
}

#[test]
fn should_not_report_unknown_element_error_when_matched_by_attribute_directive_with_custom_elements_schema()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictUnknownElements": true }),
        None,
        None,
    );
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, Input, CUSTOM_ELEMENTS_SCHEMA} from '@angular/core';

          @Directive({
            selector: '[formControl]',
          })
          export class FormControlDir {
            @Input() formControl!: any;
          }

          @Component({
            selector: 'test-cmp',
            imports: [FormControlDir],
            schemas: [CUSTOM_ELEMENTS_SCHEMA],
            template: '<tn-uploader [formControl]="ctrl"></tn-uploader>',
          })
          export class TestCmp {
            ctrl = {};
          }
        "#,
    );
    let diags = env.drive_diagnostics();
    assert!(diags.is_empty());
}

#[test]
fn should_not_report_unknown_element_error_for_standard_html_element_with_attribute_directive() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictUnknownElements": true }),
        None,
        None,
    );
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, Input} from '@angular/core';

          @Directive({
            selector: '[matButton]',
          })
          export class MatButtonDir {
            @Input() color: string = '';
          }

          @Component({
            selector: 'test-cmp',
            imports: [MatButtonDir],
            template: '<button matButton [color]="btnColor">Click</button>',
          })
          export class TestCmp {
            btnColor = 'primary';
          }
        "#,
    );
    let diags = env.drive_diagnostics();
    assert!(diags.is_empty());
}

#[test]
fn legacy_dom_schema_should_not_produce_diagnostics_when_using_no_errors_schema() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": false }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component, NgModule, NO_ERRORS_SCHEMA} from '@angular/core';

        @Component({
          selector: 'blah',
          template: '<foo [bar]="1"></foo>',
          standalone: false,
        })
        export class FooCmp {}

        @NgModule({
          declarations: [FooCmp],
          schemas: [NO_ERRORS_SCHEMA],
        })
        export class FooModule {}
      "#,
    );
    let diags = env.drive_diagnostics();
    assert!(diags.is_empty());
}

#[test]
fn legacy_dom_schema_should_allow_html_elements_inside_svg_foreign_object() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": false }), None, None);
    env.write(
        "test.ts",
        r"
        import {Component, NgModule} from '@angular/core';
        @Component({
          selector: 'blah',
          template: `
            <svg>
              <svg:foreignObject>
                <xhtml:div>Hello</xhtml:div>
              </svg:foreignObject>
            </svg>
          `,
          standalone: false,
        })
        export class FooCmp {}
        @NgModule({
          declarations: [FooCmp],
        })
        export class FooModule {}
      ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn legacy_dom_schema_should_allow_html_elements_without_explicit_namespace_inside_svg_foreign_object()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": false }), None, None);
    env.write(
        "test.ts",
        r"
        import {Component, NgModule} from '@angular/core';
        @Component({
          template: `
            <svg>
              <foreignObject>
                <div>Hello</div>
              </foreignObject>
            </svg>
          `,
          standalone: false,
        })
        export class FooCmp {}
        @NgModule({
          declarations: [FooCmp],
        })
        export class FooModule {}
      ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn legacy_dom_schema_should_check_for_unknown_elements_inside_an_svg_foreign_object() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": false }), None, None);
    env.write(
        "test.ts",
        r"
        import {Component, NgModule} from '@angular/core';
        @Component({
          selector: 'blah',
          template: `
            <svg>
              <svg:foreignObject>
                <xhtml:foo>Hello</xhtml:foo>
              </svg:foreignObject>
            </svg>
          `,
          standalone: false,
        })
        export class FooCmp {}
        @NgModule({
          declarations: [FooCmp],
        })
        export class FooModule {}
      ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        top_level_message(&diags[0]).starts_with(
            "'foo' is not a known element:\n1. If 'foo' is an Angular component, then verify that it is part of this module.\n2. To allow any element add 'NO_ERRORS_SCHEMA' to the '@NgModule.schemas' of this component. Find more at "
        )
    );
}

#[test]
fn legacy_dom_schema_should_check_for_unknown_elements_without_explicit_namespace_inside_an_svg_foreign_object()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": false }), None, None);
    env.write(
        "test.ts",
        r"
        import {Component, NgModule} from '@angular/core';
        @Component({
          selector: 'blah',
          template: `
            <svg>
              <foreignObject>
                <foo>Hello</foo>
              </foreignObject>
            </svg>
          `,
          standalone: false,
        })
        export class FooCmp {}
        @NgModule({
          declarations: [FooCmp],
        })
        export class FooModule {}
      ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        top_level_message(&diags[0]).starts_with(
            "'foo' is not a known element:\n1. If 'foo' is an Angular component, then verify that it is part of this module.\n2. To allow any element add 'NO_ERRORS_SCHEMA' to the '@NgModule.schemas' of this component. Find more at "
        )
    );
}

#[test]
fn legacy_dom_schema_should_allow_math_elements() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": false }), None, None);
    env.write(
        "test.ts",
        r"
            import {Component} from '@angular/core';
            @Component({
              template: `
                <math>
                  <mfrac>
                    <mn>1</mn>
                    <msqrt>
                      <mn>2</mn>
                    </msqrt>
                  </mfrac>
                </math>
              `,
            })
            export class MathCmp {}
          ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

// ---- ['sync', 'async'].forEach((mode) => describe(`error locations [${mode}]`)) ----

fn run_error_locations_direct(is_async: bool) {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    if is_async {
        env.enable_preloading();
    }
    env.write(
        "test.ts",
        r"
          import {Component, NgModule} from '@angular/core';

          @Component({
            selector: 'test',
            template: `<p>
              {{user.does_not_exist}}
            </p>`,
            standalone: false,
          })
          export class TestCmp {
            user: {name: string}[];
          }",
    );

    let diags = if is_async {
        env.drive_diagnostics_async()
    } else {
        env.drive_diagnostics()
    };
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].file.expect("file").file_name(), "/test.ts");
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "does_not_exist");
}

fn run_error_locations_indirect(is_async: bool) {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    if is_async {
        env.enable_preloading();
    }
    env.write(
        "test.ts",
        r"
          import {Component, NgModule} from '@angular/core';

          const TEMPLATE = `<p>
            {{user.does_not_exist}}
          </p>`;

          @Component({
            selector: 'test',
            template: TEMPLATE,
            standalone: false,
          })
          export class TestCmp {
            user: {name: string}[];
          }",
    );

    let diags = if is_async {
        env.drive_diagnostics_async()
    } else {
        env.drive_diagnostics()
    };
    assert_eq!(diags.len(), 1);
    assert_eq!(
        diags[0].file.expect("file").file_name(),
        "/test.ts (TestCmp template)"
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "does_not_exist");
    assert_eq!(
        get_source_code_for_related(&diags[0].related_information[0]),
        "TEMPLATE"
    );
}

fn run_error_locations_external(is_async: bool) {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    if is_async {
        env.enable_preloading();
    }
    env.write(
        "template.html",
        "<p>\n          {{user.does_not_exist}}\n        </p>",
    );
    env.write(
        "test.ts",
        r"
          import {Component, NgModule} from '@angular/core';


          @Component({
            selector: 'test',
            templateUrl: './template.html',
            standalone: false,
          })
          export class TestCmp {
            user: {name: string}[];
          }",
    );

    let diags = if is_async {
        env.drive_diagnostics_async()
    } else {
        env.drive_diagnostics()
    };
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].file.expect("file").file_name(), "/template.html");
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "does_not_exist");
    assert_eq!(
        get_source_code_for_related(&diags[0].related_information[0]),
        "'./template.html'"
    );
}

#[test]
fn error_locations_sync_should_be_correct_for_direct_templates() {
    run_error_locations_direct(false);
}

#[test]
fn error_locations_sync_should_be_correct_for_indirect_templates() {
    run_error_locations_indirect(false);
}

#[test]
fn error_locations_sync_should_be_correct_for_external_templates() {
    run_error_locations_external(false);
}

#[test]
fn error_locations_async_should_be_correct_for_direct_templates() {
    run_error_locations_direct(true);
}

#[test]
fn error_locations_async_should_be_correct_for_indirect_templates() {
    run_error_locations_indirect(true);
}

#[test]
fn error_locations_async_should_be_correct_for_external_templates() {
    run_error_locations_external(true);
}

// ---- describe('option compatibility verification') ----

#[test]
fn option_compatibility_should_error_if_strict_templates_is_false_when_extended_diagnostics_is_configured()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write("index.ts", "export const a = 1;");
    env.tsconfig(
        json!({ "strictTemplates": false, "extendedDiagnostics": {} }),
        None,
        None,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        flatten_diagnostic_message_text(&diags[0]).contains(
            "Angular compiler option \"extendedDiagnostics\" is configured, however \"strictTemplates\" is disabled."
        )
    );
}

#[test]
fn option_compatibility_should_not_error_if_strict_templates_is_true_when_extended_diagnostics_is_configured()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write("index.ts", "export const a = 1;");
    env.tsconfig(
        json!({ "strictTemplates": true, "extendedDiagnostics": {} }),
        None,
        None,
    );

    let diags = env.drive_diagnostics();
    assert!(diags.is_empty());
}

#[test]
fn option_compatibility_should_not_error_if_strict_templates_is_false_when_extended_diagnostics_is_not_configured()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write("index.ts", "export const a = 1;");
    env.tsconfig(json!({ "strictTemplates": false }), None, None);

    let diags = env.drive_diagnostics();
    assert!(diags.is_empty());
}

#[test]
fn option_compatibility_should_error_if_extended_diagnostics_default_category_is_set_to_an_unknown_value()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write("index.ts", "export const a = 1;");
    env.tsconfig(
        json!({
            "strictTemplates": true,
            "extendedDiagnostics": {
                "defaultCategory": "does-not-exist"
            }
        }),
        None,
        None,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    let msg = flatten_diagnostic_message_text(&diags[0]);
    assert!(
        msg.contains(
            "Angular compiler option \"extendedDiagnostics.defaultCategory\" has an unknown diagnostic category: \"does-not-exist\"."
        )
    );
    assert!(msg.contains("Allowed diagnostic categories are:\nwarning\nerror\nsuppress"));
}

#[test]
fn option_compatibility_should_not_error_if_extended_diagnostics_default_category_is_set_to_a_known_value()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write("index.ts", "export const a = 1;");
    env.tsconfig(
        json!({
            "strictTemplates": true,
            "extendedDiagnostics": {
                "defaultCategory": "error"
            }
        }),
        None,
        None,
    );

    let diags = env.drive_diagnostics();
    assert!(diags.is_empty());
}

#[test]
fn option_compatibility_should_error_if_extended_diagnostics_checks_contains_an_unknown_check() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write("index.ts", "export const a = 1;");
    env.tsconfig(
        json!({
            "strictTemplates": true,
            "extendedDiagnostics": {
                "checks": {
                    "doesNotExist": "error"
                }
            }
        }),
        None,
        None,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        flatten_diagnostic_message_text(&diags[0]).contains(
            "Angular compiler option \"extendedDiagnostics.checks\" has an unknown check: \"doesNotExist\"."
        )
    );
}

#[test]
fn option_compatibility_should_not_error_if_extended_diagnostics_checks_contains_all_known_checks()
{
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write("index.ts", "export const a = 1;");
    env.tsconfig(
        json!({
            "strictTemplates": true,
            "extendedDiagnostics": {
                "checks": {
                    "invalidBananaInBox": "error"
                }
            }
        }),
        None,
        None,
    );

    let diags = env.drive_diagnostics();
    assert!(diags.is_empty());
}

#[test]
fn option_compatibility_should_error_if_extended_diagnostics_checks_contains_an_unknown_diagnostic_category()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write("index.ts", "export const a = 1;");
    env.tsconfig(
        json!({
            "strictTemplates": true,
            "extendedDiagnostics": {
                "checks": {
                    "invalidBananaInBox": "does-not-exist"
                }
            }
        }),
        None,
        None,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    let msg = flatten_diagnostic_message_text(&diags[0]);
    assert!(
        msg.contains(
            "Angular compiler option \"extendedDiagnostics.checks['invalidBananaInBox']\" has an unknown diagnostic category: \"does-not-exist\"."
        )
    );
    assert!(msg.contains("Allowed diagnostic categories are:\nwarning\nerror\nsuppress"));
}

#[test]
fn option_compatibility_should_not_error_if_extended_diagnostics_checks_contains_all_known_diagnostic_categories()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write("index.ts", "export const a = 1;");
    env.tsconfig(
        json!({
            "strictTemplates": true,
            "extendedDiagnostics": {
                "checks": {
                    "invalidBananaInBox": "error"
                }
            }
        }),
        None,
        None,
    );

    let diags = env.drive_diagnostics();
    assert!(diags.is_empty());
}

// ---- describe('stability') ----

fn setup_stability() -> NgtscTestEnvironment {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template: '{{expr}}'
          })
          export class TestCmp {
            expr = 'string';
          }
        ",
    );
    env
}

#[test]
fn stability_should_accept_a_program_with_a_flat_index() {
    let env = setup_stability();
    env.tsconfig(
        json!({ "strictTemplates": true, "flatModuleOutFile": "flat.js" }),
        None,
        None,
    );

    assert!(env.drive_diagnostics().is_empty());
}

#[test]
fn stability_should_not_leave_referenced_files_in_a_tagged_state() {
    let env = setup_stability();
    env.enable_multiple_compilations();

    env.drive_main();
    let sf = env
        .get_ts_program()
        .get_source_file("/test.ts")
        .expect("/test.ts in program");
    assert!(sf.referenced_files().is_empty());
}

#[test]
fn stability_should_allow_for_complete_program_reuse_during_incremental_compilations() {
    let env = setup_stability();
    env.enable_multiple_compilations();

    env.write("other.ts", "export const VERSION = 1;");

    env.drive_main();
    let _first_program = env.get_reuse_ts_program();

    env.write("other.ts", "export const VERSION = 2;");
    env.drive_main();

    let ts_prog = env.get_ts_program();
    let reuse_prog = env.get_reuse_ts_program();
    assert!(ts_prog.get_source_file("/test.ts").is_some());
    assert!(reuse_prog.get_source_file("/test.ts").is_some());
}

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

// ---- describe('unused standalone imports') ----

#[test]
fn unused_standalone_imports_should_report_when_a_directive_is_not_used_within_a_template() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "used.ts",
        r"
            import {Directive} from '@angular/core';

            @Directive({selector: '[used]'})
            export class UsedDir {}
          ",
    );

    env.write(
        "unused.ts",
        r"
            import {Directive} from '@angular/core';

            @Directive({selector: '[unused]'})
            export class UnusedDir {}
          ",
    );

    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';
          import {UsedDir} from './used';
          import {UnusedDir} from './unused';

          @Component({
            template: `
              <section>
                <div></div>
                <span used></span>
              </section>
            `,
            imports: [UsedDir, UnusedDir]
          })
          export class MyComp {}
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "UnusedDir is not used within the template of MyComp"
    );
}

#[test]
fn unused_standalone_imports_should_report_when_a_pipe_is_not_used_within_a_template() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "used.ts",
        r"
            import {Pipe} from '@angular/core';

            @Pipe({name: 'used'})
            export class UsedPipe {
              transform(value: number) {
                return value * 2;
              }
            }
          ",
    );

    env.write(
        "unused.ts",
        r"
            import {Pipe} from '@angular/core';

            @Pipe({name: 'unused'})
            export class UnusedPipe {
              transform(value: number) {
                return value * 2;
              }
            }
          ",
    );

    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';
          import {UsedPipe} from './used';
          import {UnusedPipe} from './unused';

          @Component({
            template: `
              <section>
                <div></div>
                <span [attr.id]="1 | used"></span>
              </section>
            `,
            imports: [UsedPipe, UnusedPipe]
          })
          export class MyComp {}
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "UnusedPipe is not used within the template of MyComp"
    );
}

#[test]
fn unused_standalone_imports_should_not_report_imports_only_used_inside_defer_blocks() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, Pipe} from '@angular/core';

          @Directive({selector: '[used]'})
          export class UsedDir {}

          @Pipe({name: 'used'})
          export class UsedPipe {
            transform(value: number) {
              return value * 2;
            }
          }

          @Component({
            template: `
              <section>
                @defer (on idle) {
                  <div used></div>
                  <span [attr.id]="1 | used"></span>
                }
              </section>
            `,
            imports: [UsedDir, UsedPipe]
          })
          export class MyComp {}
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn unused_standalone_imports_should_report_when_all_imports_in_an_import_array_are_not_used() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component, Directive, Pipe} from '@angular/core';

          @Directive({selector: '[unused]'})
          export class UnusedDir {}

          @Pipe({name: 'unused'})
          export class UnusedPipe {
            transform(value: number) {
              return value * 2;
            }
          }

          @Component({
            template: '',
            imports: [UnusedDir, UnusedPipe]
          })
          export class MyComp {}
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(top_level_message(&diags[0]), "All imports are unused");
}

#[test]
fn unused_standalone_imports_should_not_report_unused_imports_coming_from_modules() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "module.ts",
        r"
            import {Directive, NgModule} from '@angular/core';

            @Directive({
              selector: '[unused-from-module]',
              standalone: false,
            })
            export class UnusedDirFromModule {}

            @NgModule({
              declarations: [UnusedDirFromModule],
              exports: [UnusedDirFromModule]
            })
            export class UnusedModule {}
        ",
    );

    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';
          import {UnusedModule} from './module';

          @Component({
            template: '',
            imports: [UnusedModule]
          })
          export class MyComp {}
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn unused_standalone_imports_should_be_able_to_opt_out_for_checking_for_unused_imports_via_the_tsconfig()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({
            "strictTemplates": true,
            "extendedDiagnostics": {
                "checks": {
                    "unusedStandaloneImports": "suppress",
                },
            },
        }),
        None,
        None,
    );

    env.write(
        "test.ts",
        r"
          import {Component, Directive} from '@angular/core';

          @Directive({selector: '[unused]'})
          export class UnusedDir {}

          @Component({
            template: '',
            imports: [UnusedDir]
          })
          export class MyComp {}
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn unused_standalone_imports_should_unused_imports_from_external_modules() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "node_modules/fake-common/index.d.ts",
        r#"
          import * as i0 from '@angular/core';

          export declare class NgIf {
            static ɵdir: i0.ɵɵDirectiveDeclaration<NgIf<any, any>, "[ngIf]", never, {}, {}, never, never, true, never>;
            static ɵfac: i0.ɵɵFactoryDeclaration<NgIf<any, any>, never>;
          }

          export declare class NgFor {
            static ɵdir: i0.ɵɵDirectiveDeclaration<NgFor<any, any>, "[ngFor]", never, {}, {}, never, never, true, never>;
            static ɵfac: i0.ɵɵFactoryDeclaration<NgFor<any, any>, never>;
          }

          export class PercentPipe {
            static ɵfac: i0.ɵɵFactoryDeclaration<PercentPipe, never>;
            static ɵpipe: i0.ɵɵPipeDeclaration<PercentPipe, "percent", true>;
          }
        "#,
    );

    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';
          import {NgIf, NgFor, PercentPipe} from 'fake-common';

          @Component({
            template: `
              <section>
                <div></div>
                <span *ngIf="true"></span>
              </section>
            `,
            imports: [NgFor, NgIf, PercentPipe]
          })
          export class MyComp {}
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2);
    assert_eq!(
        top_level_message(&diags[0]),
        "NgFor is not used within the template of MyComp"
    );
    assert_eq!(
        top_level_message(&diags[1]),
        "PercentPipe is not used within the template of MyComp"
    );
}

#[test]
fn unused_standalone_imports_should_report_unused_imports_coming_from_a_nested_array_from_the_same_file()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "used.ts",
        r"
            import {Directive} from '@angular/core';

            @Directive({selector: '[used]'})
            export class UsedDir {}
          ",
    );

    env.write(
        "other-used.ts",
        r"
            import {Directive} from '@angular/core';

            @Directive({selector: '[other-used]'})
            export class OtherUsedDir {}
          ",
    );

    env.write(
        "unused.ts",
        r"
            import {Directive} from '@angular/core';

            @Directive({selector: '[unused]'})
            export class UnusedDir {}
          ",
    );

    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';
          import {UsedDir} from './used';
          import {OtherUsedDir} from './other-used';
          import {UnusedDir} from './unused';

          const COMMON = [OtherUsedDir, UnusedDir];

          @Component({
            template: `
              <section>
                <div other-used></div>
                <span used></span>
              </section>
            `,
            imports: [UsedDir, COMMON]
          })
          export class MyComp {}
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "UnusedDir is not used within the template of MyComp"
    );
}

#[test]
fn unused_standalone_imports_should_report_unused_imports_coming_from_an_array_used_as_the_imports_initializer()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "used.ts",
        r"
            import {Directive} from '@angular/core';

            @Directive({selector: '[used]'})
            export class UsedDir {}
          ",
    );

    env.write(
        "unused.ts",
        r"
            import {Directive} from '@angular/core';

            @Directive({selector: '[unused]'})
            export class UnusedDir {}
          ",
    );

    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';
          import {UsedDir} from './used';
          import {UnusedDir} from './unused';

          const IMPORTS = [UsedDir, UnusedDir];

          @Component({
            template: `
              <section>
                <div></div>
                <span used></span>
              </section>
            `,
            imports: IMPORTS
          })
          export class MyComp {}
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "UnusedDir is not used within the template of MyComp"
    );
}

#[test]
fn unused_standalone_imports_should_not_report_unused_imports_coming_from_an_array_through_a_spread_expression_from_a_different_file()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "used.ts",
        r"
            import {Directive} from '@angular/core';

            @Directive({selector: '[used]'})
            export class UsedDir {}
          ",
    );

    env.write(
        "other-used.ts",
        r"
            import {Directive} from '@angular/core';

            @Directive({selector: '[other-used]'})
            export class OtherUsedDir {}
          ",
    );

    env.write(
        "unused.ts",
        r"
            import {Directive} from '@angular/core';

            @Directive({selector: '[unused]'})
            export class UnusedDir {}
          ",
    );

    env.write(
        "common.ts",
        r"
            import {OtherUsedDir} from './other-used';
            import {UnusedDir} from './unused';

            export const COMMON = [OtherUsedDir, UnusedDir];
          ",
    );

    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';
          import {UsedDir} from './used';
          import {COMMON} from './common';

          @Component({
            template: `
              <section>
                <div other-used></div>
                <span used></span>
              </section>
            `,
            imports: [UsedDir, ...COMMON]
          })
          export class MyComp {}
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn unused_standalone_imports_should_not_report_unused_imports_coming_from_a_nested_array_from_a_different_file()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "used.ts",
        r"
            import {Directive} from '@angular/core';

            @Directive({selector: '[used]'})
            export class UsedDir {}
          ",
    );

    env.write(
        "other-used.ts",
        r"
            import {Directive} from '@angular/core';

            @Directive({selector: '[other-used]'})
            export class OtherUsedDir {}
          ",
    );

    env.write(
        "unused.ts",
        r"
            import {Directive} from '@angular/core';

            @Directive({selector: '[unused]'})
            export class UnusedDir {}
          ",
    );

    env.write(
        "common.ts",
        r"
            import {OtherUsedDir} from './other-used';
            import {UnusedDir} from './unused';

            export const COMMON = [OtherUsedDir, UnusedDir];
          ",
    );

    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';
          import {UsedDir} from './used';
          import {COMMON} from './common';

          @Component({
            template: `
              <section>
                <div other-used></div>
                <span used></span>
              </section>
            `,
            imports: [UsedDir, COMMON]
          })
          export class MyComp {}
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn unused_standalone_imports_should_not_report_unused_imports_coming_from_an_exported_array_in_the_same_file()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "used.ts",
        r"
            import {Directive} from '@angular/core';

            @Directive({selector: '[used]'})
            export class UsedDir {}
          ",
    );

    env.write(
        "other-used.ts",
        r"
            import {Directive} from '@angular/core';

            @Directive({selector: '[other-used]'})
            export class OtherUsedDir {}
          ",
    );

    env.write(
        "unused.ts",
        r"
            import {Directive} from '@angular/core';

            @Directive({selector: '[unused]'})
            export class UnusedDir {}
          ",
    );

    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';
          import {UsedDir} from './used';
          import {OtherUsedDir} from './other-used';
          import {UnusedDir} from './unused';

          export const COMMON = [OtherUsedDir, UnusedDir];

          @Component({
            template: `
              <section>
                <div other-used></div>
                <span used></span>
              </section>
            `,
            imports: [UsedDir, COMMON]
          })
          export class MyComp {}
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn unused_standalone_imports_should_not_report_unused_directives_on_ng_template_nested_in_an_svg_element()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';
          import {CommonModule} from '@angular/common';


          @Component({
            template: `
              <ng-template #foo>foo</ng-template>
              <svg>
                <ng-template [ngTemplateOutlet]="foo"></ng-template>
              </svg>
            `,
            imports: [CommonModule]
          })
          export class MyComp {}
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

// ---- describe('DOM event target type inference') ----

#[test]
fn dom_event_target_type_inference_should_infer_the_type_of_the_event_target_when_bound_on_a_void_element()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({template: '<input (input)="handleEvent($event.target)">'})
          export class TestCmp {
            handleEvent(value: string) {}
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Argument of type 'HTMLInputElement' is not assignable to parameter of type 'string'."
    );
}

#[test]
fn dom_event_target_type_inference_should_not_infer_the_type_of_the_event_target_when_bound_on_a_non_void_element()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({template: '<div (click)="handleEvent($event.target)"></div>'})
          export class TestCmp {
            handleEvent(value: string) {}
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Argument of type 'EventTarget | null' is not assignable to parameter of type 'string'."
    );
}

// ---- describe('regular expressions') ----

#[test]
fn regular_expressions_should_infer_the_type_of_a_regular_expression_literal() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
            import {Component} from '@angular/core';

            @Component({
              template: '{{acceptsNumber(/123/)}}',
            })
            class TestCmp {
              acceptsNumber(value: number) {}
            }
          ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Argument of type 'RegExp' is not assignable to parameter of type 'number'."
    );
}

#[test]
fn regular_expressions_should_infer_the_type_of_methods_on_a_regular_expression_literal() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
            import {Component} from '@angular/core';

            @Component({
              template: '{{acceptsNumber(/123/.test("hello"))}}',
            })
            class TestCmp {
              acceptsNumber(value: number) {}
            }
          "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Argument of type 'boolean' is not assignable to parameter of type 'number'."
    );
}

// ---- describe('arrow functions') ----

#[test]
fn arrow_functions_should_infer_the_types_of_parameters_of_arrow_functions_passed_in_as_callbacks() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
            import {Component, signal} from '@angular/core';

            @Component({
              template: '<button (click)="sig.update(prev => acceptsString(prev))"></button>',
            })
            class TestCmp {
              sig = signal(1);
              acceptsString(value: string): number {
                return 1;
              }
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
fn arrow_functions_should_infer_the_return_type_of_arrow_functions() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
            import {Component, signal} from '@angular/core';

            @Component({
              template: `<button (click)="sig.update(() => 'hello')"></button>`,
            })
            class TestCmp {
              sig = signal(1);
            }
          "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Type 'string' is not assignable to type 'number'."
    );
}

#[test]
fn arrow_functions_should_infer_the_parameter_type_of_arrow_functions_when_they_are_called_immediately()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
            import {Component, signal} from '@angular/core';

            @Component({
              template: `{{((a) => acceptsString(a))(1)}}`,
            })
            class TestCmp {
              sig = signal(1);
              acceptsString(value: string) {}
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
fn arrow_functions_should_not_report_implicit_any_errors_on_arrow_functions_defined_in_let() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({}),
        Some(json!({
            "strict": true,
            "noImplicitAny": true,
        })),
        None,
    );

    env.write(
        "test.ts",
        r"
            import {Component} from '@angular/core';

            @Component({
              template: `
                @let arrowFn = a => a;
                {{arrowFn(1)}}
              `,
            })
            class TestCmp {}
          ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn arrow_functions_should_report_errors_that_start_at_an_arrow_function_parameter() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
            import {Component} from '@angular/core';

            @Component({
              template: '<div (click)="takes((value) => () => 1)"></div>',
            })
            class TestCmp {
              takes(fn: (x: number) => number) {}
            }
          "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, 2345);
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "value");
}

#[test]
fn arrow_functions_should_report_arrow_functions_with_more_parameters_than_the_callback_receives() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
            import {Component} from '@angular/core';

            @Component({
              template: '<button (click)="retry((attempt) => load(attempt))"></button>',
            })
            class TestCmp {
              retry(fn: () => void) {}
              load(attempt: number) {}
            }
          "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, 2345);
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "attempt");
}

#[test]
fn arrow_functions_should_map_errors_at_an_unparenthesized_parameter_in_an_interpolation() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true }),
        Some(json!({ "strict": true, "noImplicitAny": true })),
        None,
    );
    let template = "{{retry(attempt => load(attempt))}}";
    env.write("test.html", template);
    env.write(
        "test.ts",
        r"
            import {Component} from '@angular/core';

            @Component({templateUrl: './test.html'})
            class TestCmp {
              retry(fn: () => void) {}
              load(attempt: number) {}
            }
          ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, 2345);
    assert_eq!(diags[0].file.unwrap().text(), template);
    assert_eq!(
        diags[0].start,
        Some(u32::try_from(template.find("attempt").unwrap()).unwrap())
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "attempt");
}

#[test]
fn arrow_functions_should_not_report_implicit_any_errors_on_arrow_functions_without_a_contextual_type()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true }),
        Some(json!({ "strict": true, "noImplicitAny": true })),
        None,
    );
    env.write(
        "test.ts",
        r#"
            import {Component} from '@angular/core';

            @Component({
              template: '<div (click)="handler = (a, b) => a"></div>',
            })
            class TestCmp {
              handler: unknown;
            }
          "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn arrow_functions_should_not_report_errors_on_contextually_typed_arrow_function_parameters() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true }),
        Some(json!({ "strict": true, "noImplicitAny": true })),
        None,
    );
    env.write(
        "test.ts",
        r#"
            import {Component, signal} from '@angular/core';

            @Component({
              template: '<div (click)="sig.update((prev) => prev + 1)"></div>',
            })
            class TestCmp {
              sig = signal(0);
            }
          "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

// ---- describe('multiple matching components') ----

#[test]
fn multiple_matching_components_should_report_an_error_when_multiple_components_match_the_same_element()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r"
          import {Component, NgModule} from '@angular/core';

          @Component({
            selector: 'my-comp',
            template: '',
            standalone: false,
          })
          export class CompA {}

          @Component({
            selector: 'my-comp',
            template: '',
            standalone: false,
          })
          export class CompB {}

          @Component({
            selector: 'test',
            template: '<my-comp />',
            standalone: false,
          })
          export class TestCmp {}

          @NgModule({
            declarations: [TestCmp, CompA, CompB],
          })
          export class Module {}
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, ng_error_code(ErrorCode::MultipleMatchingComponents));
    assert!(
        top_level_message(&diags[0])
            .contains("Multiple components match node with tagname my-comp")
    );
}

#[test]
fn multiple_matching_components_should_report_an_error_when_multiple_components_with_attribute_selectors_match_the_same_element()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';


          @Component({
            selector: '[stroked-button]',
            template: '',
          })
          export class StrokedBtn {}

          @Component({
            selector: '[raised-button]',
            template: '',
          })
          export class RaisedBtn {}

          @Component({
            selector: 'app-root',
            template: '<button stroked-button raised-button></button>',
            imports: [StrokedBtn, RaisedBtn],
          })
          export class App {}
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, ng_error_code(ErrorCode::MultipleMatchingComponents));
    assert!(
        top_level_message(&diags[0])
            .contains("Multiple components match node with tagname button")
    );
}

#[test]
fn multiple_matching_components_should_not_report_an_error_when_a_single_component_and_directives_match()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r"
          import {Component, Directive} from '@angular/core';

          @Component({
            selector: 'my-comp',
            template: '',
          })
          export class CompA {}

          @Directive({
            selector: 'my-comp',
          })
          export class DirB {}

          @Component({
            selector: 'test',
            template: '<my-comp />',
            imports: [CompA, DirB],
          })
          export class TestCmp {}
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_report_a_diagnostic_when_binding_an_incompatible_type_to_an_input_inherited_through_an_intermediate_variable_declaration_in_d_ts()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({
            "strictTemplates": true,
        }),
        Some(json!({
            "paths": { "external": ["./dist/external"] },
        })),
        None,
    );
    env.write(
        "dist/external/index.d.ts",
        r#"
          import * as i0 from '@angular/core';

          export interface ExpectedContext {
            renderConfig: {component: unknown};
            data: string;
          }

          export declare class BaseElement {
            readonly contentInput: i0.InputSignal<ExpectedContext>;
            static ɵdir: i0.ɵɵDirectiveDeclaration<BaseElement, "[base]", never, {"contentInput": {"alias": "context", "required": true, "isSignal": true}}, {}, never, never, true, never>;
          }

          declare const baseElement: typeof BaseElement;

          export declare class ReproChildComponent extends baseElement {
            static ɵcmp: i0.ɵɵComponentDeclaration<ReproChildComponent, "repro-child", never, {}, {}, never, never, true, never>;
          }
        "#,
    );
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';
          import {ReproChildComponent} from 'external';

          export interface IncompatibleContext {
            renderConfig?: {component: unknown};
            data: string;
          }

          @Component({
            selector: 'repro-parent',
            imports: [ReproChildComponent],
            template: '<repro-child [context]="context" />',
          })
          export class ReproParentComponent {
            context: IncompatibleContext = {data: 'test'};
          }
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    let text = flatten_diagnostic_message_with(&diags[0], " ");
    assert!(text.contains("Type 'IncompatibleContext' is not assignable to type 'ExpectedContext'"));
}
