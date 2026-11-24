//! 1:1 port of `@angular/compiler-cli/test/compliance/codegen/codegen_compile_spec.ts`
//! (Shard 16/17: cases 525..=559 of 561).

#![allow(clippy::needless_raw_string_hashes)]
#[path = "conformance_ngtsc_main_cli/env.rs"]
mod env;

#[path = "conformance_ngtsc_main_cli/compliance_harness.rs"]
mod compliance_harness;

use compliance_harness::{ComplianceSuiteMode, run_compliance_test_by_index};

#[test]
fn case_525_r3_view_compiler_template_should_support_ngfor_context_variables() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 525);
}

#[test]
fn case_526_r3_view_compiler_template_should_support_ngfor_context_variables_in_parent_views() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 526);
}

#[test]
fn case_527_r3_view_compiler_template_should_correctly_skip_contexts_as_needed() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 527);
}

#[test]
fn case_528_r3_view_compiler_template_should_support_ng_template() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 528);
}

#[test]
fn case_529_r3_view_compiler_template_should_support_local_refs_on_ng_template() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 529);
}

#[test]
fn case_530_r3_view_compiler_template_should_support_directive_outputs_on_ng_template() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 530);
}

#[test]
fn case_531_r3_view_compiler_template_should_allow_directive_inputs_as_an_interpolated_prop_on_ng() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 531);
}

#[test]
fn case_532_r3_view_compiler_template_should_allow_directive_inputs_as_an_interpolated_prop_on_ng() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 532);
}

#[test]
fn case_533_r3_view_compiler_template_should_create_unique_template_function_names_even_for_simila() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 533);
}

#[test]
fn case_534_r3_view_compiler_template_should_create_unique_template_function_names_for_ng_content() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 534);
}

#[test]
fn case_535_r3_view_compiler_template_should_create_unique_listener_function_names_even_for_simila() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 535);
}

#[test]
fn case_536_r3_view_compiler_template_should_support_pipes_in_template_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 536);
}

#[test]
fn case_537_r3_view_compiler_template_should_safely_nest_ternary_operations() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 537);
}

#[test]
fn case_538_r3_view_compiler_template_should_safely_nest_ternary_operations_with_legacyoptionalcha() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 538);
}

#[test]
fn case_539_r3_view_compiler_template_should_handle_shorthand_property_declarations_in_templates() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 539);
}

#[test]
fn case_540_r3_view_compiler_template_should_handle_a_bindings_on_plain_ng_template_elements() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 540);
}

#[test]
fn case_541_r3_view_compiler_template_should_allow_self_closing_custom_elements_in_templates() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 541);
}

#[test]
fn case_542_r3_view_compiler_template_should_not_confuse_self_closing_tag_for_an_end_tag() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 542);
}

#[test]
fn case_543_r3_view_compiler_template_should_handle_structural_directive_on_ng_template() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 543);
}

#[test]
fn case_544_r3_view_compiler_template_should_handle_self_closing_structural_directives() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 544);
}

#[test]
fn case_545_r3_view_compiler_template_should_handle_ngfor_context_variables_when_used_in_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 545);
}

#[test]
fn case_546_r3_view_compiler_template_should_handle_attribute_bindings_inside_an_ng_template() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 546);
}

#[test]
fn case_547_r3_view_compiler_template_should_handle_implict_contezt_in_ng_template() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 547);
}

#[test]
fn case_548_r3_view_compiler_template_should_break_large_element_creation_chains() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 548);
}

#[test]
fn case_549_service_decorator_should_compile_a_basic_service() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 549);
}

#[test]
fn case_550_service_decorator_should_compile_a_service_with_a_factory() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 550);
}

#[test]
fn case_551_service_decorator_should_compile_a_service_with_autoprovided_false() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 551);
}

#[test]
fn case_552_service_decorator_should_compile_a_service_with_autoprovided_true() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 552);
}

#[test]
fn case_553_service_decorator_should_compile_a_service_with_generic_arguments() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 553);
}

#[test]
fn case_554_signal_inputs_should_capture_signal_based_input_flag_in_directive_definition() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 554);
}

#[test]
fn case_555_signal_inputs_should_capture_signal_based_input_flag_in_component_definition() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 555);
}

#[test]
fn case_556_signal_inputs_should_not_capture_the_transform_function_in_the_compiled_js_for_signal() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 556);
}

#[test]
fn case_557_signal_inputs_should_support_complex_transform_functions_unlike_the_requirements_with() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 557);
}

#[test]
fn case_558_signal_queries_should_generate_signal_based_query_instructions_for_a_directive() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 558);
}

#[test]
fn case_559_signal_queries_should_generate_signal_based_query_instructions_for_a_component() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 559);
}
