// 1:1 port of `@angular/compiler-cli/src/ngtsc/typecheck/extended/test/checks/unused_let_declaration/unused_let_declaration_spec.ts`.

use ngrs_ngtsc::core::NgCompilerOptions;
use ngrs_ngtsc::diagnostics::{
    ErrorCode, ExtendedTemplateDiagnosticName, NgDiagnosticCategory, ng_error_code,
};
use ngrs_ngtsc::file_system::{absolute_from, get_source_file_or_error};
use ngrs_ngtsc::typecheck::api::TemplateDiagnostic;
use ngrs_ngtsc::typecheck::extended::checks::unused_let_declaration::FACTORY as UNUSED_LET_DECLARATION_FACTORY;
use ngrs_ngtsc::typecheck::{ExtendedTemplateChecker, ExtendedTemplateCheckerImpl};
use pretty_assertions::assert_eq;

use crate::test_support::{
    TypeCheckingTarget, get_class, get_source_code_for_diagnostic, init_fs, setup,
};

fn diagnose(template: &str) -> Vec<TemplateDiagnostic> {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", template)
            .with_source(
                r"
            export class TestCmp {
              eventCallback(value: any) {}
            }
          ",
            ),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[UNUSED_LET_DECLARATION_FACTORY],
        &opts,
    );
    extended_template_checker.get_diagnostics_for_component(&component)
}

#[test]
fn binds_the_error_code_to_its_extended_template_diagnostic_name() {
    assert_eq!(
        UNUSED_LET_DECLARATION_FACTORY.code,
        ErrorCode::UnusedLetDeclaration
    );
    assert_eq!(
        UNUSED_LET_DECLARATION_FACTORY.name,
        ExtendedTemplateDiagnosticName::UnusedLetDeclaration
    );
}

#[test]
fn should_report_a_let_declaration_that_is_not_used_with_other_let_declarations() {
    let diags = diagnose(
        r"
        @let used = 1;
        @let unused = 2;
        {{used}}
      ",
    );

    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(diags[0].code, ng_error_code(ErrorCode::UnusedLetDeclaration));
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "@let unused = 2;");
}

#[test]
fn should_report_a_solo_let_declaration_that_is_not_used() {
    let diags = diagnose(
        r"
        @let foo = 1;

        @if (true) {
          @let foo = 2;
          {{foo}}
        }
      ",
    );

    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(diags[0].code, ng_error_code(ErrorCode::UnusedLetDeclaration));
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "@let foo = 1;");
}

#[test]
fn should_not_report_a_let_declaration_that_is_only_used_in_other_let_declarations() {
    let diags = diagnose(
        r"
        @let one = 1;
        @let two = 2;
        @let three = one + two;
        {{three}}
      ",
    );

    assert_eq!(diags.len(), 0);
}

#[test]
fn should_not_report_a_let_declaration_that_is_only_used_in_an_event_listener() {
    let diags = diagnose(
        r#"
        @let foo = 1;
        <button (click)="eventCallback(foo + 1)">Click me</button>
      "#,
    );

    assert_eq!(diags.len(), 0);
}

#[test]
fn should_not_report_a_let_declaration_that_is_only_used_in_a_structural_directive() {
    let diags = diagnose(
        r#"
        @let foo = null;
        <div *ngIf="foo"></div>
      "#,
    );

    assert_eq!(diags.len(), 0);
}

#[test]
fn should_not_report_a_let_declaration_that_is_only_used_in_an_icu() {
    let diags = diagnose(
        r"
        @let value = 1;
        <h1 i18n>{value, select, 1 {one} 2 {two} other {other}}</h1>
      ",
    );

    assert_eq!(diags.len(), 0);
}
