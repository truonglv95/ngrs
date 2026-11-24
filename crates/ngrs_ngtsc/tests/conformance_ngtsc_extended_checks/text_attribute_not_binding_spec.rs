// 1:1 port of `@angular/compiler-cli/src/ngtsc/typecheck/extended/test/checks/text_attribute_not_binding/text_attribute_not_binding_spec.ts`.

use ngrs_ngtsc::core::NgCompilerOptions;
use ngrs_ngtsc::diagnostics::{
    ErrorCode, ExtendedTemplateDiagnosticName, NgDiagnosticCategory, ng_error_code,
};
use ngrs_ngtsc::file_system::{absolute_from, get_source_file_or_error};
use ngrs_ngtsc::typecheck::extended::checks::text_attribute_not_binding::FACTORY as TEXT_ATTRIBUTE_NOT_BINDING_FACTORY;
use ngrs_ngtsc::typecheck::{ExtendedTemplateChecker, ExtendedTemplateCheckerImpl};
use pretty_assertions::assert_eq;

use crate::test_support::{
    TypeCheckingTarget, get_class, get_source_code_for_diagnostic, init_fs, setup,
};

#[test]
fn binds_the_error_code_to_its_extended_template_diagnostic_name() {
    assert_eq!(
        TEXT_ATTRIBUTE_NOT_BINDING_FACTORY.code,
        ErrorCode::TextAttributeNotBinding
    );
    assert_eq!(
        TEXT_ATTRIBUTE_NOT_BINDING_FACTORY.name,
        ExtendedTemplateDiagnosticName::TextAttributeNotBinding
    );
}

#[test]
fn should_produce_class_binding_warning() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", r#"<div class.blue="true"></div>"#)
            .with_source("export class TestCmp { }"),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[TEXT_ATTRIBUTE_NOT_BINDING_FACTORY],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::TextAttributeNotBinding)
    );
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        r#"class.blue="true""#
    );
}

#[test]
fn should_produce_an_attribute_binding_warning() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", r#"<div attr.id="bar"></div>"#)
            .with_source("export class TestCmp { }"),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[TEXT_ATTRIBUTE_NOT_BINDING_FACTORY],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::TextAttributeNotBinding)
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), r#"attr.id="bar""#);
}

#[test]
fn should_produce_a_style_binding_warning() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", r#"<div style.margin-right.px="5"></div>"#)
            .with_source("export class TestCmp { }"),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[TEXT_ATTRIBUTE_NOT_BINDING_FACTORY],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::TextAttributeNotBinding)
    );
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        r#"style.margin-right.px="5""#
    );
}

#[test]
fn should_produce_a_warning_when_there_is_no_value() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", "<div attr.readonly></div>")
            .with_source("export class TestCmp { }"),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[TEXT_ATTRIBUTE_NOT_BINDING_FACTORY],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 1);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::TextAttributeNotBinding)
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "attr.readonly");
}
