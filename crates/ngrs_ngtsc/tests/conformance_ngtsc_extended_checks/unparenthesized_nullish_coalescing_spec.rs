// 1:1 port of `@angular/compiler-cli/src/ngtsc/typecheck/extended/test/checks/unparenthesized_nullish_coalescing/unparenthesized_nullish_coalescing_spec.ts`.

use ngrs_ngtsc::core::{
    DiagnosticCategoryLabel, ExtendedDiagnosticsChecks, ExtendedDiagnosticsConfig,
    NgCompilerOptions,
};
use ngrs_ngtsc::diagnostics::{
    ErrorCode, ExtendedTemplateDiagnosticName, NgDiagnosticCategory, ng_error_code,
};
use ngrs_ngtsc::file_system::{absolute_from, get_source_file_or_error};
use ngrs_ngtsc::typecheck::extended::checks::unparenthesized_nullish_coalescing::FACTORY as UNPARENTHESIZED_NULLISH_COALESCING_FACTORY;
use ngrs_ngtsc::typecheck::{ExtendedTemplateChecker, ExtendedTemplateCheckerImpl};
use pretty_assertions::assert_eq;

use crate::test_support::{
    TypeCheckingTarget, get_class, get_source_code_for_diagnostic, init_fs, setup,
};

#[test]
fn binds_the_error_code_to_its_extended_template_diagnostic_name() {
    assert_eq!(
        UNPARENTHESIZED_NULLISH_COALESCING_FACTORY.code,
        ErrorCode::UnparenthesizedNullishCoalescing
    );
    assert_eq!(
        UNPARENTHESIZED_NULLISH_COALESCING_FACTORY.name,
        ExtendedTemplateDiagnosticName::UnparenthesizedNullishCoalescing
    );
}

#[test]
fn should_produce_warning_when_mixing_nullish_coalescing_with_logical_and() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", "{{ a && b ?? c }}")
            .with_source("export class TestCmp { }"),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[UNPARENTHESIZED_NULLISH_COALESCING_FACTORY],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::UnparenthesizedNullishCoalescing)
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "a && b ?? c");
}

#[test]
fn should_produce_warning_when_mixing_nullish_coalescing_with_logical_or() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", "{{ a ?? b || c }}")
            .with_source("export class TestCmp { }"),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[UNPARENTHESIZED_NULLISH_COALESCING_FACTORY],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::UnparenthesizedNullishCoalescing)
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "a ?? b || c");
}

#[test]
fn should_not_produce_warning_when_mixing_nullish_coalescing_with_logical_and_with_parens() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", "{{ a && (b ?? c) }}")
            .with_source("export class TestCmp { }"),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[UNPARENTHESIZED_NULLISH_COALESCING_FACTORY],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_not_produce_warning_when_mixing_nullish_coalescing_with_logical_or_with_parenthesis() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", "{{ a ?? (b || c) }}")
            .with_source("export class TestCmp { }"),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[UNPARENTHESIZED_NULLISH_COALESCING_FACTORY],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_respect_configured_diagnostic_category() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", "{{ a && b ?? c }}")
            .with_source("export class TestCmp { }"),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");

    let opts = NgCompilerOptions {
        extended_diagnostics: Some(ExtendedDiagnosticsConfig {
            checks: ExtendedDiagnosticsChecks {
                unparenthesized_nullish_coalescing: Some(DiagnosticCategoryLabel::Error),
                ..ExtendedDiagnosticsChecks::default()
            },
            ..ExtendedDiagnosticsConfig::default()
        }),
        ..NgCompilerOptions::default()
    };
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[UNPARENTHESIZED_NULLISH_COALESCING_FACTORY],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);

    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Error);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::UnparenthesizedNullishCoalescing)
    );
}
