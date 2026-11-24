//! 1:1 port of `@angular/compiler-cli/test/compliance/declaration-only/declaration_only_emit_spec.ts`
//! (Shard 3/11: cases 120..=179 of 630).

#![allow(clippy::needless_raw_string_hashes)]
#[path = "conformance_ngtsc_main_cli/env.rs"]
mod env;

#[path = "conformance_ngtsc_main_cli/compliance_harness.rs"]
mod compliance_harness;

use compliance_harness::{ComplianceSuiteMode, run_compliance_test_by_index};

#[test]
fn case_120_r3_view_compiler_animations_should_generate_animate_leave_instructions_on_element_with() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 120);
}

#[test]
fn case_121_r3_view_compiler_animations_should_generate_animate_leave_instructions_on_element_with() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 121);
}

#[test]
fn case_122_r3_view_compiler_animations_should_generate_animate_leave_instructions_on_element_with() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 122);
}

#[test]
fn case_123_r3_view_compiler_animations_should_generate_animate_leave_instructions_with_host_bindi() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 123);
}

#[test]
fn case_124_r3_view_compiler_animations_should_generate_animate_leave_instructions_with_host_bindi() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 124);
}

#[test]
fn case_125_r3_view_compiler_animations_should_not_generate_animate_leave_when_using_animate_as_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 125);
}

#[test]
fn case_126_r3_view_compiler_any_should_strip_out_any_wrappers() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 126);
}

#[test]
fn case_127_r3_view_compiler_any_should_preserve_any_if_it_is_accessed_through_this() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 127);
}

#[test]
fn case_128_r3_view_compiler_hello_world_should_be_able_to_generate_the_hello_world_component() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 128);
}

#[test]
fn case_129_r3_view_compiler_interpolations_should_generate_a_correct_call_to_textinterpolatev_wit() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 129);
}

#[test]
fn case_130_r3_view_compiler_legacy_animations_should_not_register_any_attr_attributes_as_static_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 130);
}

#[test]
fn case_131_r3_view_compiler_legacy_animations_should_dedup_multiple_event_listeners() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 131);
}

#[test]
fn case_132_r3_view_compiler_nullish_coalescing_should_handle_nullish_coalescing_inside_interpolat() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 132);
}

#[test]
fn case_133_r3_view_compiler_nullish_coalescing_should_handle_nullish_coalescing_inside_property_b() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 133);
}

#[test]
fn case_134_r3_view_compiler_nullish_coalescing_should_handle_nullish_coalescing_inside_host_bindi() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 134);
}

#[test]
fn case_135_r3_view_compiler_nullish_coalescing_should_preserve_required_parentheses_for_nullish_c() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 135);
}

#[test]
fn case_136_r3_view_compiler_safe_access_should_handle_safe_keyed_reads_inside_templates() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 136);
}

#[test]
fn case_137_r3_view_compiler_safe_access_should_handle_deep_safe_property_reads_inside_templates() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 137);
}

#[test]
fn case_138_r3_view_compiler_safe_access_should_handle_property_reads_requiring_temporary_variable() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 138);
}

#[test]
fn case_139_r3_view_compiler_safe_access_should_handle_safe_method_calls_inside_templates() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 139);
}

#[test]
fn case_140_r3_view_compiler_safe_access_should_handle_safe_calls_inside_templates() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 140);
}

#[test]
fn case_141_r3_view_compiler_safe_access_should_handle_non_null_assertions_after_a_safe_access() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 141);
}

#[test]
fn case_142_r3_view_compiler_arrow_functions_should_handle_arrow_functions_that_do_not_depend_on_c() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 142);
}

#[test]
fn case_143_r3_view_compiler_arrow_functions_should_handle_arrow_function_that_only_accesses_the_t() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 143);
}

#[test]
fn case_144_r3_view_compiler_arrow_functions_should_handle_arrow_function_that_has_a_this_access_w() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 144);
}

#[test]
fn case_145_r3_view_compiler_arrow_functions_should_handle_arrow_function_that_accesses_let_declar() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 145);
}

#[test]
fn case_146_r3_view_compiler_arrow_functions_should_handle_arrow_function_that_access_context_in_p() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 146);
}

#[test]
fn case_147_r3_view_compiler_arrow_functions_should_handle_arrow_function_that_is_defined_inside_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 147);
}

