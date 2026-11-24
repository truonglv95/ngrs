//! 1:1 Rust port of `_submodules/angular/packages/compiler-cli/test/ngtsc/authoring_models_spec.ts`
//! (27 active `it` tests; upstream line 596 `xit` was broken by Angular PR #54711 and disabled upstream).

use serde_json::json;

use crate::test_env::{NgtscTestEnvironment, TestEnvOptions, collapse_ws, extract_message};

fn setup_env() -> NgtscTestEnvironment {
    let env = NgtscTestEnvironment::setup(TestEnvOptions::with_fake_common());
    env.tsconfig(json!({ "strictTemplates": true }));
    env
}

#[test]
fn should_declare_an_input_output_pair_for_a_field_initialized_to_a_model() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive, model} from '@angular/core';

        @Directive()
        export class TestDir {
          value = model(1);
        }
      ",
    );
    env.drive_main();

    let js = env.get_contents("test.js");
    let dts = collapse_ws(&env.get_contents("test.d.ts"));

    assert!(js.contains(r#"inputs: { value: [1, "value"] }"#), "js:\n{js}");
    assert!(
        js.contains(r#"outputs: { value: "valueChange" }"#),
        "js:\n{js}"
    );
    assert!(
        dts.contains(
            r#"static ɵdir: i0.ɵɵDirectiveDeclaration<TestDir, never, never, { "value": { "alias": "value"; "required": false; "isSignal": true; }; }, { "value": "valueChange"; }, never, never, true, never>;"#
        ),
        "dts:\n{dts}"
    );
}

#[test]
fn should_declare_an_input_output_pair_for_a_field_initialized_to_an_aliased_model() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive, model} from '@angular/core';

        @Directive()
        export class TestDir {
          value = model(1, {alias: 'alias'});
        }
      ",
    );
    env.drive_main();

    let js = env.get_contents("test.js");
    let dts = collapse_ws(&env.get_contents("test.d.ts"));

    assert!(
        js.contains(r#"inputs: { value: [1, "alias", "value"] }"#),
        "js:\n{js}"
    );
    assert!(
        js.contains(r#"outputs: { value: "aliasChange" }"#),
        "js:\n{js}"
    );
    assert!(
        dts.contains(
            r#"static ɵdir: i0.ɵɵDirectiveDeclaration<TestDir, never, never, { "value": { "alias": "alias"; "required": false; "isSignal": true; }; }, { "value": "aliasChange"; }, never, never, true, never>;"#
        ),
        "dts:\n{dts}"
    );
}

#[test]
fn should_declare_an_input_output_pair_for_a_field_initialized_to_a_required_model() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive, model} from '@angular/core';

        @Directive()
        export class TestDir {
          value = model.required<string>();
        }
      ",
    );
    env.drive_main();

    let js = env.get_contents("test.js");
    let dts = collapse_ws(&env.get_contents("test.d.ts"));

    assert!(js.contains(r#"inputs: { value: [1, "value"] }"#), "js:\n{js}");
    assert!(
        js.contains(r#"outputs: { value: "valueChange" }"#),
        "js:\n{js}"
    );
    assert!(
        dts.contains(
            r#"static ɵdir: i0.ɵɵDirectiveDeclaration<TestDir, never, never, { "value": { "alias": "value"; "required": true; "isSignal": true; }; }, { "value": "valueChange"; }, never, never, true, never>;"#
        ),
        "dts:\n{dts}"
    );
}

#[test]
fn should_report_a_diagnostic_if_a_model_field_is_decorated_with_input() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive, Input, model} from '@angular/core';

        @Directive()
        export class TestDir {
          @Input() value = model('test');
        }
      ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert_eq!(
        extract_message(&diags[0]),
        "Using @Input with a model input is not allowed."
    );
}

#[test]
fn should_report_a_diagnostic_if_a_model_field_is_decorated_with_output() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive, Output, model} from '@angular/core';

        @Directive()
        export class TestDir {
          @Output() value = model('test');
        }
      ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert_eq!(
        extract_message(&diags[0]),
        "Using @Output with a model input is not allowed."
    );
}

