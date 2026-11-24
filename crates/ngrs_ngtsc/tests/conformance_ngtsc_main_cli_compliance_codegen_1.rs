//! 1:1 port of `@angular/compiler-cli/test/compliance/codegen/codegen_compile_spec.ts`
//! (Shard 1/17: cases 0..=34 of 561).

#![allow(clippy::needless_raw_string_hashes)]
#[path = "conformance_ngtsc_main_cli/env.rs"]
mod env;

#[path = "conformance_ngtsc_main_cli/compliance_harness.rs"]
mod compliance_harness;

use compliance_harness::{ComplianceSuiteMode, run_compliance_test_by_index};

#[test]
fn case_000_model_inputs_should_capture_input_output_pair_in_a_directive_definition() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 0);
}

#[test]
fn case_001_model_inputs_should_capture_input_output_pair_in_a_component_definition() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 1);
}

#[test]
fn case_002_model_inputs_should_handle_a_mix_of_zone_and_model_inputs() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 2);
}

#[test]
fn case_003_output_function_should_generate_an_output_mapping_for_the_directive() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 3);
}

#[test]
fn case_004_output_function_should_generate_an_output_mapping_for_the_component() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 4);
}

#[test]
fn case_005_output_function_should_handle_a_mix_of_decorator_based_and_initializer_based_outputs() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 5);
}

#[test]
fn case_006_r3_compiler_compliance_class_metadata_should_capture_angular_property_decorators() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 6);
}

#[test]
fn case_007_r3_compiler_compliance_class_metadata_should_capture_constructor_parameters() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 7);
}

#[test]
fn case_008_r3_compiler_compliance_components_and_directives_should_instantiate_directives_in_a_cl() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 8);
}

#[test]
fn case_009_r3_compiler_compliance_components_and_directives_should_instantiate_pipes_in_a_closure() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 9);
}

#[test]
fn case_010_r3_compiler_compliance_components_and_directives_should_split_multiple_exportas_values() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 10);
}

#[test]
fn case_011_r3_compiler_compliance_components_and_directives_should_not_generate_a_selectors_array() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 11);
}

#[test]
fn case_012_r3_compiler_compliance_components_and_directives_should_generate_a_pure_function_for_c() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 12);
}

#[test]
fn case_013_r3_compiler_compliance_components_and_directives_should_generate_a_pure_function_for_c() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 13);
}

#[test]
fn case_014_r3_compiler_compliance_components_and_directives_should_not_share_pure_functions_betwe() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 14);
}

#[test]
fn case_015_r3_compiler_compliance_components_and_directives_should_not_share_pure_functions_betwe() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 15);
}

#[test]
fn case_016_r3_compiler_compliance_components_and_directives_should_not_share_pure_functions_betwe() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 16);
}

#[test]
fn case_017_r3_compiler_compliance_components_and_directives_should_support_empty_property_binding() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 17);
}

#[test]
fn case_018_r3_compiler_compliance_components_and_directives_should_support_inline_non_literal_tem() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 18);
}

#[test]
fn case_019_r3_compiler_compliance_components_and_directives_should_support_inline_non_literal_tem() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 19);
}

#[test]
fn case_020_r3_compiler_compliance_components_and_directives_should_support_inline_non_literal_tem() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 20);
}

#[test]
fn case_021_r3_compiler_compliance_components_and_directives_should_not_use_reexport_names_inside() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 21);
}

#[test]
fn case_022_r3_compiler_compliance_components_and_directives_should_support_nested_component_decla() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 22);
}

#[test]
fn case_023_r3_compiler_compliance_components_and_directives_should_support_abstract_directives() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 23);
}

#[test]
fn case_024_r3_compiler_compliance_components_and_directives_should_support_host_binding_with_anim() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 24);
}

#[test]
fn case_025_r3_compiler_compliance_components_and_directives_content_projection_should_support_con() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 25);
}

#[test]
fn case_026_r3_compiler_compliance_components_and_directives_content_projection_should_support_mul() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 26);
}

#[test]
fn case_027_r3_compiler_compliance_components_and_directives_content_projection_should_support_con() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 27);
}

#[test]
fn case_028_r3_compiler_compliance_components_and_directives_content_projection_should_support_con() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 28);
}

#[test]
fn case_029_r3_compiler_compliance_components_and_directives_content_projection_should_parse_the_s() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 29);
}

#[test]
fn case_030_r3_compiler_compliance_components_and_directives_content_projection_should_take_the_fi() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 30);
}

#[test]
fn case_031_r3_compiler_compliance_components_and_directives_content_projection_should_include_par() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 31);
}

#[test]
fn case_032_r3_compiler_compliance_components_and_directives_content_projection_should_capture_the() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 32);
}

#[test]
fn case_033_r3_compiler_compliance_components_and_directives_content_projection_support_projectas() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 33);
}

#[test]
fn case_034_r3_compiler_compliance_components_and_directives_content_projection_should_support_fal() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 34);
}
