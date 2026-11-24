//! 1:1 port of `@angular/compiler-cli/test/compliance/codegen/codegen_compile_spec.ts`
//! (Shard 5/17: cases 140..=174 of 561).

#![allow(clippy::needless_raw_string_hashes)]
#[path = "conformance_ngtsc_main_cli/env.rs"]
mod env;

#[path = "conformance_ngtsc_main_cli/compliance_harness.rs"]
mod compliance_harness;

use compliance_harness::{ComplianceSuiteMode, run_compliance_test_by_index};

#[test]
fn case_140_r3_view_compiler_arrow_functions_should_handle_arrow_functions_that_do_not_depend_on_c() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 140);
}

#[test]
fn case_141_r3_view_compiler_arrow_functions_should_handle_arrow_function_that_only_accesses_the_t() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 141);
}

#[test]
fn case_142_r3_view_compiler_arrow_functions_should_handle_arrow_function_that_has_a_this_access_w() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 142);
}

#[test]
fn case_143_r3_view_compiler_arrow_functions_should_handle_arrow_function_that_accesses_let_declar() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 143);
}

#[test]
fn case_144_r3_view_compiler_arrow_functions_should_handle_arrow_function_that_access_context_in_p() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 144);
}

#[test]
fn case_145_r3_view_compiler_arrow_functions_should_handle_arrow_function_that_is_defined_inside_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 145);
}

#[test]
fn case_146_r3_view_compiler_arrow_functions_should_handle_arrow_function_inside_a_host_binding() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 146);
}

#[test]
fn case_147_r3_view_compiler_arrow_functions_should_handle_arrow_function_inside_a_host_listener() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 147);
}

#[test]
fn case_148_r3_view_compiler_arrow_functions_should_not_produce_pure_functions_for_arrow_function() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 148);
}

#[test]
fn case_149_r3_view_compiler_arrow_functions_should_be_able_to_use_arrow_functions_inside_pure_val() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 149);
}

#[test]
fn case_150_r3_view_compiler_arrow_functions_should_handle_arrow_function_returning_another_arrow() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 150);
}

#[test]
fn case_151_r3_view_compiler_arrow_functions_should_handle_arrow_function_returning_another_arrow() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 151);
}

#[test]
fn case_152_r3_view_compiler_arrow_functions_should_handle_arrow_function_returning_another_arrow() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 152);
}

#[test]
fn case_153_r3_view_compiler_arrow_functions_should_handle_arrow_function_with_optional_reads() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 153);
}

#[test]
fn case_154_r3_view_compiler_arrow_functions_should_handle_arrow_function_with_optional_reads_with() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 154);
}

#[test]
fn case_155_r3_view_compiler_arrow_functions_should_handle_arrow_function_with_optional_reads_in_n() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 155);
}

#[test]
fn case_156_r3_view_compiler_arrow_functions_should_handle_arrow_function_with_optional_reads_in_n() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 156);
}

#[test]
fn case_157_r3_view_compiler_arrow_functions_should_handle_arrow_function_that_is_passed_into_a_pi() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 157);
}

#[test]
fn case_158_r3_view_compiler_arrow_functions_should_handle_arrow_function_using_event() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 158);
}

#[test]
fn case_159_r3_view_compiler_arrow_functions_should_handle_arrow_function_using_loop_variables() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 159);
}

#[test]
fn case_160_r3_view_compiler_bindings_should_emit_bindings_in_the_correct_order() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 160);
}

#[test]
fn case_161_r3_view_compiler_bindings_attribute_bindings_should_chain_multiple_attribute_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 161);
}

#[test]
fn case_162_r3_view_compiler_bindings_attribute_bindings_should_chain_multiple_single_interpolatio() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 162);
}

#[test]
fn case_163_r3_view_compiler_bindings_attribute_bindings_should_chain_attribute_bindings_in_the_pr() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 163);
}

#[test]
fn case_164_r3_view_compiler_bindings_attribute_bindings_should_not_add_interpolated_attributes_to() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 164);
}

#[test]
fn case_165_r3_view_compiler_bindings_attribute_bindings_should_chain_multiple_attribute_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 165);
}

#[test]
fn case_166_r3_view_compiler_bindings_attribute_bindings_should_chain_multiple_attribute_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 166);
}

#[test]
fn case_167_r3_view_compiler_bindings_attribute_bindings_should_exclude_attribute_bindings_from_th() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 167);
}

#[test]
fn case_168_r3_view_compiler_bindings_attribute_bindings_should_generate_the_proper_update_instruc() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 168);
}

#[test]
fn case_169_r3_view_compiler_bindings_attribute_bindings_should_handle_duplicate_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 169);
}

#[test]
fn case_170_r3_view_compiler_bindings_control_bindings_should_generate_control_instruction_for_fie() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 170);
}

#[test]
fn case_171_r3_view_compiler_bindings_control_bindings_should_generate_control_instruction_for_fie() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 171);
}

#[test]
fn case_172_r3_view_compiler_bindings_host_bindings_should_support_host_bindings_to_aria_attribute() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 172);
}

#[test]
fn case_173_r3_view_compiler_bindings_host_bindings_should_support_host_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 173);
}

#[test]
fn case_174_r3_view_compiler_bindings_host_bindings_should_support_host_bindings_with_temporary_ex() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 174);
}
