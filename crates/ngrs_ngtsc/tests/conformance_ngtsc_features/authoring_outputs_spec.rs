//! 1:1 Rust port of `_submodules/angular/packages/compiler-cli/test/ngtsc/authoring_outputs_spec.ts` (14 tests).

use serde_json::json;

use crate::test_env::{NgtscTestEnvironment, TestEnvOptions, collapse_ws, extract_message};

fn setup_env() -> NgtscTestEnvironment {
    let env = NgtscTestEnvironment::setup(TestEnvOptions::with_fake_common());
    env.tsconfig(json!({ "strictTemplates": true }));
    env
}

#[test]
fn should_handle_a_basic_output() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component, output} from '@angular/core';

        @Component({selector: 'test', template: ''})
        export class TestDir {
          click = output();
        }
      ",
    );
    env.drive_main();

    let js = env.get_contents("test.js");
    let dts = collapse_ws(&env.get_contents("test.d.ts"));

    assert!(js.contains(r#"outputs: { click: "click" }"#), "js:\n{js}");
    assert!(dts.contains(r#"{ "click": "click"; "#), "dts:\n{dts}");
}

#[test]
fn should_handle_output_from_observable() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component, EventEmitter} from '@angular/core';
        import {outputFromObservable} from '@angular/core/rxjs-interop';

        @Component({selector: 'test', template: ''})
        export class TestDir {
          click = outputFromObservable(new EventEmitter<void>());
        }
      ",
    );
    env.drive_main();

    let js = env.get_contents("test.js");
    let dts = collapse_ws(&env.get_contents("test.d.ts"));

    assert!(js.contains(r#"outputs: { click: "click" }"#), "js:\n{js}");
    assert!(dts.contains(r#"{ "click": "click"; "#), "dts:\n{dts}");
}

#[test]
fn should_handle_an_aliased_output() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component, output} from '@angular/core';

        @Component({selector: 'test', template: ''})
        export class TestDir {
          click = output({alias: 'publicClick'});
        }
      ",
    );
    env.drive_main();

    let js = env.get_contents("test.js");
    let dts = collapse_ws(&env.get_contents("test.d.ts"));

    assert!(
        js.contains(r#"outputs: { click: "publicClick" }"#),
        "js:\n{js}"
    );
    assert!(dts.contains(r#"{ "click": "publicClick"; "#), "dts:\n{dts}");
}

#[test]
fn should_handle_an_aliased_output_from_observable() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component, EventEmitter} from '@angular/core';
        import {outputFromObservable} from '@angular/core/rxjs-interop';

        @Component({selector: 'test', template: ''})
        export class TestDir {
          source$ = new EventEmitter<void>();
          click = outputFromObservable(this.source$, {alias: 'publicClick'});
        }
      ",
    );
    env.drive_main();

    let js = env.get_contents("test.js");
    let dts = collapse_ws(&env.get_contents("test.d.ts"));

    assert!(
        js.contains(r#"outputs: { click: "publicClick" }"#),
        "js:\n{js}"
    );
    assert!(dts.contains(r#"{ "click": "publicClick"; "#), "dts:\n{dts}");
}

mod diagnostics {
    use super::*;

    #[test]
    fn should_fail_when_output_is_used_with_output_decorator() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Component, Output, output} from '@angular/core';

          @Component({selector: 'test', template: ''})
          export class TestDir {
            @Output() click = output({alias: 'publicClick'});
          }
        ",
        );
        let diagnostics = env.drive_diagnostics();

        assert_eq!(diagnostics.len(), 1, "diagnostics: {diagnostics:#?}");
        assert!(
            extract_message(&diagnostics[0]).contains(r#"Using "@Output" with "output()" is not allowed."#),
            "actual: {}",
            extract_message(&diagnostics[0])
        );
    }

    #[test]
    fn should_fail_when_output_from_observable_is_used_with_output_decorator() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Component, Output, EventEmitter} from '@angular/core';
          import {outputFromObservable} from '@angular/core/rxjs-interop';

          @Component({selector: 'test', template: ''})
          export class TestDir {
            @Output() click = outputFromObservable(new EventEmitter());
          }
        ",
        );
        let diagnostics = env.drive_diagnostics();

        assert_eq!(diagnostics.len(), 1, "diagnostics: {diagnostics:#?}");
        assert!(
            extract_message(&diagnostics[0]).contains(r#"Using "@Output" with "output()" is not allowed."#),
            "actual: {}",
            extract_message(&diagnostics[0])
        );
    }

    #[test]
    fn should_fail_if_used_with_output_declared_in_directive_metadata() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Directive, Output, output} from '@angular/core';

          @Directive({
            selector: 'test',
            outputs: ['click'],
          })
          export class TestDir {
            click = output({alias: 'publicClick'});
          }
        ",
        );
        let diagnostics = env.drive_diagnostics();

        assert_eq!(diagnostics.len(), 1, "diagnostics: {diagnostics:#?}");
        assert!(
            extract_message(&diagnostics[0])
                .contains(r#"Output "click" is unexpectedly declared in @Directive as well."#),
            "actual: {}",
            extract_message(&diagnostics[0])
        );
    }

    #[test]
    fn should_fail_if_used_with_output_declared_in_component_metadata() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Component, Output, output} from '@angular/core';

          @Component({
            selector: 'test',
            template: '',
            outputs: ['click'],
          })
          export class TestDir {
            click = output({alias: 'publicClick'});
          }
        ",
        );
        let diagnostics = env.drive_diagnostics();

        assert_eq!(diagnostics.len(), 1, "diagnostics: {diagnostics:#?}");
        assert!(
            extract_message(&diagnostics[0])
                .contains(r#"Output "click" is unexpectedly declared in @Component as well."#),
            "actual: {}",
            extract_message(&diagnostics[0])
        );
    }

    #[test]
    fn should_fail_if_declared_on_a_static_member() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Component, output} from '@angular/core';

          @Component({
            selector: 'test',
            template: '',
          })
          export class TestDir {
            static click = output({alias: 'publicClick'});
          }
        ",
        );
        let diagnostics = env.drive_diagnostics();

        assert_eq!(diagnostics.len(), 1, "diagnostics: {diagnostics:#?}");
        assert!(
            extract_message(&diagnostics[0])
                .contains("Output is incorrectly declared on a static class member."),
            "actual: {}",
            extract_message(&diagnostics[0])
        );
    }

    #[test]
    fn should_fail_if_required_method_is_used_even_though_not_supported_via_types() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Component, output} from '@angular/core';

          @Component({
            selector: 'test',
            template: '',
          })
          export class TestDir {
            // @ts-ignore
            click = output.required({alias: 'publicClick'});
          }
        ",
        );
        let diagnostics = env.drive_diagnostics();

        assert_eq!(diagnostics.len(), 1, "diagnostics: {diagnostics:#?}");
        assert!(
            extract_message(&diagnostics[0]).contains(r#"Output does not support ".required()"."#),
            "actual: {}",
            extract_message(&diagnostics[0])
        );
    }

    #[test]
    fn should_report_an_error_when_using_an_es_private_field() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Component, output} from '@angular/core';

          @Component({
            selector: 'test',
            template: '',
          })
          export class TestDir {
            #click = output();
          }
        ",
        );
        let diagnostics = env.drive_diagnostics();

        assert_eq!(diagnostics.len(), 1, "diagnostics: {diagnostics:#?}");
        assert!(
            extract_message(&diagnostics[0])
                .contains(r#"Cannot use "output" on a class member that is declared as ES private."#),
            "actual: {}",
            extract_message(&diagnostics[0])
        );
    }

    #[test]
    fn should_report_an_error_when_using_a_private_field() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Component, output} from '@angular/core';

          @Component({
            selector: 'test',
            template: '',
          })
          export class TestDir {
            private click = output();
          }
        ",
        );
        let diagnostics = env.drive_diagnostics();

        assert_eq!(diagnostics.len(), 1, "diagnostics: {diagnostics:#?}");
        assert!(
            extract_message(&diagnostics[0])
                .contains(r#"Cannot use "output" on a class member that is declared as private."#),
            "actual: {}",
            extract_message(&diagnostics[0])
        );
    }

    #[test]
    fn should_allow_an_output_using_a_protected_field() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Component, output} from '@angular/core';

          @Component({
            selector: 'test',
            template: '',
          })
          export class TestDir {
            protected click = output();
          }
        ",
        );
        let diagnostics = env.drive_diagnostics();
        assert_eq!(diagnostics.len(), 0, "diagnostics: {diagnostics:#?}");
    }
}

#[test]
fn should_capture_initializer_based_outputs_in_the_set_class_metadata_call() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component, output} from '@angular/core';

        @Component({selector: 'test', template: ''})
        export class TestDir {
          click = output();
        }
      ",
    );
    env.drive_main();
    let js = env.get_contents("test.js");
    assert!(js.contains(r#"import * as i0 from "@angular/core";"#), "js:\n{js}");
    assert!(js.contains("i0.ɵsetClassMetadata(TestDir"), "js:\n{js}");
    assert!(
        js.contains(r#"click: [{ type: i0.Output, args: ["click"] }]"#)
            || js.contains(r"click: [{ type: i0.Output, args: ['click'] }]"),
        "js:\n{js}"
    );
}
