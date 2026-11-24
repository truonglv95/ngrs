//! 1:1 Rust port of `_submodules/angular/packages/compiler-cli/test/ngtsc/authoring_inputs_spec.ts` (22 tests).

use serde_json::json;

use crate::test_env::{NgtscTestEnvironment, TestEnvOptions, collapse_ws, extract_message};

fn setup_env() -> NgtscTestEnvironment {
    let env = NgtscTestEnvironment::setup(TestEnvOptions::with_fake_common());
    env.tsconfig(json!({ "strictTemplates": true }));
    env
}

#[test]
fn should_handle_a_basic_primitive_valued_input() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive, input} from '@angular/core';

        @Directive()
        export class TestDir {
          data = input('test');
        }
      ",
    );
    env.drive_main();
    let js = env.get_contents("test.js");
    assert!(js.contains(r#"inputs: { data: [1, "data"] }"#), "js:\n{js}");
}

#[test]
fn should_fail_if_input_decorator_is_applied_on_signal_input_member() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive, Input, input} from '@angular/core';

        @Directive()
        export class TestDir {
          @Input() data = input('test');
        }
      ",
    );
    let diagnostics = env.drive_diagnostics();
    let msgs: Vec<&str> = diagnostics.iter().map(extract_message).collect();
    assert_eq!(msgs, vec!["Using @Input with a signal input is not allowed."]);
}

#[test]
fn should_fail_if_signal_input_is_also_declared_in_inputs_decorator_field() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive, input} from '@angular/core';

        @Directive({
          inputs: ['data'],
        })
        export class TestDir {
          data = input('test');
        }
      ",
    );
    let diagnostics = env.drive_diagnostics();
    let msgs: Vec<&str> = diagnostics.iter().map(extract_message).collect();
    assert_eq!(
        msgs,
        vec![r#"Input "data" is also declared as non-signal in @Directive."#]
    );
}

#[test]
fn should_fail_if_signal_input_declares_a_non_statically_analyzable_alias() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive, input} from '@angular/core';

        const ALIAS = 'bla';

        @Directive({
          inputs: ['data'],
        })
        export class TestDir {
          data = input('test', {alias: ALIAS});
        }
      ",
    );
    let diagnostics = env.drive_diagnostics();
    let msgs: Vec<&str> = diagnostics.iter().map(extract_message).collect();
    assert_eq!(
        msgs,
        vec!["Alias needs to be a string that is statically analyzable."]
    );
}

#[test]
fn should_fail_if_signal_input_declares_a_non_statically_analyzable_options() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive, input} from '@angular/core';

        const OPTIONS = {};

        @Directive({
          inputs: ['data'],
        })
        export class TestDir {
          data = input('test', OPTIONS);
        }
      ",
    );
    let diagnostics = env.drive_diagnostics();
    let msgs: Vec<&str> = diagnostics.iter().map(extract_message).collect();
    assert_eq!(
        msgs,
        vec!["Argument needs to be an object literal that is statically analyzable."]
    );
}

#[test]
fn should_fail_if_signal_input_is_declared_on_static_member() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive, input} from '@angular/core';

        @Directive()
        export class TestDir {
          static data = input('test');
        }
      ",
    );
    let diagnostics = env.drive_diagnostics();
    let msgs: Vec<&str> = diagnostics.iter().map(extract_message).collect();
    assert_eq!(
        msgs,
        vec![r#"Input "data" is incorrectly declared as static member of "TestDir"."#]
    );
}

#[test]
fn should_handle_an_alias_configured_primitive_valued_input() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive, input} from '@angular/core';

        @Directive()
        export class TestDir {
          data = input('test', {
            alias: 'publicName',
          });
        }
      ",
    );
    env.drive_main();
    let js = env.get_contents("test.js");
    assert!(
        js.contains(r#"inputs: { data: [1, "publicName", "data"] }"#),
        "js:\n{js}"
    );
}

#[test]
fn should_error_if_a_required_input_declares_an_initial_value() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive, input} from '@angular/core';

        @Directive()
        export class TestDir {
          data = input.required({
            initialValue: 'bla',
          });
        }
      ",
    );
    let diagnostics = env.drive_diagnostics();
    assert!(!diagnostics.is_empty(), "expected diagnostic");
    assert!(
        extract_message(&diagnostics[0]).contains("No overload matches this call."),
        "actual: {}",
        extract_message(&diagnostics[0])
    );
}

