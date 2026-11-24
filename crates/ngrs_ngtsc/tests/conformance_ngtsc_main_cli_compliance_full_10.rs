//! 1:1 port of `@angular/compiler-cli/test/compliance/full/full_compile_spec.ts`
//! (Shard 10/11: cases 540..=599 of 620).

#![allow(clippy::needless_raw_string_hashes)]
#[path = "conformance_ngtsc_main_cli/env.rs"]
mod env;

#[path = "conformance_ngtsc_main_cli/compliance_harness.rs"]
mod compliance_harness;

use compliance_harness::{ComplianceSuiteMode, run_compliance_test_by_index};

#[test]
fn case_540_r3_view_compiler_styling_mixed_style_and_class_should_properly_offset_multiple_style_p() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 540);
}

#[test]
fn case_541_r3_view_compiler_styling_mixed_style_and_class_should_always_generate_advance_statemen() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 541);
}

#[test]
fn case_542_r3_view_compiler_styling_style_bindings_should_create_style_instructions_on_the_elemen() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 542);
}

#[test]
fn case_543_r3_view_compiler_styling_style_bindings_should_correctly_count_the_total_slots_require() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 543);
}

#[test]
fn case_544_r3_view_compiler_styling_style_bindings_should_place_initial_multi_singular_and_applic() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 544);
}

#[test]
fn case_545_r3_view_compiler_styling_style_bindings_should_assign_a_sanitizer_instance_to_the_elem() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 545);
}

#[test]
fn case_546_r3_view_compiler_styling_style_bindings_should_support_style_foo_suffix_style_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 546);
}

#[test]
fn case_547_r3_view_compiler_styling_style_bindings_should_not_create_instructions_for_empty_style() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 547);
}

#[test]
fn case_548_r3_view_compiler_styling_style_bindings_should_support_style_bindings_with_a_colon_at() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 548);
}

#[test]
fn case_549_r3_view_compiler_styling_style_bindings_should_handle_duplicate_style_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 549);
}

#[test]
fn case_550_r3_view_compiler_styling_style_bindings_should_not_mangle_css_custom_property_names() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 550);
}

#[test]
fn case_551_r3_view_compiler_template_should_correctly_bind_to_context_in_nested_template() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 551);
}

#[test]
fn case_552_r3_view_compiler_template_should_correctly_bind_to_context_in_nested_template_with_man() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 552);
}

#[test]
fn case_553_r3_view_compiler_template_should_correctly_bind_to_implicit_receiver_in_template() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 553);
}

#[test]
fn case_554_r3_view_compiler_template_should_support_ngfor_context_variables() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 554);
}

#[test]
fn case_555_r3_view_compiler_template_should_support_ngfor_context_variables_in_parent_views() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 555);
}

#[test]
fn case_556_r3_view_compiler_template_should_correctly_skip_contexts_as_needed() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 556);
}

#[test]
fn case_557_r3_view_compiler_template_should_support_ng_template() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 557);
}

#[test]
fn case_558_r3_view_compiler_template_should_support_local_refs_on_ng_template() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 558);
}

#[test]
fn case_559_r3_view_compiler_template_should_support_directive_outputs_on_ng_template() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 559);
}

#[test]
fn case_560_r3_view_compiler_template_should_allow_directive_inputs_as_an_interpolated_prop_on_ng() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 560);
}

#[test]
fn case_561_r3_view_compiler_template_should_allow_directive_inputs_as_an_interpolated_prop_on_ng() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 561);
}

#[test]
fn case_562_r3_view_compiler_template_should_create_unique_template_function_names_even_for_simila() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 562);
}

#[test]
fn case_563_r3_view_compiler_template_should_create_unique_template_function_names_for_ng_content() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 563);
}

#[test]
fn case_564_r3_view_compiler_template_should_create_unique_listener_function_names_even_for_simila() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 564);
}

#[test]
fn case_565_r3_view_compiler_template_should_support_pipes_in_template_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 565);
}

#[test]
fn case_566_r3_view_compiler_template_should_safely_nest_ternary_operations() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 566);
}