#[test]
fn should_report_a_diagnostic_if_a_model_input_is_also_declared_in_the_inputs_field() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive, model} from '@angular/core';

        @Directive({
          inputs: ['value'],
        })
        export class TestDir {
          value = model('test');
        }
      ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert_eq!(
        extract_message(&diags[0]),
        r#"Input "value" is also declared as non-signal in @Directive."#
    );
}

#[test]
fn should_produce_a_diagnostic_if_the_alias_of_a_model_cannot_be_analyzed() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive, model} from '@angular/core';

        const ALIAS = 'bla';

        @Directive()
        export class TestDir {
          value = model('test', {alias: ALIAS});
        }
      ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert_eq!(
        extract_message(&diags[0]),
        "Alias needs to be a string that is statically analyzable."
    );
}

#[test]
fn should_report_a_diagnostic_if_the_options_of_a_model_signal_cannot_be_analyzed() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive, model} from '@angular/core';

        const OPTIONS = {};

        @Directive()
        export class TestDir {
          value = model('test', OPTIONS);
        }
      ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert_eq!(
        extract_message(&diags[0]),
        "Argument needs to be an object literal that is statically analyzable."
    );
}

#[test]
fn should_report_a_diagnostic_if_a_model_input_is_declared_on_a_static_member() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive, model} from '@angular/core';

        @Directive()
        export class TestDir {
          static value = model('test');
        }
      ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert_eq!(
        extract_message(&diags[0]),
        r#"Input "value" is incorrectly declared as static member of "TestDir"."#
    );
}

#[test]
fn should_report_a_diagnostic_if_a_required_model_input_declares_an_initial_value() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive, model} from '@angular/core';

        @Directive()
        export class TestDir {
          value = model.required({
            initialValue: 'bla',
          });
        }
      ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert_eq!(
        extract_message(&diags[0]),
        "Object literal may only specify known properties, and 'initialValue' does not exist in type 'ModelOptions'."
    );
}

#[test]
fn should_report_if_a_signal_getter_is_invoked_in_a_two_way_binding() {
    let env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component, Directive, model, signal} from '@angular/core';

        @Directive({
          selector: '[dir]',
        })
        export class TestDir {
          value = model(1);
        }

        @Component({
          template: `<div dir [(value)]="value()"></div>`,
          imports: [TestDir],
        })
        export class TestComp {
          value = signal(0);
        }
      "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert_eq!(
        extract_message(&diags[0]),
        "Unsupported expression in a two-way binding"
    );
}

mod type_checking {
    use super::*;