#[test]
fn should_handle_a_transform_and_required_input() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive, input} from '@angular/core';

        @Directive()
        export class TestDir {
          data = input.required({
            transform: (v: string|number) => 'works',
          });
        }
      ",
    );
    env.drive_main();
    let js = env.get_contents("test.js");
    let dts = collapse_ws(&env.get_contents("test.d.ts"));
    assert!(js.contains(r#"inputs: { data: [1, "data"] }"#), "js:\n{js}");
    assert!(
        dts.contains(r#""required": true; "isSignal": true;"#),
        "dts:\n{dts}"
    );
    assert!(
        !dts.contains("ngAcceptInputType"),
        "Expected no coercion member as input signal captures the write type of the transform:\n{dts}"
    );
}

#[test]
fn should_handle_a_non_primitive_initial_value() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive, input} from '@angular/core';

        @Directive()
        export class TestDir {
          data = input(/default pattern/);
        }
      ",
    );
    env.drive_main();
    let js = env.get_contents("test.js");
    assert!(js.contains(r#"inputs: { data: [1, "data"] }"#), "js:\n{js}");
}

#[test]
fn should_report_mixed_two_way_binding_with_a_signal_input() {
    let env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component, Directive, input, Output, EventEmitter} from '@angular/core';

        @Directive({selector: '[dir]'})
        export class TestDir {
          value = input('hello');
          @Output() valueChange = new EventEmitter<string>();
        }

        @Component({
          template: `<div dir [(value)]="value"></div>`,
          imports: [TestDir],
        })
        export class TestComp {
          value = 1;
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

mod type_checking {
    use super::*;

    #[test]
    fn should_work() {
        let env = setup_env();
        env.write(
            "test.ts",
            r#"
          import {Component, Directive, input} from '@angular/core';

          @Directive({
            selector: '[directiveName]',
          })
          export class TestDir {
            data = input(1);
          }

          @Component({
            template: `<div directiveName [data]="false"></div>`,
            imports: [TestDir],
          })
          export class TestComp {
          }
        "#,
        );

        let diagnostics = env.drive_diagnostics();
        assert_eq!(diagnostics.len(), 1, "diagnostics: {diagnostics:#?}");
        assert_eq!(
            extract_message(&diagnostics[0]),
            "Type 'boolean' is not assignable to type 'number'."
        );
    }

    #[test]
    fn should_work_with_transforms() {
        let env = setup_env();
        env.write(
            "test.ts",
            r#"
          import {Component, Directive, input} from '@angular/core';

          @Directive({
            selector: '[directiveName]',
          })
          export class TestDir {
            data = input.required({
              transform: (v: string|number) => 'works',
            });
          }

          @Component({
            template: `<div directiveName [data]="false"></div>`,
            imports: [TestDir],
          })
          export class TestComp {
          }
        "#,
        );

        let diagnostics = env.drive_diagnostics();
        assert_eq!(diagnostics.len(), 1, "diagnostics: {diagnostics:#?}");
        assert_eq!(
            extract_message(&diagnostics[0]),
            "Type 'boolean' is not assignable to type 'string | number'."
        );
    }

    #[test]
    fn should_allow_text_attributes_for_explicit_signal_inputs_with_boolean_attribute_transform() {
        let env = setup_env();
        env.write(
            "test.ts",
            r#"
          import {booleanAttribute, Component, Directive, input} from '@angular/core';

          @Directive({
            selector: '[directiveName]',
          })
          export class TestDir {
            dismissible = input<boolean>(true, {transform: booleanAttribute});
          }

          @Component({
            template: `
              <div directiveName [dismissible]="true"></div>
              <div directiveName dismissible="true"></div>
              <div directiveName dismissible></div>
            `,
            imports: [TestDir],
          })
          export class TestComp {}
        "#,
        );

        let diagnostics = env.drive_diagnostics();
        assert!(diagnostics.is_empty(), "diagnostics: {diagnostics:#?}");
    }

    #[test]
    fn should_allow_text_attributes_for_explicit_signal_inputs_with_number_attribute_transform() {
        let env = setup_env();
        env.write(
            "test.ts",
            r#"
          import {Component, Directive, input, numberAttribute} from '@angular/core';

          @Directive({
            selector: '[directiveName]',
          })
          export class TestDir {
            count = input<number>(0, {transform: numberAttribute});
          }

          @Component({
            template: `
              <div directiveName [count]="1"></div>
              <div directiveName count="1"></div>
              <div directiveName count=""></div>
            `,
            imports: [TestDir],
          })
          export class TestComp {}
        "#,
        );

        let diagnostics = env.drive_diagnostics();
        assert!(diagnostics.is_empty(), "diagnostics: {diagnostics:#?}");
    }

    #[test]
    fn should_report_unset_required_inputs() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Component, Directive, input} from '@angular/core';

          @Directive({
            selector: '[directiveName]',
          })
          export class TestDir {
            data = input.required<boolean>();
          }

          @Component({
            template: `<div directiveName></div>`,
            imports: [TestDir],
          })
          export class TestComp {
          }
        ",
        );

        let diagnostics = env.drive_diagnostics();
        assert_eq!(diagnostics.len(), 1, "diagnostics: {diagnostics:#?}");
        assert_eq!(
            extract_message(&diagnostics[0]),
            "Required input 'data' from directive TestDir must be specified."
        );
    }
}

