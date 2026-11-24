// 1:1 port of `@angular/compiler-cli/src/ngtsc/typecheck/extended/test/checks/skip_hydration_not_static/skip_hydration_not_static_spec.ts`.

use ngrs_ngtsc::core::NgCompilerOptions;
use ngrs_ngtsc::diagnostics::{
    ErrorCode, ExtendedTemplateDiagnosticName, NgDiagnosticCategory, ng_error_code,
};
use ngrs_ngtsc::file_system::{absolute_from, get_source_file_or_error};
use ngrs_ngtsc::typecheck::extended::checks::skip_hydration_not_static::FACTORY as SKIP_HYDRATION_NOT_STATIC_FACTORY;
use ngrs_ngtsc::typecheck::{ExtendedTemplateChecker, ExtendedTemplateCheckerImpl};
use pretty_assertions::assert_eq;

use crate::test_support::{
    TypeCheckingTarget, get_class, get_source_code_for_diagnostic, init_fs, setup,
};

#[test]
fn binds_the_error_code_to_its_extended_template_diagnostic_name() {
    assert_eq!(
        SKIP_HYDRATION_NOT_STATIC_FACTORY.code,
        ErrorCode::SkipHydrationNotStatic
    );
    assert_eq!(
        SKIP_HYDRATION_NOT_STATIC_FACTORY.name,
        ExtendedTemplateDiagnosticName::SkipHydrationNotStatic
    );
}

#[test]
fn should_produce_class_binding_warning() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", r#"<div [ngSkipHydration]="true"></div>"#)
            .with_source("export class TestCmp { }"),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[SKIP_HYDRATION_NOT_STATIC_FACTORY],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::SkipHydrationNotStatic)
    );
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        r#"[ngSkipHydration]="true""#
    );
}

#[test]
fn should_produce_an_attribute_binding_warning() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", r#"<div [ngSkipHydration]="''"></div>"#)
            .with_source("export class TestCmp { }"),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[SKIP_HYDRATION_NOT_STATIC_FACTORY],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::SkipHydrationNotStatic)
    );
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        r#"[ngSkipHydration]="''""#
    );
}

#[test]
fn should_produce_a_wrong_value_warning() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", r#"<div ngSkipHydration="XXX"></div>"#)
            .with_source("export class TestCmp { }"),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[SKIP_HYDRATION_NOT_STATIC_FACTORY],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::SkipHydrationNotStatic)
    );
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        r#"ngSkipHydration="XXX""#
    );
}

#[test]
fn should_not_produce_a_warning_when_there_is_no_value() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", "<div ngSkipHydration></div>")
            .with_source("export class TestCmp { }"),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[SKIP_HYDRATION_NOT_STATIC_FACTORY],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_not_produce_a_warning_with_a_correct_value() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", r#"<div ngSkipHydration="true"></div>"#)
            .with_source("export class TestCmp { }"),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[SKIP_HYDRATION_NOT_STATIC_FACTORY],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 0);
}
