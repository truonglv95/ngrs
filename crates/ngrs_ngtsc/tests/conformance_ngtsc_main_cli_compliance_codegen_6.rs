//! 1:1 port of `@angular/compiler-cli/test/compliance/codegen/codegen_compile_spec.ts`
//! (Shard 6/17: cases 175..=209 of 561).

#![allow(clippy::needless_raw_string_hashes)]
#[path = "conformance_ngtsc_main_cli/env.rs"]
mod env;

#[path = "conformance_ngtsc_main_cli/compliance_harness.rs"]
mod compliance_harness;

use compliance_harness::{ComplianceSuiteMode, run_compliance_test_by_index};

#[test]
fn case_175_r3_view_compiler_bindings_host_bindings_should_support_host_bindings_with_temporary_ex() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 175);
}

#[test]
fn case_176_r3_view_compiler_bindings_host_bindings_should_support_host_class_bindings_with_tempor() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 176);
}

#[test]
fn case_177_r3_view_compiler_bindings_host_bindings_should_support_host_style_bindings_with_tempor() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 177);
}

#[test]
fn case_178_r3_view_compiler_bindings_host_bindings_should_support_host_bindings_with_pure_functio() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 178);
}

#[test]
fn case_179_r3_view_compiler_bindings_host_bindings_should_support_host_attribute_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 179);
}

#[test]
fn case_180_r3_view_compiler_bindings_host_bindings_should_support_host_attributes() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 180);
}

#[test]
fn case_181_r3_view_compiler_bindings_host_bindings_should_support_host_attributes_together_with_h() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 181);
}

#[test]
fn case_182_r3_view_compiler_bindings_host_bindings_should_chain_multiple_host_property_bindings_i() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 182);
}

#[test]
fn case_183_r3_view_compiler_bindings_host_bindings_should_chain_both_host_properties_in_the_decor() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 183);
}

#[test]
fn case_184_r3_view_compiler_bindings_host_bindings_should_chain_multiple_host_property_bindings_i() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 184);
}

#[test]
fn case_185_r3_view_compiler_bindings_host_bindings_should_chain_multiple_synthetic_properties_int() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 185);
}

#[test]
fn case_186_r3_view_compiler_bindings_host_bindings_should_chain_multiple_host_attribute_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 186);
}

#[test]
fn case_187_r3_view_compiler_bindings_host_bindings_should_chain_both_host_attributes_in_the_decor() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 187);
}

#[test]
fn case_188_r3_view_compiler_bindings_host_bindings_should_chain_multiple_host_attribute_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 188);
}

#[test]
fn case_189_r3_view_compiler_bindings_host_bindings_should_chain_multiple_host_listeners_into_a_si() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 189);
}

#[test]
fn case_190_r3_view_compiler_bindings_host_bindings_should_chain_multiple_synthetic_host_listeners() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 190);
}

#[test]
fn case_191_r3_view_compiler_bindings_host_bindings_should_chain_multiple_regular_and_synthetic_ho() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 191);
}

#[test]
fn case_192_r3_view_compiler_bindings_host_bindings_should_allow_any_in_host_binding_expressions() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 192);
}

#[test]
fn case_193_r3_view_compiler_bindings_host_bindings_should_handle_host_bindings_with_the_same_name() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 193);
}

#[test]
fn case_194_r3_view_compiler_bindings_host_bindings_should_handle_host_bindings_with_quoted_names() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 194);
}

#[test]
fn case_195_r3_view_compiler_bindings_host_bindings_should_sanitize_dangerous_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 195);
}

#[test]
fn case_196_r3_view_compiler_bindings_host_bindings_should_handle_security_sensitive_constant_attr() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 196);
}

#[test]
fn case_197_r3_view_compiler_bindings_host_bindings_should_handle_security_sensitive_style_binding() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 197);
}

#[test]
fn case_198_r3_view_compiler_bindings_host_bindings_should_properly_compiler_host_listeners_with_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 198);
}

#[test]
fn case_199_r3_view_compiler_bindings_host_bindings_should_properly_compiler_host_bindings_that_re() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 199);
}

#[test]
fn case_200_r3_view_compiler_bindings_host_bindings_should_handle_deceptive_attribute_names() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 200);
}

#[test]
fn case_201_r3_view_compiler_bindings_non_bindable_behavior_should_keep_local_ref_for_host_element() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 201);
}

#[test]
fn case_202_r3_view_compiler_bindings_non_bindable_behavior_should_not_have_local_refs_for_nested() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 202);
}

#[test]
fn case_203_r3_view_compiler_bindings_non_bindable_behavior_should_not_process_property_bindings_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 203);
}

#[test]
fn case_204_r3_view_compiler_bindings_non_bindable_behavior_should_not_generate_extra_instructions() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 204);
}

#[test]
fn case_205_r3_view_compiler_bindings_property_bindings_should_generate_attribute_instructions_for() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 205);
}

#[test]
fn case_206_r3_view_compiler_bindings_property_bindings_should_generate_ariaproperty_instructions() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 206);
}

#[test]
fn case_207_r3_view_compiler_bindings_property_bindings_should_generate_bind_instruction() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 207);
}

#[test]
fn case_208_r3_view_compiler_bindings_property_bindings_should_generate_interpolation_instruction() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 208);
}

#[test]
fn case_209_r3_view_compiler_bindings_property_bindings_should_generate_the_proper_update_instruct() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 209);
}
