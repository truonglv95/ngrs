//! 1:1 Rust port of `_submodules/angular/packages/compiler-cli/test/ngtsc/signal_forms_spec.ts` (30 tests).

use serde_json::json;

use crate::test_env::{NgtscTestEnvironment, TestEnvOptions, extract_message};

fn setup_env() -> NgtscTestEnvironment {
    let env = NgtscTestEnvironment::setup(TestEnvOptions::with_forms());
    env.tsconfig(json!({}));
    env
}

#[test]
fn should_check_that_the_field_is_present() {
    let env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';
          import {FormField} from '@angular/forms/signals';

          @Component({
            template: '<input [formField]="null"/>',
            imports: [FormField]
          })
          export class Comp {}
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert_eq!(
        extract_message(&diags[0]),
        "Type 'null' is not assignable to type 'Field<any, string | number>'."
    );
}

#[test]
fn should_check_that_the_field_type_is_correct() {
    let env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';
          import {FormField} from '@angular/forms/signals';

          @Component({
            template: '<input formField="staticString"/>',
            imports: [FormField]
          })
          export class Comp {}
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert_eq!(
        extract_message(&diags[0]),
        "Type 'string' is not assignable to type 'Field<any, string | number>'."
    );
}

#[test]
fn should_treat_form_field_directives_not_coming_from_the_forms_module_as_regular_directives() {
    let env = setup_env();
    env.write(
        "field.ts",
        r"
          import {Directive, input} from '@angular/core';

          @Directive({selector: '[formField]'})
          export class FormField {
            readonly formField = input.required<string>();
          }
        ",
    );

    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';
          import {FormField} from './field';

          @Component({
            template: '<input [formField]="null"/>',
            imports: [FormField]
          })
          export class Comp {}
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert_eq!(
        extract_message(&diags[0]),
        "Type 'null' is not assignable to type 'string'."
    );
}

#[test]
fn should_reject_a_numeric_field_without_null_on_a_bare_input() {
    let env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, signal} from '@angular/core';
          import {FormField, form} from '@angular/forms/signals';

          @Component({
            template: '<input [formField]="f"/>',
            imports: [FormField]
          })
          export class Comp {
            f = form(signal(0));
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert!(
        extract_message(&diags[0]).contains(
            "is not assignable to type '{ (): string; set: (v: string) => void; } | { (): number | null; set: (v: number | null) => void; }'"
        ),
        "actual: {}",
        extract_message(&diags[0])
    );
}

#[test]
fn should_allow_a_string_field_on_a_bare_input() {
    let env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, signal} from '@angular/core';
          import {FormField, form} from '@angular/forms/signals';

          @Component({
            template: '<input [formField]="f"/>',
            imports: [FormField]
          })
          export class Comp {
            f = form(signal(''));
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0, "diags: {diags:#?}");
}

#[test]
fn should_allow_a_number_or_null_field_on_a_text_input() {
    let env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, signal} from '@angular/core';
          import {FormField, form} from '@angular/forms/signals';

          @Component({
            template: '<input type="text" [formField]="f"/>',
            imports: [FormField]
          })
          export class Comp {
            f = form(signal<number | null>(42));
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0, "diags: {diags:#?}");
}

#[test]
fn should_reject_a_string_or_null_field_on_a_text_input() {
    let env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, signal} from '@angular/core';
          import {FormField, form} from '@angular/forms/signals';

          @Component({
            template: '<input type="text" [formField]="f"/>',
            imports: [FormField]
          })
          export class Comp {
            f = form(signal<string | null>(null));
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert!(
        extract_message(&diags[0]).contains(
            "is not assignable to type '{ (): string; set: (v: string) => void; } | { (): number | null; set: (v: number | null) => void; }'"
        ),
        "actual: {}",
        extract_message(&diags[0])
    );
}

#[test]
fn should_reject_a_boolean_field_on_a_text_input() {
    let env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, signal} from '@angular/core';
          import {FormField, form} from '@angular/forms/signals';

          @Component({
            template: '<input type="text" [formField]="f"/>',
            imports: [FormField]
          })
          export class Comp {
            f = form(signal(true));
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert!(
        extract_message(&diags[0]).contains(
            "is not assignable to type '{ (): string; set: (v: string) => void; } | { (): number | null; set: (v: number | null) => void; }'"
        ),
        "actual: {}",
        extract_message(&diags[0])
    );
}

#[test]
fn should_reject_a_number_field_on_a_textarea() {
    let env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, signal} from '@angular/core';
          import {FormField, form} from '@angular/forms/signals';

          @Component({
            template: '<textarea [formField]="f"></textarea>',
            imports: [FormField]
          })
          export class Comp {
            f = form(signal(0));
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert_eq!(
        extract_message(&diags[0]),
        "Type 'number' is not assignable to type 'string'."
    );
}

