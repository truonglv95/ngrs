// 1:1 port of `@angular/compiler-cli/src/ngtsc/typecheck/extended/test/checks/defer_trigger_misconfiguration/defer_trigger_misconfiguration_spec.ts`.

use ngrs_ngtsc::core::NgCompilerOptions;
use ngrs_ngtsc::diagnostics::{
    ErrorCode, ExtendedTemplateDiagnosticName, NgDiagnosticCategory, ng_error_code,
};
use ngrs_ngtsc::file_system::{absolute_from, get_source_file_or_error};
use ngrs_ngtsc::typecheck::api::TemplateDiagnostic;
use ngrs_ngtsc::typecheck::extended::checks::defer_trigger_misconfiguration::FACTORY as DEFER_TRIGGER_MISCONFIGURATION_FACTORY;
use ngrs_ngtsc::typecheck::{ExtendedTemplateChecker, ExtendedTemplateCheckerImpl};
use pretty_assertions::assert_eq;

use crate::test_support::{TypeCheckingTarget, get_class, init_fs, setup};

fn get_diags(template: &str) -> Vec<TemplateDiagnostic> {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", template)
            .with_source("export class TestCmp { }"),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[DEFER_TRIGGER_MISCONFIGURATION_FACTORY],
        &opts,
    );
    extended_template_checker.get_diagnostics_for_component(&component)
}

#[test]
fn binds_the_error_code_to_its_extended_template_diagnostic_name() {
    assert_eq!(
        DEFER_TRIGGER_MISCONFIGURATION_FACTORY.code,
        ErrorCode::DeferTriggerMisconfiguration
    );
    assert_eq!(
        DEFER_TRIGGER_MISCONFIGURATION_FACTORY.name,
        ExtendedTemplateDiagnosticName::DeferTriggerMisconfiguration
    );
}

#[test]
fn should_emit_when_on_immediate_coexists_with_other_mains() {
    let diags =
        get_diags("@defer (on immediate; on timer(100ms) ; on viewport(ref) ) { <div></div> }");
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::DeferTriggerMisconfiguration)
    );
}

#[test]
fn should_emit_when_on_immediate_coexists_with_prefetch() {
    let diags = get_diags("@defer (on immediate;  prefetch on viewport ) { <div></div> }");
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::DeferTriggerMisconfiguration)
    );
}

#[test]
fn should_emit_when_prefetch_timer_ge_main_timer() {
    let diags = get_diags("@defer (on timer(1s); prefetch on timer(2000ms)) { <div></div> }");
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::DeferTriggerMisconfiguration)
    );
}

#[test]
fn should_emit_when_prefetch_idle_timeout_ge_main_idle_timeout() {
    let diags = get_diags("@defer (on idle(1s); prefetch on idle(2s)) { <div></div> }");
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::DeferTriggerMisconfiguration)
    );
}

#[test]
fn should_not_emit_when_prefetch_idle_timeout_lt_main_idle_timeout() {
    let diags = get_diags("@defer (on idle(2s); prefetch on idle(1s)) { <div></div> }");
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_emit_when_prefetch_idle_matches_main_idle_with_no_timeout() {
    let diags = get_diags("@defer (on idle; prefetch on idle) { <div></div> }");
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::DeferTriggerMisconfiguration)
    );
}

#[test]
fn should_not_emit_when_only_main_idle_has_timeout() {
    let diags = get_diags("@defer (on idle(1s); prefetch on idle) { <div></div> }");
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_not_emit_when_only_prefetch_idle_has_timeout() {
    let diags = get_diags("@defer (on idle; prefetch on idle(1s)) { <div></div> }");
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_emit_when_prefetch_identical_to_main_viewport_interaction_hover() {
    let diags = get_diags("@defer (on viewport(ref); prefetch on viewport(ref)) { <div></div> }");
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::DeferTriggerMisconfiguration)
    );
}

