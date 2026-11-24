//! 1:1 port of `@angular/compiler-cli/test/compliance/linked/linked_compile_spec.ts (partial compilation side)`
//! (Shard 10/10: cases 540..=591 of 592).

#![allow(clippy::needless_raw_string_hashes)]
#[path = "conformance_ngtsc_main_cli/env.rs"]
mod env;

#[path = "conformance_ngtsc_main_cli/compliance_harness.rs"]
mod compliance_harness;

use compliance_harness::{ComplianceSuiteMode, run_compliance_test_by_index};

#[test]
fn case_540_r3_view_compiler_template_should_allow_self_closing_custom_elements_in_templates() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 540);
}

#[test]
fn case_541_r3_view_compiler_template_should_not_confuse_self_closing_tag_for_an_end_tag() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 541);
}

#[test]
fn case_542_r3_view_compiler_template_should_handle_structural_directive_on_ng_template() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 542);
}

#[test]
fn case_543_r3_view_compiler_template_should_handle_self_closing_structural_directives() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 543);
}

#[test]
fn case_544_r3_view_compiler_template_should_handle_ngfor_context_variables_when_used_in_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 544);
}

#[test]
fn case_545_r3_view_compiler_template_should_handle_attribute_bindings_inside_an_ng_template() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 545);
}

#[test]
fn case_546_r3_view_compiler_template_should_handle_implict_contezt_in_ng_template() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 546);
}

#[test]
fn case_547_r3_view_compiler_template_should_break_large_element_creation_chains() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 547);
}

#[test]
fn case_548_service_decorator_should_compile_a_basic_service() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 548);
}

#[test]
fn case_549_service_decorator_should_compile_a_service_with_a_factory() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 549);
}

#[test]
fn case_550_service_decorator_should_compile_a_service_with_autoprovided_false() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 550);
}

#[test]
fn case_551_service_decorator_should_compile_a_service_with_autoprovided_true() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 551);
}

#[test]
fn case_552_service_decorator_should_compile_a_service_with_generic_arguments() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 552);
}

#[test]
fn case_553_signal_inputs_should_capture_signal_based_input_flag_in_directive_definition() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 553);
}

#[test]
fn case_554_signal_inputs_should_capture_signal_based_input_flag_in_component_definition() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 554);
}

#[test]
fn case_555_signal_inputs_should_handle_a_mix_of_zone_and_signal_inputs() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 555);
}

#[test]
fn case_556_signal_inputs_should_not_capture_the_transform_function_in_the_compiled_js_for_signal() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 556);
}

#[test]
fn case_557_signal_inputs_should_support_complex_transform_functions_unlike_the_requirements_with() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 557);
}

#[test]
fn case_558_signal_queries_should_generate_signal_based_query_instructions_for_a_directive() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 558);
}

#[test]
fn case_559_signal_queries_should_generate_signal_based_query_instructions_for_a_component() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 559);
}

#[test]
fn case_560_signal_queries_should_handle_a_mix_of_decorator_based_and_signal_based_queries() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 560);
}

#[test]
fn case_561_source_mapping_external_templates_should_create_external_template_source_mapping_linke() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 561);
}

#[test]
fn case_562_source_mapping_external_templates_should_create_correct_mappings_when_templateurl_is_i() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 562);
}

#[test]
fn case_563_source_mapping_external_templates_should_handle_unusual_escaped_chars_when_source_mapp() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 563);
}

#[test]
fn case_564_source_mapping_inline_templates_should_map_simple_element_with_content_partial_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 564);
}

#[test]
fn case_565_source_mapping_inline_templates_should_map_void_element_partial_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 565);
}

#[test]
fn case_566_source_mapping_inline_templates_should_map_a_mix_of_interpolated_and_static_content_pa() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 566);
}

#[test]
fn case_567_source_mapping_inline_templates_should_map_a_complex_interpolated_expression_partial_c() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 567);
}

#[test]
fn case_568_source_mapping_inline_templates_should_map_interpolated_properties_partial_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 568);
}

#[test]
fn case_569_source_mapping_inline_templates_should_map_interpolation_with_pipe_partial_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 569);
}

#[test]
fn case_570_source_mapping_inline_templates_should_map_a_simple_input_binding_expression_partial_c() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 570);
}

#[test]
fn case_571_source_mapping_inline_templates_should_map_a_complex_input_binding_expression_partial() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 571);
}

#[test]
fn case_572_source_mapping_inline_templates_should_map_a_longhand_input_binding_expression_partial() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 572);
}

#[test]
fn case_573_source_mapping_inline_templates_should_map_a_simple_output_binding_expression_partial() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 573);
}

#[test]
fn case_574_source_mapping_inline_templates_should_map_a_complex_output_binding_expression_partial() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 574);
}

#[test]
fn case_575_source_mapping_inline_templates_should_map_a_longhand_output_binding_expression_partia() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 575);
}

#[test]
fn case_576_source_mapping_inline_templates_should_map_a_two_way_binding_expression_partial_compil() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 576);
}

#[test]
fn case_577_source_mapping_inline_templates_should_map_a_longhand_two_way_binding_expression_parti() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 577);
}

#[test]
fn case_578_source_mapping_inline_templates_should_map_a_class_input_binding_partial_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 578);
}

#[test]
fn case_579_source_mapping_inline_templates_should_map_ngif_scenario_partial_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 579);
}

#[test]
fn case_580_source_mapping_inline_templates_should_map_ng_template_ngif_scenario_partial_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 580);
}

#[test]
fn case_581_source_mapping_inline_templates_should_map_ngfor_scenario_partial_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 581);
}

#[test]
fn case_582_source_mapping_inline_templates_should_map_ng_template_ngfor_scenario_partial_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 582);
}

#[test]
fn case_583_source_mapping_inline_templates_should_map_default_and_selected_projection_partial_com() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 583);
}

#[test]
fn case_584_source_mapping_inline_templates_should_create_simple_i18n_message_source_mapping_parti() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 584);
}

#[test]
fn case_585_source_mapping_inline_templates_should_create_placeholder_i18n_message_source_mappings() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 585);
}

#[test]
fn case_586_source_mapping_inline_templates_should_handle_encoded_entities_in_i18n_message_source() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 586);
}

#[test]
fn case_587_source_mapping_inline_templates_should_correctly_handle_collapsed_whitespace_in_interp() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 587);
}

#[test]
fn case_588_source_mapping_inline_templates_should_correctly_handle_collapsed_whitespace_in_elemen() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 588);
}

#[test]
fn case_589_source_mapping_inline_templates_should_create_tag_container_placeholder_i18n_message_s() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 589);
}

#[test]
fn case_590_source_mapping_inline_templates_should_create_simple_string_inline_template_source_map() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 590);
}

#[test]
fn case_591_source_mapping_inline_templates_should_create_correct_inline_template_source_mapping_w() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 591);
}