#[test]
fn should_infer_the_type_of_the_field_from_the_input_type() {
    let env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, signal} from '@angular/core';
          import {FormField, form} from '@angular/forms/signals';

          @Component({
            template: '<input type="date" [formField]="f"/>',
            imports: [FormField]
          })
          export class Comp {
            f = form(signal({}));
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert_eq!(
        extract_message(&diags[0]),
        "Type '{}' is not assignable to type 'string | number | Date | null'."
    );
}

#[test]
fn should_allow_min_max_bindings_on_date_inputs() {
    let env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, signal} from '@angular/core';
          import {FormField, form} from '@angular/forms/signals';

          @Component({
            template: '<input type="date" [formField]="f" min="2026-01-01" max="2026-12-31"/>',
            imports: [FormField]
          })
          export class Comp {
            f = form(signal(new Date('2026-01-15')));
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0, "diags: {diags:#?}");
}

#[test]
fn should_prohibit_min_max_bindings_on_non_date_inputs() {
    let env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, signal} from '@angular/core';
          import {FormField, form} from '@angular/forms/signals';

          @Component({
            template: '<input type="number" [formField]="f" min="1" max="10"/>',
            imports: [FormField]
          })
          export class Comp {
            f = form(signal(5));
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2, "diags: {diags:#?}");
    assert!(
        extract_message(&diags[0]).contains(
            "Setting the 'min' attribute is not allowed on nodes using the '[formField]' directive"
        ),
        "actual: {}",
        extract_message(&diags[0])
    );
    assert!(
        extract_message(&diags[1]).contains(
            "Setting the 'max' attribute is not allowed on nodes using the '[formField]' directive"
        ),
        "actual: {}",
        extract_message(&diags[1])
    );
}

#[test]
fn should_infer_the_type_of_a_custom_value_control() {
    let env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, signal, model} from '@angular/core';
          import {FormField, form, FormValueControl} from '@angular/forms/signals';

          interface User {
            firstName: string;
            lastName: string;
          }

          @Component({selector: 'user-control', template: ''})
          export class UserControl implements FormValueControl<User> {
            readonly value = model<User>({firstName: 'Frodo', lastName: 'Baggins'});
          }

          @Component({
            template: '<user-control [formField]="f"/>',
            imports: [FormField, UserControl]
          })
          export class Comp {
            f = form(signal({name: 'Bilbo'}));
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert_eq!(
        extract_message(&diags[0]),
        "Type '{ name: string; }' is missing the following properties from type 'User': firstName, lastName"
    );
}

#[test]
fn should_infer_the_type_of_a_custom_checkbox_control() {
    let env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, signal, model} from '@angular/core';
          import {FormField, form, FormCheckboxControl} from '@angular/forms/signals';

          @Component({selector: 'my-checkbox', template: ''})
          export class MyCheckbox implements FormCheckboxControl {
            readonly checked = model(false);
          }

          @Component({
            template: '<my-checkbox [formField]="f"/>',
            imports: [FormField, MyCheckbox]
          })
          export class Comp {
            f = form(signal(''));
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert_eq!(
        extract_message(&diags[0]),
        "Type 'string' is not assignable to type 'boolean'."
    );
}

#[test]
fn should_infer_the_type_of_a_generic_custom_control() {
    let env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, signal, model} from '@angular/core';
          import {FormField, form, FormValueControl} from '@angular/forms/signals';

          @Component({selector: 'custom-control', template: ''})
          export class CustomControl<T> implements FormValueControl<T> {
            readonly value = model.required<T>();
          }

          @Component({
            template: `
              <custom-control [formField]="f" #comp/>
              {{expectsString(comp.value())}}
            `,
            imports: [FormField, CustomControl]
          })
          export class Comp {
            f = form(signal(0));
            expectsString(value: string) {}
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert_eq!(
        extract_message(&diags[0]),
        "Argument of type 'number' is not assignable to parameter of type 'string'."
    );
}

#[test]
fn should_not_report_a_custom_control_that_conforms_to_form_value_control() {
    let env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, signal, model} from '@angular/core';
          import {FormField, form, FormValueControl} from '@angular/forms/signals';

          @Component({ selector: 'string-control', template: '' })
          class StringControl implements FormValueControl<string> {
            value = model('');
          }

          @Component({
            selector: 'app-root',
            imports: [FormField, StringControl],
            template: '<string-control [formField]="field" />',
          })
          class App {
            field = form(signal(''));
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0, "diags: {diags:#?}");
}