    #[test]
    fn should_check_a_primitive_value_bound_to_a_model_input() {
        let env = setup_env();
        env.write(
            "test.ts",
            r#"
          import {Component, Directive, model} from '@angular/core';

          @Directive({
            selector: '[dir]',
          })
          export class TestDir {
            value = model(1);
          }

          @Component({
            template: `<div dir [(value)]="value"></div>`,
            imports: [TestDir],
          })
          export class TestComp {
            value = false;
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
    fn should_check_a_signal_value_bound_to_a_model_input_via_a_two_way_binding() {
        let env = setup_env();
        env.write(
            "test.ts",
            r#"
          import {Component, Directive, model, signal} from '@angular/core';

          @Directive({
            selector: '[dir]',
          })
          export class TestDir {
            value = model(1);
          }

          @Component({
            template: `<div dir [(value)]="value"></div>`,
            imports: [TestDir],
          })
          export class TestComp {
            value = signal(false);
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
    fn should_check_two_way_binding_of_a_signal_to_a_decorator_based_input_output_pair() {
        let env = setup_env();
        env.write(
            "test.ts",
            r#"
          import {Component, Directive, Input, Output, signal, EventEmitter} from '@angular/core';

          @Directive({
            selector: '[dir]',
          })
          export class TestDir {
            @Input() value = 0;
            @Output() valueChange = new EventEmitter<number>();
          }

          @Component({
            template: `<div dir [(value)]="value"></div>`,
            imports: [TestDir],
          })
          export class TestComp {
            value = signal(false);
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
    fn should_not_allow_a_non_writable_signal_to_be_assigned_to_a_model() {
        let env = setup_env();
        env.write(
            "test.ts",
            r#"
          import {Component, Directive, model, input} from '@angular/core';

          @Directive({
            selector: '[dir]',
          })
          export class TestDir {
            value = model(1);
          }

          @Component({
            template: `<div dir [(value)]="value"></div>`,
            imports: [TestDir],
          })
          export class TestComp {
            value = input(0);
          }
        "#,
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert_eq!(
            extract_message(&diags[0]),
            "Type 'InputSignal<number>' is not assignable to type 'number'."
        );
    }

    #[test]
    fn should_allow_a_model_signal_to_be_bound_to_another_model_signal() {
        let env = setup_env();
        env.write(
            "test.ts",
            r#"
          import {Component, Directive, model} from '@angular/core';

          @Directive({
            selector: '[dir]',
          })
          export class TestDir {
            value = model(1);
          }

          @Component({
            template: `<div dir [(value)]="value"></div>`,
            imports: [TestDir],
          })
          export class TestComp {
            value = model(0);
          }
        "#,
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 0, "diags: {diags:#?}");
    }

    #[test]
    fn should_check_the_event_declared_by_a_model_input() {
        let env = setup_env();
        env.write(
            "test.ts",
            r#"
          import {Component, Directive, model} from '@angular/core';

          @Directive({
            selector: '[dir]',
          })
          export class TestDir {
            value = model(1);
          }

          @Component({
            template: `<div dir (valueChange)="acceptsString($event)"></div>`,
            imports: [TestDir],
          })
          export class TestComp {
            acceptsString(value: string) {}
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
    fn should_report_unset_required_model_inputs() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Component, Directive, model} from '@angular/core';

          @Directive({
            selector: '[dir]',
          })
          export class TestDir {
            value = model.required<number>();
          }

          @Component({
            template: `<div dir></div>`,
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
            "Required input 'value' from directive TestDir must be specified."
        );
    }

    #[test]
    fn should_check_generic_two_way_model_binding_with_a_primitive_value() {
        let env = setup_env();
        env.write(
            "test.ts",
            r#"
          import {Component, Directive, model} from '@angular/core';

          @Directive({
            selector: '[dir]',
          })
          export class TestDir<T extends {id: string}> {
            value = model.required<T>();
          }

          @Component({
            template: `<div dir [(value)]="value"></div>`,
            imports: [TestDir],
          })
          export class TestComp {
            value = {id: 1};
          }
        "#,
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert!(
            extract_message(&diags[0])
                .contains("Type '{ id: number; }' is not assignable to type '{ id: string; }'."),
            "actual: {}",
            extract_message(&diags[0])
        );
    }

    #[test]
    fn should_check_generic_two_way_model_binding_with_a_signal_value() {
        let env = setup_env();
        env.write(
            "test.ts",
            r#"
          import {Component, Directive, model, signal} from '@angular/core';

          @Directive({
            selector: '[dir]',
          })
          export class TestDir<T extends {id: string}> {
            value = model.required<T>();
          }

          @Component({
            template: `<div dir [(value)]="value"></div>`,
            imports: [TestDir],
          })
          export class TestComp {
            value = signal({id: 1});
          }
        "#,
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert!(
            extract_message(&diags[0])
                .contains("Type '{ id: number; }' is not assignable to type '{ id: string; }'."),
            "actual: {}",
            extract_message(&diags[0])
        );
    }

    #[test]
    fn should_report_unwrapped_signals_assigned_to_a_model_in_a_one_way_binding() {
        let env = setup_env();
        env.write(
            "test.ts",
            r#"
          import {Component, Directive, model, signal} from '@angular/core';

          @Directive({
            selector: '[dir]',
          })
          export class TestDir {
            value = model(0);
          }

          @Component({
            template: `<div dir [value]="value"></div>`,
            imports: [TestDir],
          })
          export class TestComp {
            value = signal(1);
          }
        "#,
        );

        let diagnostics = env.drive_diagnostics();
        assert_eq!(diagnostics.len(), 1, "diagnostics: {diagnostics:#?}");
        assert_eq!(
            extract_message(&diagnostics[0]),
            "Type 'WritableSignal<number>' is not assignable to type 'number'."
        );
    }
}

#[test]
fn should_allow_two_way_binding_to_a_generic_model_input() {
    let env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component, Directive, model, signal} from '@angular/core';

        @Directive({
          selector: '[dir]',
        })
        export class TestDir<T> {
          value = model.required<T>();
        }

        @Component({
          template: `<div dir [(value)]="value"></div>`,
          imports: [TestDir],
        })
        export class TestComp {
          value = signal(1);
        }
      "#,
    );

    let diags = env.drive_diagnostics();
    assert!(diags.is_empty(), "diags: {diags:#?}");
}

#[test]
fn should_widen_the_type_of_two_way_bindings_on_supported_angular_versions() {
    for version in ["17.2.0", "17.2.0-rc.0", "0.0.0-PLACEHOLDER", "18.0.0"] {
        let env = setup_env();
        env.tsconfig(json!({ "_angularCoreVersion": version, "strictTemplates": true }));
        env.write(
            "test.ts",
            r#"
          import {Component, Directive, Input, Output, EventEmitter, signal} from '@angular/core';

          @Directive({
            selector: '[dir]',
            standalone: true,
          })
          export class TestDir {
            @Input() value = 0;
            @Output() valueChange = new EventEmitter<number>();
          }

          @Component({
            standalone: true,
            template: `<div dir [(value)]="value"></div>`,
            imports: [TestDir],
          })
          export class TestComp {
            value = signal(1);
          }
        "#,
        );

        let diags = env.drive_diagnostics();
        assert!(diags.is_empty(), "On version {version}, diags: {diags:#?}");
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
          import {Directive, model} from '@angular/core';

          @Directive({
            selector: '[directiveName]',
          })
          export class TestDir {
            #data = model.required<boolean>();
          }
        ",
        );

        let diagnostics = env.drive_diagnostics();
        assert_eq!(diagnostics.len(), 1, "diagnostics: {diagnostics:#?}");
        assert!(
            extract_message(&diagnostics[0])
                .contains(r#"Cannot use "model" on a class member that is declared as ES private."#),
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
          import {Directive, model} from '@angular/core';

          @Directive({
            selector: '[directiveName]',
          })
          export class TestDir {
            private data = model.required<boolean>();
          }
        ",
        );

        let diagnostics = env.drive_diagnostics();
        assert_eq!(diagnostics.len(), 1, "diagnostics: {diagnostics:#?}");
        assert!(
            extract_message(&diagnostics[0])
                .contains(r#"Cannot use "model" on a class member that is declared as private."#),
            "actual: {}",
            extract_message(&diagnostics[0])
        );
    }

    #[test]
    fn should_allow_using_a_protected_field() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Directive, model} from '@angular/core';

          @Directive({
            selector: '[directiveName]',
          })
          export class TestDir {
            protected data = model.required<boolean>();
          }
        ",
        );

        let diagnostics = env.drive_diagnostics();
        assert_eq!(diagnostics.len(), 0, "diagnostics: {diagnostics:#?}");
    }
}

#[test]
fn should_capture_model_input_output_pair_in_the_set_class_metadata_call() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive, model} from '@angular/core';

        @Directive()
        export class TestDir {
          value = model(1);
        }
      ",
    );
    env.drive_main();

    let js = env.get_contents("test.js");
    assert!(js.contains(r#"import * as i0 from "@angular/core";"#), "js:\n{js}");
    assert!(js.contains("i0.ɵsetClassMetadata(TestDir"), "js:\n{js}");
    let normalized = js.replace('\'', "\"");
    assert!(
        normalized.contains(
            r#"value: [{ type: i0.Input, args: [{ isSignal: true, alias: "value", required: false }] }, { type: i0.Output, args: ["valueChange"] }]"#
        ),
        "js:\n{js}"
    );
}
