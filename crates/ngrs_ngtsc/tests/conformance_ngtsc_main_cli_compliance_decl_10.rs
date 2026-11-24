//! 1:1 port of `@angular/compiler-cli/test/compliance/declaration-only/declaration_only_emit_spec.ts`
//! (Shard 10/11: cases 540..=599 of 630).

#![allow(clippy::needless_raw_string_hashes)]
#[path = "conformance_ngtsc_main_cli/env.rs"]
mod env;

#[path = "conformance_ngtsc_main_cli/compliance_harness.rs"]
mod compliance_harness;

use compliance_harness::{ComplianceSuiteMode, run_compliance_test_by_index};

#[test]
fn case_540_r3_view_compiler_template_should_support_directive_outputs_on_ng_template() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 540);
}

#[test]
fn case_541_r3_view_compiler_template_should_allow_directive_inputs_as_an_interpolated_prop_on_ng() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 541);
}

#[test]
fn case_542_r3_view_compiler_template_should_allow_directive_inputs_as_an_interpolated_prop_on_ng() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 542);
}

#[test]
fn case_543_r3_view_compiler_template_should_create_unique_template_function_names_even_for_simila() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 543);
}

#[test]
fn case_544_r3_view_compiler_template_should_create_unique_template_function_names_for_ng_content() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 544);
}

#[test]
fn case_545_r3_view_compiler_template_should_create_unique_listener_function_names_even_for_simila() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 545);
}

#[test]
fn case_546_r3_view_compiler_template_should_support_pipes_in_template_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 546);
}

#[test]
fn case_547_r3_view_compiler_template_should_safely_nest_ternary_operations() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 547);
}

#[test]
fn case_548_r3_view_compiler_template_should_handle_shorthand_property_declarations_in_templates() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 548);
}

#[test]
fn case_549_r3_view_compiler_template_should_handle_a_bindings_on_plain_ng_template_elements() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 549);
}

#[test]
fn case_550_r3_view_compiler_template_should_allow_self_closing_custom_elements_in_templates() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 550);
}

#[test]
fn case_551_r3_view_compiler_template_should_not_confuse_self_closing_tag_for_an_end_tag() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 551);
}

#[test]
fn case_552_r3_view_compiler_template_should_handle_structural_directive_on_ng_template() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 552);
}

#[test]
fn case_553_r3_view_compiler_template_should_handle_self_closing_structural_directives() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 553);
}

#[test]
fn case_554_r3_view_compiler_template_should_handle_ngfor_context_variables_when_used_in_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 554);
}

#[test]
fn case_555_r3_view_compiler_template_should_handle_attribute_bindings_inside_an_ng_template() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 555);
}

#[test]
fn case_556_r3_view_compiler_template_should_handle_implict_contezt_in_ng_template() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 556);
}

#[test]
fn case_557_r3_view_compiler_template_should_break_large_element_creation_chains() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 557);
}

#[test]
fn case_558_service_decorator_should_compile_a_basic_service() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 558);
}

#[test]
fn case_559_service_decorator_should_compile_a_service_with_a_factory() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 559);
}

#[test]
fn case_560_service_decorator_should_compile_a_service_with_autoprovided_false() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 560);
}

#[test]
fn case_561_service_decorator_should_compile_a_service_with_autoprovided_true() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 561);
}

#[test]
fn case_562_service_decorator_should_compile_a_service_with_generic_arguments() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 562);
}

#[test]
fn case_563_signal_inputs_should_capture_signal_based_input_flag_in_directive_definition() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 563);
}

#[test]
fn case_564_signal_inputs_should_capture_signal_based_input_flag_in_component_definition() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 564);
}

#[test]
fn case_565_signal_inputs_should_not_capture_the_transform_function_in_the_compiled_js_for_signal() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 565);
}

#[test]
fn case_566_signal_inputs_should_support_complex_transform_functions_unlike_the_requirements_with() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 566);
}

#[test]
fn case_567_signal_queries_should_generate_signal_based_query_instructions_for_a_directive() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 567);
}

