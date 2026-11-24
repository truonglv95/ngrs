// 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/template_typecheck_spec.ts`
// (lines 43-1113; note upstream `xit`s at lines 182 and 269 are not active in Angular).

use ngrs_ngtsc::diagnostics::{ErrorCode, ng_error_code};
use serde_json::json;

use super::test_support::{
    NgtscTestEnvironment, flatten_diagnostic_message_text, get_source_code_for_diagnostic,
    get_source_code_for_related, top_level_message,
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