mod diagnostics {
    use super::*;

    #[test]
    fn should_error_when_declared_using_an_es_private_field() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Directive, input} from '@angular/core';

          @Directive({
            selector: '[directiveName]',
          })
          export class TestDir {
            #data = input.required<boolean>();
          }
        ",
        );

        let diagnostics = env.drive_diagnostics();
        assert_eq!(diagnostics.len(), 1, "diagnostics: {diagnostics:#?}");
        assert!(
            extract_message(&diagnostics[0])
                .contains(r#"Cannot use "input" on a class member that is declared as ES private"#),
            "actual: {}",
            extract_message(&diagnostics[0])
        );
    }

    #[test]
    fn should_error_when_declared_using_a_private_field() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Directive, input} from '@angular/core';

          @Directive({
            selector: '[directiveName]',
          })
          export class TestDir {
            private data = input.required<boolean>();
          }
        ",
        );

        let diagnostics = env.drive_diagnostics();
        assert_eq!(diagnostics.len(), 1, "diagnostics: {diagnostics:#?}");
        assert!(
            extract_message(&diagnostics[0])
                .contains(r#"Cannot use "input" on a class member that is declared as private."#),
            "actual: {}",
            extract_message(&diagnostics[0])
        );
    }

    #[test]
    fn should_allow_declaring_using_a_protected_field() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Directive, input} from '@angular/core';

          @Directive({
            selector: '[directiveName]',
          })
          export class TestDir {
            protected data = input.required<boolean>();
          }
        ",
        );

        let diagnostics = env.drive_diagnostics();
        assert_eq!(diagnostics.len(), 0, "diagnostics: {diagnostics:#?}");
    }
}

#[test]
fn should_resolve_input_inside_an_as_expression() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive, input, Signal} from '@angular/core';

        @Directive()
        export class TestDir {
          data = input('test') as Signal<string>;
        }
      ",
    );
    env.drive_main();
    let js = env.get_contents("test.js");
    assert!(js.contains(r#"inputs: { data: [1, "data"] }"#), "js:\n{js}");
}

#[test]
fn should_resolve_input_inside_a_parenthesized_expression() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive, input, Signal} from '@angular/core';

        @Directive()
        export class TestDir {
          data = ((input('test')));
        }
      ",
    );
    env.drive_main();
    let js = env.get_contents("test.js");
    assert!(js.contains(r#"inputs: { data: [1, "data"] }"#), "js:\n{js}");
}

#[test]
fn should_capture_signal_inputs_in_the_set_class_metadata_call() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive, input} from '@angular/core';

        @Directive()
        export class TestDir {
          data = input('test');
        }
      ",
    );
    env.drive_main();
    let js = env.get_contents("test.js");
    assert!(js.contains(r#"import * as i0 from "@angular/core";"#), "js:\n{js}");
    assert!(js.contains("i0.ɵsetClassMetadata(TestDir"), "js:\n{js}");
    assert!(
        js.contains(r#"data: [{ type: i0.Input, args: [{ isSignal: true, alias: "data", required: false }]"#)
            || js.contains(r"data: [{ type: i0.Input, args: [{ isSignal: true, alias: 'data', required: false }]"),
        "js:\n{js}"
    );
}
