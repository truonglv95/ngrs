// 1:1 port of `@angular/compiler-cli/src/ngtsc/typecheck/extended/test/checks/uninvoked_function_in_event_binding/uninvoked_function_in_event_binding_spec.ts`.

use ngrs_ngtsc::core::NgCompilerOptions;
use ngrs_ngtsc::diagnostics::{
    ErrorCode, ExtendedTemplateDiagnosticName, NgDiagnosticCategory, ng_error_code,
};
use ngrs_ngtsc::file_system::{absolute_from, get_source_file_or_error};
use ngrs_ngtsc::typecheck::api::TemplateDiagnostic;
use ngrs_ngtsc::typecheck::extended::checks::uninvoked_function_in_event_binding::FACTORY as UNINVOKED_FUNCTION_IN_EVENT_BINDING_FACTORY;
use ngrs_ngtsc::typecheck::{ExtendedTemplateChecker, ExtendedTemplateCheckerImpl};
use pretty_assertions::assert_eq;

use crate::test_support::{
    TypeCheckingTarget, get_class, get_source_code_for_diagnostic, init_fs, setup,
};

fn setup_test_component(template: &str, class_field: &str) -> Vec<TemplateDiagnostic> {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", template)
            .with_source(format!("export class TestCmp {{ {class_field} }}")),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[UNINVOKED_FUNCTION_IN_EVENT_BINDING_FACTORY],
        &opts,
    );
    extended_template_checker.get_diagnostics_for_component(&component)
}

#[test]
fn binds_the_error_code_to_its_extended_template_diagnostic_name() {
    assert_eq!(
        UNINVOKED_FUNCTION_IN_EVENT_BINDING_FACTORY.code,
        ErrorCode::UninvokedFunctionInEventBinding
    );
    assert_eq!(
        UNINVOKED_FUNCTION_IN_EVENT_BINDING_FACTORY.name,
        ExtendedTemplateDiagnosticName::UninvokedFunctionInEventBinding
    );
}

#[test]
fn should_not_produce_a_warning_when_the_function_is_not_invoked_in_two_way_binding() {
    let diags = setup_test_component(r#"<button [(event)]="increment"></button>"#, "increment() { }");

    assert_eq!(diags.len(), 0);
}

#[test]
fn should_not_produce_a_warning_when_the_function_is_invoked() {
    let diags = setup_test_component(
        r#"
          <button (click)="increment()"></button>
          <button (click)="counter.increment()"></button>
          <button (click)="increment?.()"></button>
        "#,
        r"
        counter = { increment() { } }
        increment() { }
        ",
    );

    assert_eq!(diags.len(), 0);
}

#[test]
fn should_produce_a_diagnostic_when_an_event_listener_is_declared_as_an_arrow_function() {
    let diags = setup_test_component(r#"<button (click)="() => 123"></button>"#, "");
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::UninvokedFunctionInEventBinding)
    );
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        r#"(click)="() => 123""#
    );
    assert_eq!(
        diags[0].flatten_message(),
        "Arrow function will not be invoked in this event listener. Did you intend to call a method?"
    );
}