#[test]
fn should_report_unsupported_property_bindings_on_a_field() {
    let env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, signal} from '@angular/core';
          import {FormField, form} from '@angular/forms/signals';

          @Component({
            template: '<input type="number" [formField]="f" [max]="10"/>',
            imports: [FormField]
          })
          export class Comp {
            f = form(signal(0));
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert!(
        extract_message(&diags[0])
            .contains("Binding to '[max]' is not allowed on nodes using the '[formField]' directive"),
        "actual: {}",
        extract_message(&diags[0])
    );
}

#[test]
fn should_report_unsupported_attribute_bindings_on_a_field() {
    let env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, signal} from '@angular/core';
          import {FormField, form} from '@angular/forms/signals';

          @Component({
            template: '<input [formField]="f" [attr.maxlength]="maxLength"/>',
            imports: [FormField]
          })
          export class Comp {
            f = form(signal(''));
            maxLength = 10;
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert!(
        extract_message(&diags[0]).contains(
            "Binding to '[attr.maxlength]' is not allowed on nodes using the '[formField]' directive"
        ),
        "actual: {}",
        extract_message(&diags[0])
    );
}

#[test]
fn should_report_unsupported_two_way_bindings_on_a_field() {
    let env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, signal} from '@angular/core';
          import {FormField, form} from '@angular/forms/signals';

          @Component({
            template: '<input type="number" [formField]="f" [(max)]="maxLength"/>',
            imports: [FormField]
          })
          export class Comp {
            f = form(signal(''));
            maxLength = 10;
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert!(
        extract_message(&diags[0]).contains(
            "Binding to '[(max)]' is not allowed on nodes using the '[formField]' directive"
        ),
        "actual: {}",
        extract_message(&diags[0])
    );
}

#[test]
fn should_report_unsupported_property_bindings_on_a_field_with_a_custom_control() {
    let env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, signal, model, input} from '@angular/core';
          import {FormField, form, FormValueControl} from '@angular/forms/signals';

          @Component({selector: 'custom-control', template: ''})
          export class CustomControl implements FormValueControl<number> {
            readonly value = model<number>(0);
            readonly max = input<number | undefined>(1);
          }

          @Component({
            template: '<custom-control [formField]="f" [max]="2"/>',
            imports: [FormField, CustomControl]
          })
          export class Comp {
            f = form(signal(0));
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert!(
        extract_message(&diags[0])
            .contains("Binding to '[max]' is not allowed on nodes using the '[formField]' directive"),
        "actual: {}",
        extract_message(&diags[0])
    );
}

#[test]
fn should_allow_binding_to_value_on_radio_controls() {
    let env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, signal} from '@angular/core';
          import {FormField, form} from '@angular/forms/signals';

          @Component({
            template: `
              <form>
                <input type="radio" value="a" [formField]="f">
                <input type="radio" value="b" [formField]="f">
                <input type="radio" value="c" [formField]="f">
              </form>
            `,
            imports: [FormField]
          })
          export class Comp {
            f = form(signal('a'), {name: 'test'});
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0, "diags: {diags:#?}");
}

#[test]
fn should_check_that_the_radio_button_value_is_a_string() {
    let env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, signal} from '@angular/core';
          import {FormField, form} from '@angular/forms/signals';

          @Component({
            template: `
              <form>
                <input type="radio" [value]="num" [formField]="f">
              </form>
            `,
            imports: [FormField]
          })
          export class Comp {
            f = form(signal('a'), {name: 'test'});
            num = 1;
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert_eq!(
        extract_message(&diags[0]),
        "Type 'number' is not assignable to type 'string'."
    );
}

#[test]
fn should_report_unsupported_static_attributes_of_a_field() {
    let env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, signal} from '@angular/core';
          import {FormField, form} from '@angular/forms/signals';

          @Component({
            template: '<input value="Hello" [formField]="f"/>',
            imports: [FormField]
          })
          export class Comp {
            f = form(signal(''));
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert!(
        extract_message(&diags[0]).contains(
            "Setting the 'value' attribute is not allowed on nodes using the '[formField]' directive"
        ),
        "actual: {}",
        extract_message(&diags[0])
    );
}

#[test]
fn should_check_that_a_custom_value_control_conforms_to_form_value_control() {
    let env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, signal, model, input} from '@angular/core';
          import {FormField, form} from '@angular/forms/signals';

          @Component({selector: 'user-control', template: ''})
          export class UserControl {
            readonly value = model<number>(0);
            required = input<number>(0);
          }

          @Component({
            template: '<user-control [formField]="f"/>',
            imports: [FormField, UserControl]
          })
          export class Comp {
            f = form(signal(1));
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert_eq!(
        extract_message(&diags[0]),
        "Type 'boolean' is not assignable to type 'number'."
    );
}

