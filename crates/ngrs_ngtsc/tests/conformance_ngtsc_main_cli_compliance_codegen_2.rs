//! 1:1 port of `@angular/compiler-cli/test/compliance/codegen/codegen_compile_spec.ts`
//! (Shard 2/17: cases 35..=69 of 561).

#![allow(clippy::needless_raw_string_hashes)]
#[path = "conformance_ngtsc_main_cli/env.rs"]
mod env;

#[path = "conformance_ngtsc_main_cli/compliance_harness.rs"]
mod compliance_harness;

use compliance_harness::{ComplianceSuiteMode, run_compliance_test_by_index};

#[test]
fn case_035_r3_compiler_compliance_components_and_directives_lifecycle_hooks_local_reference() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 35);
}

#[test]
fn case_036_r3_compiler_compliance_components_and_directives_lifecycle_hooks_local_references_in_n() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 36);
}

#[test]
fn case_037_r3_compiler_compliance_components_and_directives_lifecycle_hooks_should_support_local() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 37);
}

#[test]
fn case_038_r3_compiler_compliance_components_and_directives_lifecycle_hooks_should_gen_hooks_with() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 38);
}

#[test]
fn case_039_r3_compiler_compliance_components_and_directives_pipes_should_render_pipes() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 39);
}

#[test]
fn case_040_r3_compiler_compliance_components_and_directives_pipes_should_use_appropriate_function() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 40);
}

#[test]
fn case_041_r3_compiler_compliance_components_and_directives_pipes_should_generate_the_proper_inst() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 41);
}

#[test]
fn case_042_r3_compiler_compliance_components_and_directives_pipes_should_handle_a_pipe_that_does() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 42);
}

#[test]
fn case_043_r3_compiler_compliance_components_and_directives_queries_should_support_view_queries_w() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 43);
}

#[test]
fn case_044_r3_compiler_compliance_components_and_directives_queries_should_support_view_queries_w() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 44);
}

#[test]
fn case_045_r3_compiler_compliance_components_and_directives_queries_should_support_view_queries_w() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 45);
}

#[test]
fn case_046_r3_compiler_compliance_components_and_directives_queries_should_support_static_view_qu() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 46);
}

#[test]
fn case_047_r3_compiler_compliance_components_and_directives_queries_should_support_view_queries_w() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 47);
}

#[test]
fn case_048_r3_compiler_compliance_components_and_directives_queries_should_support_content_querie() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 48);
}

#[test]
fn case_049_r3_compiler_compliance_components_and_directives_queries_should_support_content_querie() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 49);
}

#[test]
fn case_050_r3_compiler_compliance_components_and_directives_queries_should_support_content_querie() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 50);
}

#[test]
fn case_051_r3_compiler_compliance_components_and_directives_queries_should_support_static_content() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 51);
}

#[test]
fn case_052_r3_compiler_compliance_components_and_directives_queries_should_support_content_querie() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 52);
}

#[test]
fn case_053_r3_compiler_compliance_components_and_directives_queries_should_support_query_emitdist() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 53);
}

#[test]
fn case_054_r3_compiler_compliance_components_and_directives_standalone_should_properly_compile_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 54);
}

#[test]
fn case_055_r3_compiler_compliance_components_and_directives_standalone_should_properly_compile_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 55);
}

#[test]
fn case_056_r3_compiler_compliance_components_and_directives_standalone_should_generate_dependenci() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 56);
}

#[test]
fn case_057_r3_compiler_compliance_components_and_directives_standalone_should_support_recursivity() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 57);
}

#[test]
fn case_058_r3_compiler_compliance_components_and_directives_standalone_should_optimize_injector_i() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 58);
}

#[test]
fn case_059_r3_compiler_compliance_components_and_directives_standalone_should_handle_a_forwardref() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 59);
}

#[test]
fn case_060_r3_compiler_compliance_components_and_directives_template_variables_should_support_emb() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 60);
}

#[test]
fn case_061_r3_compiler_compliance_components_and_directives_template_variables_should_support_a_l() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 61);
}

#[test]
fn case_062_r3_compiler_compliance_components_and_directives_template_variables_should_support_acc() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 62);
}

#[test]
fn case_063_r3_compiler_compliance_components_and_directives_template_variables_should_generate_co() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 63);
}

#[test]
fn case_064_r3_compiler_compliance_components_and_directives_value_composition_should_support_comp() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 64);
}

#[test]
fn case_065_r3_compiler_compliance_components_and_directives_value_composition_should_convert_my_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 65);
}

#[test]
fn case_066_r3_compiler_compliance_components_and_directives_value_composition_should_support_comp() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 66);
}

#[test]
fn case_067_r3_compiler_compliance_components_and_directives_value_composition_should_not_treat_el() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 67);
}

#[test]
fn case_068_r3_compiler_compliance_components_and_directives_value_composition_should_support_stru() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 68);
}

#[test]
fn case_069_r3_compiler_compliance_components_and_directives_value_composition_should_support_arra() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 69);
}
