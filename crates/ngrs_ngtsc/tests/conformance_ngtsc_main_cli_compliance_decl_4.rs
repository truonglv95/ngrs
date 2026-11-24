//! 1:1 port of `@angular/compiler-cli/test/compliance/declaration-only/declaration_only_emit_spec.ts`
//! (Shard 4/11: cases 180..=239 of 630).

#![allow(clippy::needless_raw_string_hashes)]
#[path = "conformance_ngtsc_main_cli/env.rs"]
mod env;

#[path = "conformance_ngtsc_main_cli/compliance_harness.rs"]
mod compliance_harness;

use compliance_harness::{ComplianceSuiteMode, run_compliance_test_by_index};

#[test]
fn case_180_r3_view_compiler_bindings_host_bindings_should_support_host_attributes_together_with_h() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 180);
}

#[test]
fn case_181_r3_view_compiler_bindings_host_bindings_should_chain_multiple_host_property_bindings_i() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 181);
}

#[test]
fn case_182_r3_view_compiler_bindings_host_bindings_should_chain_both_host_properties_in_the_decor() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 182);
}

#[test]
fn case_183_r3_view_compiler_bindings_host_bindings_should_chain_multiple_host_property_bindings_i() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 183);
}

#[test]
fn case_184_r3_view_compiler_bindings_host_bindings_should_chain_multiple_synthetic_properties_int() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 184);
}

#[test]
fn case_185_r3_view_compiler_bindings_host_bindings_should_chain_multiple_host_attribute_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 185);
}

#[test]
fn case_186_r3_view_compiler_bindings_host_bindings_should_chain_both_host_attributes_in_the_decor() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 186);
}

#[test]
fn case_187_r3_view_compiler_bindings_host_bindings_should_chain_multiple_host_attribute_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 187);
}

#[test]
fn case_188_r3_view_compiler_bindings_host_bindings_should_chain_multiple_host_listeners_into_a_si() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 188);
}

#[test]
fn case_189_r3_view_compiler_bindings_host_bindings_should_chain_multiple_synthetic_host_listeners() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 189);
}

#[test]
fn case_190_r3_view_compiler_bindings_host_bindings_should_chain_multiple_regular_and_synthetic_ho() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 190);
}

#[test]
fn case_191_r3_view_compiler_bindings_host_bindings_should_allow_any_in_host_binding_expressions() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 191);
}

#[test]
fn case_192_r3_view_compiler_bindings_host_bindings_should_handle_host_bindings_with_the_same_name() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 192);
}

#[test]
fn case_193_r3_view_compiler_bindings_host_bindings_should_handle_host_bindings_with_quoted_names() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 193);
}

#[test]
fn case_194_r3_view_compiler_bindings_host_bindings_should_sanitize_dangerous_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 194);
}

#[test]
fn case_195_r3_view_compiler_bindings_host_bindings_should_handle_security_sensitive_constant_attr() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 195);
}

#[test]
fn case_196_r3_view_compiler_bindings_host_bindings_should_handle_security_sensitive_style_binding() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 196);
}

#[test]
fn case_197_r3_view_compiler_bindings_host_bindings_should_properly_compiler_host_listeners_with_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 197);
}

#[test]
fn case_198_r3_view_compiler_bindings_host_bindings_should_properly_compiler_host_bindings_that_re() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 198);
}

#[test]
fn case_199_r3_view_compiler_bindings_host_bindings_should_handle_deceptive_attribute_names() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 199);
}

#[test]
fn case_200_r3_view_compiler_bindings_non_bindable_behavior_should_keep_local_ref_for_host_element() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 200);
}

#[test]
fn case_201_r3_view_compiler_bindings_non_bindable_behavior_should_not_have_local_refs_for_nested() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 201);
}

#[test]
fn case_202_r3_view_compiler_bindings_non_bindable_behavior_should_not_process_property_bindings_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 202);
}

#[test]
fn case_203_r3_view_compiler_bindings_non_bindable_behavior_should_not_generate_extra_instructions() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 203);
}

#[test]
fn case_204_r3_view_compiler_bindings_property_bindings_should_generate_attribute_instructions_for() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 204);
}

#[test]
fn case_205_r3_view_compiler_bindings_property_bindings_should_generate_ariaproperty_instructions() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 205);
}

