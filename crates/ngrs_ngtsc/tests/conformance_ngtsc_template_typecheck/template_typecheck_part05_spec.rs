// 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/template_typecheck_spec.ts`
// (lines 4009-4913).

use serde_json::json;

use super::test_support::{
    NgtscTestEnvironment, flatten_diagnostic_message_text, get_diagnostic_lines, top_level_message,
};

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
