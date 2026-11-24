// 1:1 port of `@angular/compiler-cli/src/ngtsc/typecheck/extended/test/checks/missing_ngforof_let/missing_ngforof_let_spec.ts`.

use ngrs_ngtsc::core::NgCompilerOptions;
use ngrs_ngtsc::diagnostics::{
    ErrorCode, ExtendedTemplateDiagnosticName, NgDiagnosticCategory, ng_error_code,
};
use ngrs_ngtsc::file_system::{absolute_from, get_source_file_or_error};
use ngrs_ngtsc::typecheck::extended::checks::missing_ngforof_let::FACTORY as MISSING_NGFOROF_LET;
use ngrs_ngtsc::typecheck::{ExtendedTemplateChecker, ExtendedTemplateCheckerImpl};
use pretty_assertions::assert_eq;

use crate::test_support::{
    TypeCheckingTarget, get_class, get_source_code_for_diagnostic, init_fs, setup,
};

#[test]
fn binds_the_error_code_to_its_extended_template_diagnostic_name() {
    assert_eq!(MISSING_NGFOROF_LET.code, ErrorCode::MissingNgForOfLet);
    assert_eq!(
        MISSING_NGFOROF_LET.name,
        ExtendedTemplateDiagnosticName::MissingNgForOfLet
    );
}

#[test]
fn should_produce_missing_ngforof_let_warning() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template(
                "TestCmp",
                r#"<ul><li *ngFor="thing of items">{{thing["name"]}}</li></ul>"#,
            )
            .with_source(
                "export class TestCmp { items: [] = [{'name': 'diana'}, {'name': 'prince'}] }",
            ),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[MISSING_NGFOROF_LET],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(diags[0].code, ng_error_code(ErrorCode::MissingNgForOfLet));
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), r#"ngFor="thing "#);
}

#[test]
fn should_not_produce_missing_ngforof_let_warning_if_written_correctly() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template(
                "TestCmp",
                r#"<ul><li *ngFor="let item of items">{{item["name"]}};</li></ul>"#,
            )
            .with_source(
                "export class TestCmp { items: [] = [{'name': 'diana'}, {'name': 'prince'}] }",
            ),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[MISSING_NGFOROF_LET],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_not_produce_missing_ngforof_let_warning_if_written_correctly_in_longhand() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template(
                "TestCmp",
                r#"<ng-template ngFor let-item [ngForOf]="items">{{item["name"]}}</ng-template>"#,
            )
            .with_source(
                "export class TestCmp { items: [] = [{'name': 'diana'}, {'name': 'prince'}] }",
            ),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[MISSING_NGFOROF_LET],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 0);
}