#[test]
fn case_567_r3_view_compiler_template_should_safely_nest_ternary_operations_with_legacyoptionalcha() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 567);
}

#[test]
fn case_568_r3_view_compiler_template_should_handle_shorthand_property_declarations_in_templates() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 568);
}

#[test]
fn case_569_r3_view_compiler_template_should_handle_a_bindings_on_plain_ng_template_elements() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 569);
}

#[test]
fn case_570_r3_view_compiler_template_should_allow_self_closing_custom_elements_in_templates() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 570);
}

#[test]
fn case_571_r3_view_compiler_template_should_not_confuse_self_closing_tag_for_an_end_tag() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 571);
}

#[test]
fn case_572_r3_view_compiler_template_should_handle_structural_directive_on_ng_template() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 572);
}

#[test]
fn case_573_r3_view_compiler_template_should_handle_self_closing_structural_directives() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 573);
}

#[test]
fn case_574_r3_view_compiler_template_should_handle_ngfor_context_variables_when_used_in_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 574);
}

#[test]
fn case_575_r3_view_compiler_template_should_handle_attribute_bindings_inside_an_ng_template() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 575);
}

#[test]
fn case_576_r3_view_compiler_template_should_handle_implict_contezt_in_ng_template() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 576);
}

#[test]
fn case_577_r3_view_compiler_template_should_break_large_element_creation_chains() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 577);
}

#[test]
fn case_578_service_decorator_should_compile_a_basic_service() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 578);
}

#[test]
fn case_579_service_decorator_should_compile_a_service_with_a_factory() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 579);
}

#[test]
fn case_580_service_decorator_should_compile_a_service_with_autoprovided_false() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 580);
}

#[test]
fn case_581_service_decorator_should_compile_a_service_with_autoprovided_true() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 581);
}

#[test]
fn case_582_service_decorator_should_compile_a_service_with_generic_arguments() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 582);
}

#[test]
fn case_583_signal_inputs_should_capture_signal_based_input_flag_in_directive_definition() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 583);
}

#[test]
fn case_584_signal_inputs_should_capture_signal_based_input_flag_in_component_definition() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 584);
}

#[test]
fn case_585_signal_inputs_should_handle_a_mix_of_zone_and_signal_inputs() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 585);
}

#[test]
fn case_586_signal_inputs_should_not_capture_the_transform_function_in_the_compiled_js_for_signal() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 586);
}

#[test]
fn case_587_signal_inputs_should_support_complex_transform_functions_unlike_the_requirements_with() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 587);
}

#[test]
fn case_588_signal_queries_should_generate_signal_based_query_instructions_for_a_directive() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 588);
}

#[test]
fn case_589_signal_queries_should_generate_signal_based_query_instructions_for_a_component() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 589);
}

#[test]
fn case_590_signal_queries_should_handle_a_mix_of_decorator_based_and_signal_based_queries() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 590);
}

#[test]
fn case_591_source_mapping_external_templates_should_create_external_template_source_mapping_full() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 591);
}

#[test]
fn case_592_source_mapping_external_templates_should_create_correct_mappings_when_templateurl_is_i() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 592);
}

#[test]
fn case_593_source_mapping_external_templates_should_handle_unusual_escaped_chars_when_source_mapp() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 593);
}

#[test]
fn case_594_source_mapping_inline_templates_should_map_simple_element_with_content_full_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 594);
}

#[test]
fn case_595_source_mapping_inline_templates_should_map_void_element_full_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 595);
}

#[test]
fn case_596_source_mapping_inline_templates_should_map_a_mix_of_interpolated_and_static_content_fu() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 596);
}

#[test]
fn case_597_source_mapping_inline_templates_should_map_a_complex_interpolated_expression_full_comp() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 597);
}

#[test]
fn case_598_source_mapping_inline_templates_should_map_interpolated_properties_full_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 598);
}

#[test]
fn case_599_source_mapping_inline_templates_should_map_interpolation_with_pipe_full_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 599);
}