#[test]
fn should_check_that_a_custom_checkbox_control_conforms_to_form_checkbox_control() {
    let env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, signal, model, input} from '@angular/core';
          import {FormField, form} from '@angular/forms/signals';

          @Component({selector: 'user-control', template: ''})
          export class UserControl {
            readonly checked = model<boolean>(false);
            required = input<number>(0);
          }

          @Component({
            template: '<user-control [formField]="f"/>',
            imports: [FormField, UserControl]
          })
          export class Comp {
            f = form(signal(true));
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert_eq!(
        extract_message(&diags[0]),
        "Type 'boolean' is not assignable to type 'number'."
    );
}

#[test]
fn should_not_report_value_as_a_missing_required_input_when_the_form_field_directive_is_present() {
    let env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, signal, model} from '@angular/core';
          import {FormField, form, FormValueControl} from '@angular/forms/signals';

          @Component({selector: 'custom-control', template: ''})
          export class CustomControl implements FormValueControl<string> {
            readonly value = model.required<string>();
          }

          @Component({
            template: '<custom-control [formField]="f"/>',
            imports: [FormField, CustomControl]
          })
          export class Comp {
            f = form(signal(''));
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0, "diags: {diags:#?}");
}

#[test]
fn should_not_report_checked_as_a_missing_required_input_when_the_form_field_directive_is_present() {
    let env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, signal, model} from '@angular/core';
          import {FormField, form, FormCheckboxControl} from '@angular/forms/signals';

          @Component({selector: 'custom-control', template: ''})
          export class CustomControl implements FormCheckboxControl {
            readonly checked = model.required<boolean>();
          }

          @Component({
            template: '<custom-control [formField]="f"/>',
            imports: [FormField, CustomControl]
          })
          export class Comp {
            f = form(signal(false));
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0, "diags: {diags:#?}");
}

#[test]
fn should_not_check_field_on_native_control_that_has_a_control_value_accessor_directive() {
    let env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, signal} from '@angular/core';
          import {ControlValueAccessor} from '@angular/forms';
          import {FormField, form} from '@angular/forms/signals';

          @Directive({selector: '[customCva]'})
          export class CustomCva implements ControlValueAccessor {
            writeValue() {}
            registerOnChange() {}
            registerOnTouched() {}
          }

          @Component({
            template: '<input customCva [formField]="f"/>',
            imports: [FormField, CustomCva]
          })
          export class Comp {
            f = form(signal(0));
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0, "diags: {diags:#?}");
}

#[test]
fn should_not_check_field_on_native_control_that_has_a_directive_inheriting_from_a_control_value_accessor()
 {
    let env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, signal} from '@angular/core';
          import {ControlValueAccessor} from '@angular/forms';
          import {FormField, form} from '@angular/forms/signals';

          @Directive()
          export class Grandparent implements ControlValueAccessor {
            writeValue() {}
            registerOnChange() {}
            registerOnTouched() {}
          }

          @Directive()
          export class Parent extends Grandparent {}

          @Directive({selector: '[customCva]'})
          export class CustomCva extends Parent {}

          @Component({
            template: '<input customCva [formField]="f"/>',
            imports: [FormField, CustomCva]
          })
          export class Comp {
            f = form(signal(0));
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0, "diags: {diags:#?}");
}

#[test]
fn should_infer_an_input_with_a_dynamic_type_as_being_any_of_the_other_types() {
    let env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, signal} from '@angular/core';
          import {FormField, form} from '@angular/forms/signals';

          @Component({
            template: '<input [type]="type" [formField]="f"/>',
            imports: [FormField]
          })
          export class Comp {
            type = '';
            f = form(signal({test: true}));
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert_eq!(
        extract_message(&diags[0]),
        "Type '{ test: boolean; }' is not assignable to type 'string | number | boolean | Date | null'."
    );
}

#[test]
fn should_allow_string_number_and_nullable_number_fields_on_a_select() {
    for field_init in ["form(signal('a'))", "form(signal(1))", "form(signal<number | null>(null))"]
    {
        let env = setup_env();
        env.write(
            "test.ts",
            &format!(
                r#"
                  import {{Component, signal}} from '@angular/core';
                  import {{FormField, form}} from '@angular/forms/signals';

                  @Component({{
                    template: '<select [formField]="f"></select>',
                    imports: [FormField]
                  }})
                  export class Comp {{
                    f = {field_init};
                  }}
                "#
            ),
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 0, "field_init={field_init}, diags: {diags:#?}");
    }
}

#[test]
fn should_disallow_mixed_string_or_number_union_field_on_a_select() {
    let env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, signal} from '@angular/core';
          import {FormField, form} from '@angular/forms/signals';

          @Component({
            template: '<select [formField]="f"></select>',
            imports: [FormField]
          })
          export class Comp {
            f = form(signal<string | number>('a'));
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
}
