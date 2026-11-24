// 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/extended_template_diagnostics_spec.ts`.

use ngrs_ngtsc::diagnostics::{ErrorCode, NgDiagnosticCategory, ng_error_code};
use pretty_assertions::assert_eq;
use serde_json::json;

use super::test_support::{NgtscTestEnvironment, get_source_code_for_diagnostic};

const WARNING_COMPONENT: &str = r#"
import {Component} from '@angular/core';

@Component({
  selector: 'test-component',
  // Invalid banana in box (should be `[(foo)]="bar"`).
  template: '<div ([foo])="bar"></div>',
})
class TestComponent {
  bar = 'test';
}
"#;

fn setup_env() -> NgtscTestEnvironment {
    let env = NgtscTestEnvironment::setup();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env
}

#[test]
fn should_produce_invalid_banana_in_box_warning() {
    let env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';
        @Component({
          selector: 'test',
          template: '<div ([notARealThing])="bar"></div>',
        })
        class TestCmp {
          bar: string = "text";
        }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(diags[0].code, ng_error_code(ErrorCode::InvalidBananaInBox));
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        r#"([notARealThing])="bar""#
    );
}

#[test]
fn should_produce_invalid_banana_in_box_warning_with_external_html_file() {
    let env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';
        @Component({
          selector: 'test',
          templateUrl: './test.html',
        })
        class TestCmp {
          bar: string = "text";
        }
        "#,
    );
    env.write(
        "test.html",
        r#"
        <div ([notARealThing])="bar"></div>
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(diags[0].code, ng_error_code(ErrorCode::InvalidBananaInBox));
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        r#"([notARealThing])="bar""#
    );
}

// ============================================================================
// describe('handles diagnostic configuration')
// ============================================================================

#[test]
fn handles_diagnostic_configuration_by_enabling_extended_template_diagnostics_when_strict_templates_is_enabled()
{
    let env = setup_env();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write("test.ts", WARNING_COMPONENT);

    let diagnostics = env.drive_diagnostics_with_exit_code(0);
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(
        diagnostics[0].code,
        ng_error_code(ErrorCode::InvalidBananaInBox)
    );
    assert_eq!(diagnostics[0].category, NgDiagnosticCategory::Warning);
}

#[test]
fn handles_diagnostic_configuration_by_disabling_extended_template_diagnostics_when_strict_templates_is_disabled()
{
    let env = setup_env();
    env.tsconfig(json!({ "strictTemplates": false }), None, None);
    env.write("test.ts", WARNING_COMPONENT);

    let diagnostics = env.drive_diagnostics_with_exit_code(0);
    assert!(diagnostics.is_empty(), "Expected no diagnostics, got: {diagnostics:#?}");
}

#[test]
fn handles_diagnostic_configuration_by_emitting_unconfigured_diagnostics_as_is() {
    let env = setup_env();
    env.tsconfig(
        json!({
            "strictTemplates": true,
            "extendedDiagnostics": {}
        }),
        None,
        None,
    );
    env.write("test.ts", WARNING_COMPONENT);

    let diagnostics = env.drive_diagnostics_with_exit_code(0);
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(
        diagnostics[0].code,
        ng_error_code(ErrorCode::InvalidBananaInBox)
    );
    assert_eq!(diagnostics[0].category, NgDiagnosticCategory::Warning);
}

#[test]
fn handles_diagnostic_configuration_by_emitting_diagnostics_with_the_default_category() {
    let env = setup_env();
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
    env.write("test.ts", WARNING_COMPONENT);

    let diagnostics = env.drive_diagnostics_with_exit_code(1);
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(
        diagnostics[0].code,
        ng_error_code(ErrorCode::InvalidBananaInBox)
    );
    assert_eq!(diagnostics[0].category, NgDiagnosticCategory::Error);
}

#[test]
fn handles_diagnostic_configuration_by_emitting_diagnostics_configured_as_warning() {
    let env = setup_env();
    env.tsconfig(
        json!({
            "strictTemplates": true,
            "extendedDiagnostics": {
                "checks": {
                    "invalidBananaInBox": "warning"
                }
            }
        }),
        None,
        None,
    );
    env.write("test.ts", WARNING_COMPONENT);

    let diagnostics = env.drive_diagnostics_with_exit_code(0);
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(
        diagnostics[0].code,
        ng_error_code(ErrorCode::InvalidBananaInBox)
    );
    assert_eq!(diagnostics[0].category, NgDiagnosticCategory::Warning);
}

#[test]
fn handles_diagnostic_configuration_by_promoting_diagnostics_configured_as_error() {
    let env = setup_env();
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
    env.write("test.ts", WARNING_COMPONENT);

    let diagnostics = env.drive_diagnostics_with_exit_code(1);
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(
        diagnostics[0].code,
        ng_error_code(ErrorCode::InvalidBananaInBox)
    );
    assert_eq!(diagnostics[0].category, NgDiagnosticCategory::Error);
}

#[test]
fn handles_diagnostic_configuration_by_suppressing_diagnostics_configured_as_suppress() {
    let env = setup_env();
    env.tsconfig(
        json!({
            "strictTemplates": true,
            "extendedDiagnostics": {
                "checks": {
                    "invalidBananaInBox": "suppress"
                }
            }
        }),
        None,
        None,
    );
    env.write("test.ts", WARNING_COMPONENT);

    let diagnostics = env.drive_diagnostics_with_exit_code(0);
    assert!(diagnostics.is_empty(), "Expected suppressed diagnostics, got: {diagnostics:#?}");
}

#[test]
fn handles_diagnostic_configuration_by_throwing_an_error_when_given_a_bad_category() {
    let env = setup_env();
    env.tsconfig(
        json!({
            "strictTemplates": true,
            "extendedDiagnostics": {
                "defaultCategory": "not-a-category"
            }
        }),
        None,
        None,
    );
    env.write("test.ts", WARNING_COMPONENT);

    let diagnostics = env.drive_diagnostics_with_exit_code(1);
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(
        diagnostics[0].code,
        ng_error_code(ErrorCode::ConfigExtendedDiagnosticsUnknownCategoryLabel)
    );
    assert_eq!(diagnostics[0].category, NgDiagnosticCategory::Error);
}
