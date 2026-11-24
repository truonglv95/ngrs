//! 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/boundary_spec.ts`.

use serde_json::json;

use crate::test_env::{NgtscTestEnvironment, TestEnvOptions};

fn setup() -> NgtscTestEnvironment {
    let env = NgtscTestEnvironment::setup(TestEnvOptions::with_fake_common());
    env.tsconfig(json!({ "fullTemplateTypeCheck": true, "strictTemplates": true }));
    env
}

#[test]
fn should_type_check_error_alias_as_error() {
    let env = setup();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test-cmp',
          template: `
            @boundary {
              <div>Normal</div>
            } @error (let err) {
              <div>{{ err.message }}</div>
            }
          `,
        })
        export class TestCmp {}
      ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0, "Unexpected diagnostics: {diags:#?}");
}

#[test]
fn should_error_when_accessing_non_existent_properties_on_error_alias() {
    let env = setup();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test-cmp',
          template: `
            @boundary {
              <div>Normal</div>
            } @error (let err) {
              <div>{{ err.nonExistentProperty }}</div>
            }
          `,
        })
        export class TestCmp {}
      ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert!(
        diags[0]
            .flatten_message()
            .contains("Property 'nonExistentProperty' does not exist on type 'Error'"),
        "msg: {}",
        diags[0].flatten_message()
    );
}

#[test]
fn should_narrowing_type_using_condition_when_available() {
    let env = setup();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        class CustomError extends Error {
          customField = 'test';
        }

        @Component({
          selector: 'test-cmp',
          template: `
            @boundary {
              <div>Normal</div>
            } @error (let err; when err instanceof CustomError) {
              <div>{{ err.customField }}</div>
            } @error (let err) {
              <div>Fallback</div>
            }
          `,
        })
        export class TestCmp {
          CustomError = CustomError;
        }
      ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0, "Unexpected diagnostics: {diags:#?}");
}

#[test]
fn should_report_an_error_if_there_are_multiple_unconditional_error_blocks() {
    let env = setup();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test-cmp',
          template: `
            @boundary {
              <div>Normal</div>
            } @error {
              <div>Fallback 1</div>
            } @error {
              <div>Fallback 2</div>
            }
          `,
        })
        export class TestCmp {}
      ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2, "diags: {diags:#?}");
    assert!(
        diags[0]
            .flatten_message()
            .contains("Unconditional @error block must be the last @error block in the boundary chain"),
        "msg0: {}",
        diags[0].flatten_message()
    );
    assert!(
        diags[1]
            .flatten_message()
            .contains("@boundary block can only have one unconditional @error block"),
        "msg1: {}",
        diags[1].flatten_message()
    );
}

#[test]
fn should_report_an_error_if_an_unconditional_error_block_is_not_the_last_block() {
    let env = setup();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        class CustomError extends Error {}

        @Component({
          selector: 'test-cmp',
          template: `
            @boundary {
              <div>Normal</div>
            } @error {
              <div>Fallback</div>
            } @error (let err; when err instanceof CustomError) {
              <div>Custom Error</div>
            }
          `,
        })
        export class TestCmp {
          CustomError = CustomError;
        }
      ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert!(
        diags[0]
            .flatten_message()
            .contains("Unconditional @error block must be the last @error block in the boundary chain"),
        "msg: {}",
        diags[0].flatten_message()
    );
}

#[test]
fn should_error_when_accessing_error_alias_outside_of_error_block() {
    let env = setup();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test-cmp',
          template: `
            @boundary {
              <div>Normal {{ err.message }}</div>
            } @error (let err) {
              <div>{{ err.message }}</div>
            }
          `,
        })
        export class TestCmp {}
      ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert!(
        diags[0]
            .flatten_message()
            .contains("Property 'err' does not exist on type 'TestCmp'"),
        "msg: {}",
        diags[0].flatten_message()
    );
}

#[test]
fn should_correctly_handle_nested_boundary_blocks_and_shadow_error_alias() {
    let env = setup();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        class CustomError extends Error {
          customField = 'test';
        }

        @Component({
          selector: 'test-cmp',
          template: `
            @boundary {
              @boundary {
                <div>Inner</div>
              } @error (let err; when err instanceof CustomError) {
                <div>Inner Custom: {{ err.customField }}</div>
              } @error (let err) {
                <div>Inner Fallback: {{ err.message }}</div>
              }
            } @error (let err) {
              <div>Outer Fallback: {{ err.message }}</div>
            }
          `,
        })
        export class TestCmp {
          CustomError = CustomError;
        }
      ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0, "Unexpected diagnostics: {diags:#?}");
}

#[test]
fn should_allow_multiple_error_blocks_with_different_conditions() {
    let env = setup();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        class ErrorA extends Error { type = 'a' }
        class ErrorB extends Error { type = 'b' }

        @Component({
          selector: 'test-cmp',
          template: `
            @boundary {
              <div>Normal</div>
            } @error (let err; when err instanceof ErrorA) {
              <div>A: {{ err.type }}</div>
            } @error (let err; when err instanceof ErrorB) {
              <div>B: {{ err.type }}</div>
            } @error (let err) {
              <div>Generic: {{ err.message }}</div>
            }
          `,
        })
        export class TestCmp {
          ErrorA = ErrorA;
          ErrorB = ErrorB;
        }
      ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0, "Unexpected diagnostics: {diags:#?}");
}