#[test]
fn case_148_r3_view_compiler_arrow_functions_should_handle_arrow_function_inside_a_host_binding() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 148);
}

#[test]
fn case_149_r3_view_compiler_arrow_functions_should_handle_arrow_function_inside_a_host_listener() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 149);
}

#[test]
fn case_150_r3_view_compiler_arrow_functions_should_not_produce_pure_functions_for_arrow_function() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 150);
}

#[test]
fn case_151_r3_view_compiler_arrow_functions_should_be_able_to_use_arrow_functions_inside_pure_val() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 151);
}

#[test]
fn case_152_r3_view_compiler_arrow_functions_should_handle_arrow_function_returning_another_arrow() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 152);
}

#[test]
fn case_153_r3_view_compiler_arrow_functions_should_handle_arrow_function_returning_another_arrow() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 153);
}

#[test]
fn case_154_r3_view_compiler_arrow_functions_should_handle_arrow_function_returning_another_arrow() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 154);
}

#[test]
fn case_155_r3_view_compiler_arrow_functions_should_handle_arrow_function_with_optional_reads() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 155);
}

#[test]
fn case_156_r3_view_compiler_arrow_functions_should_handle_arrow_function_with_optional_reads_in_n() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 156);
}

#[test]
fn case_157_r3_view_compiler_arrow_functions_should_handle_arrow_function_that_is_passed_into_a_pi() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 157);
}

#[test]
fn case_158_r3_view_compiler_arrow_functions_should_handle_arrow_function_using_event() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 158);
}

#[test]
fn case_159_r3_view_compiler_arrow_functions_should_handle_arrow_function_using_loop_variables() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 159);
}

#[test]
fn case_160_r3_view_compiler_bindings_should_emit_bindings_in_the_correct_order() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 160);
}

#[test]
fn case_161_r3_view_compiler_bindings_attribute_bindings_should_chain_multiple_attribute_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 161);
}

#[test]
fn case_162_r3_view_compiler_bindings_attribute_bindings_should_chain_multiple_single_interpolatio() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 162);
}

#[test]
fn case_163_r3_view_compiler_bindings_attribute_bindings_should_chain_attribute_bindings_in_the_pr() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 163);
}

#[test]
fn case_164_r3_view_compiler_bindings_attribute_bindings_should_not_add_interpolated_attributes_to() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 164);
}

#[test]
fn case_165_r3_view_compiler_bindings_attribute_bindings_should_chain_multiple_attribute_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 165);
}

#[test]
fn case_166_r3_view_compiler_bindings_attribute_bindings_should_chain_multiple_attribute_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 166);
}

#[test]
fn case_167_r3_view_compiler_bindings_attribute_bindings_should_exclude_attribute_bindings_from_th() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 167);
}

#[test]
fn case_168_r3_view_compiler_bindings_attribute_bindings_should_generate_the_proper_update_instruc() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 168);
}

#[test]
fn case_169_r3_view_compiler_bindings_attribute_bindings_should_handle_duplicate_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 169);
}

#[test]
fn case_170_r3_view_compiler_bindings_control_bindings_should_generate_control_instruction_for_fie() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 170);
}

#[test]
fn case_171_r3_view_compiler_bindings_control_bindings_should_generate_control_instruction_for_fie() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 171);
}

#[test]
fn case_172_r3_view_compiler_bindings_host_bindings_should_support_host_bindings_to_aria_attribute() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 172);
}

#[test]
fn case_173_r3_view_compiler_bindings_host_bindings_should_support_host_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 173);
}

#[test]
fn case_174_r3_view_compiler_bindings_host_bindings_should_support_host_bindings_with_temporary_ex() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 174);
}

#[test]
fn case_175_r3_view_compiler_bindings_host_bindings_should_support_host_class_bindings_with_tempor() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 175);
}

#[test]
fn case_176_r3_view_compiler_bindings_host_bindings_should_support_host_style_bindings_with_tempor() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 176);
}

#[test]
fn case_177_r3_view_compiler_bindings_host_bindings_should_support_host_bindings_with_pure_functio() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 177);
}

#[test]
fn case_178_r3_view_compiler_bindings_host_bindings_should_support_host_attribute_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 178);
}

#[test]
fn case_179_r3_view_compiler_bindings_host_bindings_should_support_host_attributes() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 179);
}