#[test]
fn case_206_r3_view_compiler_bindings_property_bindings_should_generate_bind_instruction() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 206);
}

#[test]
fn case_207_r3_view_compiler_bindings_property_bindings_should_generate_interpolation_instruction() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 207);
}

#[test]
fn case_208_r3_view_compiler_bindings_property_bindings_should_generate_the_proper_update_instruct() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 208);
}

#[test]
fn case_209_r3_view_compiler_bindings_property_bindings_should_not_remap_special_property_names_wh() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 209);
}

#[test]
fn case_210_r3_view_compiler_bindings_property_bindings_should_remap_special_property_names_when_o() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 210);
}

#[test]
fn case_211_r3_view_compiler_bindings_property_bindings_should_emit_temporary_evaluation_within_th() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 211);
}

#[test]
fn case_212_r3_view_compiler_bindings_property_bindings_should_chain_multiple_property_bindings_in() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 212);
}

#[test]
fn case_213_r3_view_compiler_bindings_property_bindings_should_chain_property_bindings_in_the_pres() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 213);
}

#[test]
fn case_214_r3_view_compiler_bindings_property_bindings_should_not_add_interpolated_properties_to() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 214);
}

#[test]
fn case_215_r3_view_compiler_bindings_property_bindings_should_chain_synthetic_property_bindings_t() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 215);
}

#[test]
fn case_216_r3_view_compiler_bindings_property_bindings_should_chain_multiple_property_bindings_on() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 216);
}

#[test]
fn case_217_r3_view_compiler_bindings_property_bindings_should_chain_multiple_property_bindings_wh() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 217);
}

#[test]
fn case_218_r3_view_compiler_bindings_property_bindings_should_chain_multiple_property_bindings_wh() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 218);
}

#[test]
fn case_219_r3_view_compiler_bindings_property_bindings_should_generate_synthetic_bindings_and_lis() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 219);
}

#[test]
fn case_220_r3_view_compiler_bindings_property_bindings_should_sanitize_dangerous_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 220);
}

#[test]
fn case_221_r3_view_compiler_bindings_property_bindings_should_maintain_the_binding_order_between() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 221);
}

#[test]
fn case_222_r3_view_compiler_bindings_text_bindings_should_generate_interpolation_instruction() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 222);
}

#[test]
fn case_223_r3_view_compiler_boundaries_should_generate_boundary_and_error_blocks() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 223);
}

#[test]
fn case_224_r3_view_compiler_boundaries_should_support_let_declaration_of_the_error() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 224);
}

#[test]
fn case_225_r3_view_compiler_boundaries_should_support_retry_function_alias() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 225);
}

#[test]
fn case_226_r3_view_compiler_boundaries_should_support_retry_implicitly() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 226);
}

#[test]
fn case_227_r3_view_compiler_boundaries_should_support_when_conditions() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 227);
}

#[test]
fn case_228_r3_view_compiler_boundaries_should_support_multiple_error_blocks() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 228);
}

#[test]
fn case_229_r3_view_compiler_boundaries_should_support_nested_boundaries() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 229);
}

#[test]
fn case_230_r3_view_compiler_control_flow_should_generate_a_basic_switch_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 230);
}

#[test]
fn case_231_r3_view_compiler_control_flow_should_generate_a_switch_block_without_a_default_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 231);
}

#[test]
fn case_232_r3_view_compiler_control_flow_should_generate_nested_switch_blocks() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 232);
}

#[test]
fn case_233_r3_view_compiler_control_flow_should_generate_switch_block_with_a_pipe_in_its_expressi() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 233);
}

#[test]
fn case_234_r3_view_compiler_control_flow_should_not_generate_code_for_empty_switch_blocks() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 234);
}

#[test]
fn case_235_r3_view_compiler_control_flow_should_generate_a_basic_if_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 235);
}

#[test]
fn case_236_r3_view_compiler_control_flow_should_generate_a_basic_if_else_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 236);
}

#[test]
fn case_237_r3_view_compiler_control_flow_should_generate_a_basic_if_else_if_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 237);
}

#[test]
fn case_238_r3_view_compiler_control_flow_should_generate_a_nested_if_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 238);
}

#[test]
fn case_239_r3_view_compiler_control_flow_should_generate_an_if_block_using_pipes_in_its_condition() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 239);
}
