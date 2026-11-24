// 1:1 port of `@angular/compiler-cli/src/ngtsc/typecheck/extended/test/checks/suffix_not_supported/suffix_not_supported_spec.ts`.

use ngrs_ngtsc::core::NgCompilerOptions;
use ngrs_ngtsc::diagnostics::{
    ErrorCode, ExtendedTemplateDiagnosticName, NgDiagnosticCategory, ng_error_code,
};
use ngrs_ngtsc::file_system::{absolute_from, get_source_file_or_error};
use ngrs_ngtsc::typecheck::extended::checks::suffix_not_supported::FACTORY as SUFFIX_NOT_SUPPORTED_FACTORY;
use ngrs_ngtsc::typecheck::{ExtendedTemplateChecker, ExtendedTemplateCheckerImpl};
use pretty_assertions::assert_eq;

use crate::test_support::{
    TypeCheckingTarget, get_class, get_source_code_for_diagnostic, init_fs, setup,
};

#[test]
fn binds_the_error_code_to_its_extended_template_diagnostic_name() {
    assert_eq!(
        SUFFIX_NOT_SUPPORTED_FACTORY.code,
        ErrorCode::SuffixNotSupported
    );
    assert_eq!(
        SUFFIX_NOT_SUPPORTED_FACTORY.name,
        ExtendedTemplateDiagnosticName::SuffixNotSupported
    );
}

#[test]
fn should_produce_suffix_not_supported_warning() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", r#"<div [attr.width.px]="1"></div>"#)
            .with_source("export class TestCmp {}"),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[SUFFIX_NOT_SUPPORTED_FACTORY],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(diags[0].code, ng_error_code(ErrorCode::SuffixNotSupported));
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "attr.width.px");
}

#[test]
fn should_not_produce_suffix_not_supported_warning_on_a_style_binding() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", r#"<div [style.width.px]="1"></div>"#)
            .with_source("export class TestCmp {}"),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[SUFFIX_NOT_SUPPORTED_FACTORY],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_not_produce_suffix_not_supported_warning_on_an_input() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", r#"<div [myInput.px]="1"></div>"#)
            .with_source("export class TestCmp {}"),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[SUFFIX_NOT_SUPPORTED_FACTORY],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_produce_suffix_not_supported_warning_for_percent_suffix() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", r#"<div [attr.opacity.%]="50"></div>"#)
            .with_source("export class TestCmp {}"),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[SUFFIX_NOT_SUPPORTED_FACTORY],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(diags[0].code, ng_error_code(ErrorCode::SuffixNotSupported));
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "attr.opacity.%");
}

#[test]
fn should_produce_suffix_not_supported_warning_for_em_suffix() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", r#"<div [attr.font-size.em]="1.5"></div>"#)
            .with_source("export class TestCmp {}"),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[SUFFIX_NOT_SUPPORTED_FACTORY],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(diags[0].code, ng_error_code(ErrorCode::SuffixNotSupported));
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        "attr.font-size.em"
    );
}

#[test]
fn should_not_produce_warning_for_attr_binding_without_a_style_suffix() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", r#"<div [attr.data-value]="x"></div>"#)
            .with_source("export class TestCmp { x = 1; }"),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[SUFFIX_NOT_SUPPORTED_FACTORY],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 0);
}