#[test]
fn case_568_signal_queries_should_generate_signal_based_query_instructions_for_a_component() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 568);
}

#[test]
fn case_569_signal_queries_should_handle_a_mix_of_decorator_based_and_signal_based_queries() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 569);
}

#[test]
fn case_570_source_mapping_external_templates_should_create_external_template_source_mapping_full() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 570);
}

#[test]
fn case_571_source_mapping_external_templates_should_create_external_template_source_mapping_linke() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 571);
}

#[test]
fn case_572_source_mapping_external_templates_should_create_correct_mappings_when_templateurl_is_i() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 572);
}

#[test]
fn case_573_source_mapping_external_templates_should_create_correct_mappings_when_templateurl_is_i() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 573);
}

#[test]
fn case_574_source_mapping_external_templates_should_handle_unusual_escaped_chars_when_source_mapp() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 574);
}

#[test]
fn case_575_source_mapping_external_templates_should_handle_unusual_escaped_chars_when_source_mapp() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 575);
}

#[test]
fn case_576_source_mapping_inline_templates_should_map_simple_element_with_content_full_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 576);
}

#[test]
fn case_577_source_mapping_inline_templates_should_map_simple_element_with_content_partial_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 577);
}

#[test]
fn case_578_source_mapping_inline_templates_should_map_void_element_full_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 578);
}

#[test]
fn case_579_source_mapping_inline_templates_should_map_void_element_partial_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 579);
}

#[test]
fn case_580_source_mapping_inline_templates_should_map_a_mix_of_interpolated_and_static_content_fu() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 580);
}

#[test]
fn case_581_source_mapping_inline_templates_should_map_a_mix_of_interpolated_and_static_content_pa() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 581);
}

#[test]
fn case_582_source_mapping_inline_templates_should_map_a_complex_interpolated_expression_full_comp() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 582);
}

#[test]
fn case_583_source_mapping_inline_templates_should_map_a_complex_interpolated_expression_partial_c() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 583);
}

#[test]
fn case_584_source_mapping_inline_templates_should_map_interpolated_properties_full_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 584);
}

#[test]
fn case_585_source_mapping_inline_templates_should_map_interpolated_properties_partial_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 585);
}

#[test]
fn case_586_source_mapping_inline_templates_should_map_interpolation_with_pipe_full_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 586);
}

#[test]
fn case_587_source_mapping_inline_templates_should_map_interpolation_with_pipe_partial_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 587);
}

#[test]
fn case_588_source_mapping_inline_templates_should_map_a_simple_input_binding_expression_full_comp() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 588);
}

#[test]
fn case_589_source_mapping_inline_templates_should_map_a_simple_input_binding_expression_partial_c() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 589);
}

#[test]
fn case_590_source_mapping_inline_templates_should_map_a_complex_input_binding_expression_full_com() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 590);
}

#[test]
fn case_591_source_mapping_inline_templates_should_map_a_complex_input_binding_expression_partial() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 591);
}

#[test]
fn case_592_source_mapping_inline_templates_should_map_a_longhand_input_binding_expression_full_co() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 592);
}

#[test]
fn case_593_source_mapping_inline_templates_should_map_a_longhand_input_binding_expression_partial() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 593);
}

#[test]
fn case_594_source_mapping_inline_templates_should_map_a_simple_output_binding_expression_full_com() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 594);
}

#[test]
fn case_595_source_mapping_inline_templates_should_map_a_simple_output_binding_expression_partial() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 595);
}

#[test]
fn case_596_source_mapping_inline_templates_should_map_a_complex_output_binding_expression_full_co() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 596);
}

#[test]
fn case_597_source_mapping_inline_templates_should_map_a_complex_output_binding_expression_partial() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 597);
}

#[test]
fn case_598_source_mapping_inline_templates_should_map_a_longhand_output_binding_expression_full_c() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 598);
}

#[test]
fn case_599_source_mapping_inline_templates_should_map_a_longhand_output_binding_expression_partia() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 599);
}
