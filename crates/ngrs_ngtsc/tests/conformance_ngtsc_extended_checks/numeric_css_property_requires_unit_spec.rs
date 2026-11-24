// 1:1 port of `@angular/compiler-cli/src/ngtsc/typecheck/extended/test/checks/numeric_css_property_requires_unit/numeric_css_property_requires_unit_spec.ts`.

use ngrs_ngtsc::core::{
    DiagnosticCategoryLabel, ExtendedDiagnosticsChecks, ExtendedDiagnosticsConfig,
    NgCompilerOptions,
};
use ngrs_ngtsc::diagnostics::{
    ErrorCode, ExtendedTemplateDiagnosticName, NgDiagnosticCategory, ng_error_code,
};
use ngrs_ngtsc::file_system::{absolute_from, get_source_file_or_error};
use ngrs_ngtsc::typecheck::api::TemplateDiagnostic;
use ngrs_ngtsc::typecheck::extended::checks::numeric_css_property_requires_unit::FACTORY as NUMERIC_CSS_PROPERTY_REQUIRES_UNIT_FACTORY;
use ngrs_ngtsc::typecheck::{
    ExtendedTemplateChecker, ExtendedTemplateCheckerImpl, format_extended_error,
};
use pretty_assertions::assert_eq;

use crate::test_support::{
    TypeCheckingTarget, get_class, get_source_code_for_diagnostic, init_fs, setup,
};

fn get_diags_with_options(template: &str, options: &NgCompilerOptions) -> Vec<TemplateDiagnostic> {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", template)
            .with_source("export class TestCmp { }"),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[NUMERIC_CSS_PROPERTY_REQUIRES_UNIT_FACTORY],
        options,
    );
    extended_template_checker.get_diagnostics_for_component(&component)
}

fn get_diags(template: &str) -> Vec<TemplateDiagnostic> {
    get_diags_with_options(template, &NgCompilerOptions::default())
}

#[test]
fn binds_the_error_code_to_its_extended_template_diagnostic_name() {
    assert_eq!(
        NUMERIC_CSS_PROPERTY_REQUIRES_UNIT_FACTORY.code,
        ErrorCode::NumericCssPropertyRequiresUnit
    );
    assert_eq!(
        NUMERIC_CSS_PROPERTY_REQUIRES_UNIT_FACTORY.name,
        ExtendedTemplateDiagnosticName::NumericCssPropertyRequiresUnit
    );
}

#[test]
fn should_produce_warning_for_numeric_width_binding() {
    let diags = get_diags(r#"<div [style.width]="500"></div>"#);
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::NumericCssPropertyRequiresUnit)
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "style.width");
    assert_eq!(
        diags[0].flatten_message(),
        format_extended_error(
            ErrorCode::NumericCssPropertyRequiresUnit,
            Some(
                "Binding a number to the CSS property 'width' will have no effect. \
                 CSS requires units for length values. \
                 For example, use [style.width.px]=\"500\" or [style.width]=\"'500px'\" instead."
            ),
        )
    );
}

#[test]
fn should_produce_warning_for_number_string_width_binding() {
    let diags = get_diags(r#"<div [style.width]="'500'"></div>"#);
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::NumericCssPropertyRequiresUnit)
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "style.width");
    let msg = diags[0].flatten_message();
    assert!(msg.contains(r#"[style.width.px]="500""#));
    assert!(msg.contains(r#"[style.width]="'500px'""#));
}

#[test]
fn should_produce_warning_for_numeric_height_binding() {
    let diags = get_diags(r#"<div [style.height]="250"></div>"#);
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::NumericCssPropertyRequiresUnit)
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "style.height");
}

#[test]
fn should_produce_warning_for_negative_numbers() {
    let diags = get_diags(r#"<div [style.margin-top]="-10"></div>"#);
    assert_eq!(diags.len(), 1);
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        "style.margin-top"
    );
    assert!(diags[0].flatten_message().contains(r#"[style.margin-top.px]="-10""#));
}

#[test]
fn should_produce_warning_for_camel_case_property_names() {
    let diags = get_diags(r#"<div [style.fontSize]="16"></div>"#);
    assert_eq!(diags.len(), 1);
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "style.fontSize");
    assert!(diags[0].flatten_message().contains(r#"[style.fontSize.px]="16""#));
}

#[test]
fn should_produce_warning_for_flex_basis() {
    let diags = get_diags(r#"<div [style.flex-basis]="100"></div>"#);
    assert_eq!(diags.len(), 1);
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        "style.flex-basis"
    );
}

#[test]
fn should_not_produce_warning_for_zero() {
    let diags = get_diags(r#"<div [style.width]="0" [style.height]="'0'"></div>"#);
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_not_produce_warning_when_resetting_a_style() {
    let diags =
        get_diags(r#"<div [style.width]="null" [style.height]="undefined" [style.margin]="''"></div>"#);
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_not_produce_warning_for_shadow_properties_that_need_more_than_one_length() {
    let diags = get_diags(r#"<div [style.box-shadow]="5" [style.text-shadow]="5"></div>"#);
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_not_produce_warning_when_using_unit_suffix() {
    let diags = get_diags(r#"<div [style.width.px]="500"></div>"#);
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_not_produce_warning_when_binding_string_value() {
    let diags = get_diags(r#"<div [style.width]="'500px'"></div>"#);
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_not_produce_warning_for_css_properties_that_do_not_require_units() {
    let diags = get_diags(
        r#"<div [style.z-index]="10" [style.opacity]="0.5" [style.grid-column-start]="2"></div>"#,
    );
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_produce_warning_for_margin_and_padding_properties() {
    let diags = get_diags(r#"<div [style.margin]="10" [style.padding-top]="20"></div>"#);
    assert_eq!(diags.len(), 2);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::NumericCssPropertyRequiresUnit)
    );
    assert_eq!(
        diags[1].code,
        ng_error_code(ErrorCode::NumericCssPropertyRequiresUnit)
    );
}

#[test]
fn should_produce_warning_for_font_size_and_border_properties() {
    let diags = get_diags(r#"<div [style.font-size]="16" [style.border-width]="2"></div>"#);
    assert_eq!(diags.len(), 2);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::NumericCssPropertyRequiresUnit)
    );
    assert_eq!(
        diags[1].code,
        ng_error_code(ErrorCode::NumericCssPropertyRequiresUnit)
    );
}

#[test]
fn should_respect_configured_category() {
    let opts = NgCompilerOptions {
        extended_diagnostics: Some(ExtendedDiagnosticsConfig {
            checks: ExtendedDiagnosticsChecks {
                numeric_css_property_requires_unit: Some(DiagnosticCategoryLabel::Error),
                ..ExtendedDiagnosticsChecks::default()
            },
            ..ExtendedDiagnosticsConfig::default()
        }),
        ..NgCompilerOptions::default()
    };
    let diags = get_diags_with_options(r#"<div [style.width]="500"></div>"#, &opts);
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Error);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::NumericCssPropertyRequiresUnit)
    );
}
