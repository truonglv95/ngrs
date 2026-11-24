// 1:1 port of `@angular/compiler-cli/src/ngtsc/typecheck/extended/test/checks/missing_control_flow_directive/missing_control_flow_directive_spec.ts`.

use ngrs_ngtsc::core::NgCompilerOptions;
use ngrs_ngtsc::diagnostics::{ErrorCode, NgDiagnosticCategory, ng_error_code};
use ngrs_ngtsc::file_system::{absolute_from, get_source_file_or_error};
use ngrs_ngtsc::typecheck::extended::checks::missing_control_flow_directive::FACTORY as MISSING_CONTROL_FLOW_DIRECTIVE_CHECK;
use ngrs_ngtsc::typecheck::{ExtendedTemplateChecker, ExtendedTemplateCheckerImpl};
use pretty_assertions::assert_eq;

use crate::test_support::{
    TestDeclaration, TestDirective, TypeCheckingTarget, get_class, get_source_code_for_diagnostic,
    init_fs, setup,
};

fn assert_warns_when_not_imported(
    directive: &str,
    corresponding_directive: &str,
    built_in: &str,
    element: &str,
) {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", format!("<{element} *{directive}=\"exp\"></{element}>"))
            .with_declarations(vec![TestDeclaration::Directive(
                TestDirective::new("TestCmp", Some("[test-cmp]")).standalone(true),
            )]),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[MISSING_CONTROL_FLOW_DIRECTIVE_CHECK],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::MissingControlFlowDirective)
    );
    let msg = diags[0].flatten_message();
    assert!(msg.contains(&format!("The `*{directive}` directive was used")));
    assert!(msg.contains(&format!(
        "neither the `{corresponding_directive}` directive nor the `CommonModule` was imported. "
    )));
    assert!(msg.contains(&format!("Use Angular's built-in control flow {built_in}")));
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), directive);
}

fn assert_no_warning_in_non_standalone(directive: &str, element: &str) {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", format!("<{element} *{directive}=\"exp\"></{element}>"))
            .with_declarations(vec![TestDeclaration::Directive(
                TestDirective::new("TestCmp", Some("[test-cmp]")).standalone(false),
            )]),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[MISSING_CONTROL_FLOW_DIRECTIVE_CHECK],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 0);
}

fn assert_no_warning_when_imported(directive: &str, element: &str) {
    init_fs();
    let mut chars = directive.chars();
    let class_name = format!(
        "{}{}",
        chars.next().unwrap().to_uppercase(),
        chars.as_str()
    );
    let file_name = absolute_from("/main.ts");
    let selector = format!("[{directive}]");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", format!("<{element} *{directive}=\"exp\"></{element}>"))
            .with_source(format!("export class TestCmp {{}}\nexport class {class_name} {{}}\n"))
            .with_declarations(vec![
                TestDeclaration::Directive(TestDirective::new(&class_name, Some(&selector))),
                TestDeclaration::Directive(
                    TestDirective::new("TestCmp", Some("[test-cmp]")).standalone(true),
                ),
            ]),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[MISSING_CONTROL_FLOW_DIRECTIVE_CHECK],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 0);
}

macro_rules! control_flow_element_tests {
    ($mod_name:ident, $dir:literal, $dir_cls:literal, $builtin:literal, $el:literal) => {
        mod $mod_name {
            use super::{
                assert_no_warning_in_non_standalone, assert_no_warning_when_imported,
                assert_warns_when_not_imported,
            };

            #[test]
            fn warns_when_not_imported() {
                assert_warns_when_not_imported($dir, $dir_cls, $builtin, $el);
            }

            #[test]
            fn does_not_warn_in_non_standalone() {
                assert_no_warning_in_non_standalone($dir, $el);
            }

            #[test]
            fn does_not_warn_when_imported() {
                assert_no_warning_when_imported($dir, $el);
            }
        }
    };
}

control_flow_element_tests!(ngif_div, "ngIf", "NgIf", "@if", "div");
control_flow_element_tests!(ngif_ng_template, "ngIf", "NgIf", "@if", "ng-template");
control_flow_element_tests!(ngif_ng_container, "ngIf", "NgIf", "@if", "ng-container");
control_flow_element_tests!(ngif_ng_content, "ngIf", "NgIf", "@if", "ng-content");

control_flow_element_tests!(ngfor_div, "ngFor", "NgFor", "@for", "div");
control_flow_element_tests!(ngfor_ng_template, "ngFor", "NgFor", "@for", "ng-template");
control_flow_element_tests!(ngfor_ng_container, "ngFor", "NgFor", "@for", "ng-container");
control_flow_element_tests!(ngfor_ng_content, "ngFor", "NgFor", "@for", "ng-content");

control_flow_element_tests!(
    ngswitchcase_div,
    "ngSwitchCase",
    "NgSwitchCase",
    "@switch with @case",
    "div"
);
control_flow_element_tests!(
    ngswitchcase_ng_template,
    "ngSwitchCase",
    "NgSwitchCase",
    "@switch with @case",
    "ng-template"
);
control_flow_element_tests!(
    ngswitchcase_ng_container,
    "ngSwitchCase",
    "NgSwitchCase",
    "@switch with @case",
    "ng-container"
);
control_flow_element_tests!(
    ngswitchcase_ng_content,
    "ngSwitchCase",
    "NgSwitchCase",
    "@switch with @case",
    "ng-content"
);

control_flow_element_tests!(
    ngswitchdefault_div,
    "ngSwitchDefault",
    "NgSwitchDefault",
    "@switch with @default",
    "div"
);
control_flow_element_tests!(
    ngswitchdefault_ng_template,
    "ngSwitchDefault",
    "NgSwitchDefault",
    "@switch with @default",
    "ng-template"
);
control_flow_element_tests!(
    ngswitchdefault_ng_container,
    "ngSwitchDefault",
    "NgSwitchDefault",
    "@switch with @default",
    "ng-container"
);
control_flow_element_tests!(
    ngswitchdefault_ng_content,
    "ngSwitchDefault",
    "NgSwitchDefault",
    "@switch with @default",
    "ng-content"
);

#[test]
fn should_not_produce_a_warning_for_other_missing_structural_directives() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", r#"<div *foo="exp"></div>"#)
            .with_declarations(vec![TestDeclaration::Directive(
                TestDirective::new("TestCmp", Some("[test-cmp]")).standalone(true),
            )]),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[MISSING_CONTROL_FLOW_DIRECTIVE_CHECK],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 0);
}