#[test]
fn should_not_emit_for_valid_prefetch_earlier_than_main() {
    let diags = get_diags("@defer (on timer(1s); prefetch on timer(500ms)) { <div></div> }");
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_not_emit_when_main_is_viewport_ref_and_prefetch_is_viewport_without_reference() {
    let diags = get_diags(
        "@defer (on viewport(ref); prefetch on viewport) { <div></div> } @placeholder { <div></div> }",
    );
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_not_emit_when_main_is_interaction_ref_a_and_prefetch_is_interaction_ref_b() {
    let diags = get_diags(
        "@defer (on interaction(refA); prefetch on interaction(refB)) { <div></div> } @placeholder { <div></div> }",
    );
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_not_emit_when_viewport_triggers_share_same_root_margin_but_use_different_trigger_references()
{
    let diags = get_diags(
        "@defer (on viewport({trigger: refA , rootMargin: '100px'}); prefetch on viewport({trigger: refB , rootMargin: '100px'})) { <div></div> } @placeholder { <div></div> }",
    );
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_emit_when_viewport_triggers_have_identical_root_margin_options() {
    let diags = get_diags(
        "@defer (on viewport({rootMargin: '100px'}); prefetch on viewport({rootMargin: '100px'})) { <div></div> } @placeholder { <div></div> }",
    );
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::DeferTriggerMisconfiguration)
    );
}

#[test]
fn should_emit_when_viewport_triggers_have_identical_empty_options() {
    let diags = get_diags(
        "@defer (on viewport({}); prefetch on viewport({})) { <div></div> } @placeholder { <div></div> }",
    );
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::DeferTriggerMisconfiguration)
    );
}

#[test]
fn should_emit_when_viewport_triggers_have_identical_no_parameters() {
    let diags = get_diags(
        "@defer (on viewport; prefetch on viewport) { <div></div> } @placeholder { <div></div> }",
    );
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::DeferTriggerMisconfiguration)
    );
}

#[test]
fn should_not_emit_when_viewport_triggers_have_different_root_margin_options() {
    let diags = get_diags(
        "@defer (on viewport({rootMargin: '100px'}); prefetch on viewport({rootMargin: '200px'})) { <div></div> } @placeholder { <div></div> }",
    );
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_not_emit_when_one_viewport_has_options_and_the_other_does_not() {
    let diags = get_diags(
        "@defer (on viewport({rootMargin: '100px'}); prefetch on viewport) { <div></div> } @placeholder { <div></div> }",
    );
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_emit_when_main_viewport_has_no_options_and_prefetch_has_empty_options() {
    let diags = get_diags(
        "@defer (on viewport; prefetch on viewport({})) { <div></div> } @placeholder { <div></div> }",
    );
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::DeferTriggerMisconfiguration)
    );
}

#[test]
fn should_emit_when_prefetch_trigger_is_configured_without_a_main_trigger() {
    let diags = get_diags("@defer (prefetch on viewport(ref)) { <div></div> }");
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::DeferTriggerMisconfiguration)
    );
}

#[test]
fn should_emit_when_prefetch_timer_is_configured_without_a_main_trigger() {
    let diags = get_diags("@defer (prefetch on timer(500ms)) { <div></div> }");
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::DeferTriggerMisconfiguration)
    );
}

#[test]
fn should_emit_when_prefetch_idle_is_configured_without_a_main_trigger() {
    let diags = get_diags("@defer (prefetch on idle(500)) { <div></div> }");
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::DeferTriggerMisconfiguration)
    );
}

#[test]
fn should_emit_when_prefetch_when_is_configured_without_a_main_trigger() {
    let diags = get_diags("@defer (prefetch when true) { <div></div> }");
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::DeferTriggerMisconfiguration)
    );
}

#[test]
fn should_emit_when_prefetch_when_matches_main_when_expression() {
    let diags = get_diags("@defer (when cond; prefetch when cond) { <div></div> }");
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::DeferTriggerMisconfiguration)
    );
}

#[test]
fn should_not_emit_when_prefetch_when_differs_from_main_when_expression() {
    let diags = get_diags("@defer (when cond; prefetch when preCond) { <div></div> }");
    assert_eq!(diags.len(), 0);
}
