// 1:1 port of `@angular/compiler-cli/src/ngtsc/typecheck/extended/test/checks/invalid_banana_in_box/invalid_banana_in_box_spec.ts`.

use ngrs_ngtsc::core::{
    DiagnosticCategoryLabel, ExtendedDiagnosticsChecks, ExtendedDiagnosticsConfig,
    NgCompilerOptions,
};
use ngrs_ngtsc::diagnostics::{
    ErrorCode, ExtendedTemplateDiagnosticName, NgDiagnosticCategory, ng_error_code,
};
use ngrs_ngtsc::file_system::{absolute_from, get_source_file_or_error};
use ngrs_ngtsc::typecheck::extended::checks::invalid_banana_in_box::FACTORY as INVALID_BANANA_IN_BOX_FACTORY;
use ngrs_ngtsc::typecheck::{ExtendedTemplateChecker, ExtendedTemplateCheckerImpl};
use pretty_assertions::assert_eq;

use crate::test_support::{
    TypeCheckingTarget, get_class, get_source_code_for_diagnostic, init_fs, setup,
};

#[test]
fn binds_the_error_code_to_its_extended_template_diagnostic_name() {
    assert_eq!(
        INVALID_BANANA_IN_BOX_FACTORY.code,
        ErrorCode::InvalidBananaInBox
    );
    assert_eq!(
        INVALID_BANANA_IN_BOX_FACTORY.name,
        ExtendedTemplateDiagnosticName::InvalidBananaInBox
    );
}

#[test]
fn should_produce_invalid_banana_in_a_box_warning() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", r#"<div ([notARealThing])="var1"> </div>"#)
            .with_source(r#"export class TestCmp { var1: string = "text"; }"#),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[INVALID_BANANA_IN_BOX_FACTORY],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(diags[0].code, ng_error_code(ErrorCode::InvalidBananaInBox));
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        r#"([notARealThing])="var1""#
    );
}

#[test]
fn should_not_produce_invalid_banana_in_a_box_warning_if_written_correctly() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", r#"<div [(notARealThing)]="var1"> </div>"#)
            .with_source(r#"export class TestCmp { var1: string = "text"; }"#),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[INVALID_BANANA_IN_BOX_FACTORY],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_not_produce_invalid_banana_in_a_box_warning_with_bracket_in_the_middle_of_the_name() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", r#"<div (not[AReal]Thing)="var1"> </div>"#)
            .with_source(r#"export class TestCmp { var1: string = "text"; }"#),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[INVALID_BANANA_IN_BOX_FACTORY],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_produce_invalid_banana_in_a_box_warnings_for_ngif_and_ng_template() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template(
                "TestCmp",
                r#"<div>
             <div *ngIf="false" ([notARealThing])="var1"> </div>
             <ng-template #elseBlock ([notARealThing2])="var1">Content to render when condition is false.</ng-template>
           </div>"#,
            )
            .with_source(
                r#"export class TestCmp {
           var1: string = "text";
         }"#,
            ),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[INVALID_BANANA_IN_BOX_FACTORY],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 2);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(diags[0].code, ng_error_code(ErrorCode::InvalidBananaInBox));
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        r#"([notARealThing])="var1""#
    );
    assert_eq!(diags[1].category, NgDiagnosticCategory::Warning);
    assert_eq!(diags[1].code, ng_error_code(ErrorCode::InvalidBananaInBox));
    assert_eq!(
        get_source_code_for_diagnostic(&diags[1]),
        r#"([notARealThing2])="var1""#
    );
}

#[test]
fn should_respect_configured_category() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", r#"<div ([notARealThing])="var1"> </div>"#)
            .with_source(r#"export class TestCmp { var1: string = "text"; }"#),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");

    let opts = NgCompilerOptions {
        extended_diagnostics: Some(ExtendedDiagnosticsConfig {
            checks: ExtendedDiagnosticsChecks {
                invalid_banana_in_box: Some(DiagnosticCategoryLabel::Error),
                ..ExtendedDiagnosticsChecks::default()
            },
            ..ExtendedDiagnosticsConfig::default()
        }),
        ..NgCompilerOptions::default()
    };
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[INVALID_BANANA_IN_BOX_FACTORY],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);

    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Error);
    assert_eq!(diags[0].code, ng_error_code(ErrorCode::InvalidBananaInBox));
}
