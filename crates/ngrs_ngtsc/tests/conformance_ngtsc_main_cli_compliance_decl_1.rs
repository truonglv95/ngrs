//! 1:1 port of `@angular/compiler-cli/test/compliance/declaration-only/declaration_only_emit_spec.ts`
//! (Shard 1/11: cases 0..=59 of 630).

#![allow(clippy::needless_raw_string_hashes)]
#[path = "conformance_ngtsc_main_cli/env.rs"]
mod env;

#[path = "conformance_ngtsc_main_cli/compliance_harness.rs"]
mod compliance_harness;

use compliance_harness::{ComplianceSuiteMode, run_compliance_test_by_index};

#[test]
fn case_000_model_inputs_should_capture_input_output_pair_in_a_directive_definition() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 0);
}

#[test]
fn case_001_model_inputs_should_capture_input_output_pair_in_a_component_definition() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 1);
}

#[test]
fn case_002_model_inputs_should_handle_a_mix_of_zone_and_model_inputs() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 2);
}

#[test]
fn case_003_output_function_should_generate_an_output_mapping_for_the_directive() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 3);
}

#[test]
fn case_004_output_function_should_generate_an_output_mapping_for_the_component() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 4);
}

#[test]
fn case_005_output_function_should_handle_a_mix_of_decorator_based_and_initializer_based_outputs() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 5);
}

#[test]
fn case_006_r3_compiler_compliance_class_metadata_should_capture_angular_property_decorators() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 6);
}

#[test]
fn case_007_r3_compiler_compliance_class_metadata_should_capture_constructor_parameters() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 7);
}

#[test]
fn case_008_r3_compiler_compliance_components_and_directives_should_instantiate_directives_in_a_cl() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 8);
}

#[test]
fn case_009_r3_compiler_compliance_components_and_directives_should_instantiate_pipes_in_a_closure() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 9);
}

#[test]
fn case_010_r3_compiler_compliance_components_and_directives_should_split_multiple_exportas_values() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 10);
}

#[test]
fn case_011_r3_compiler_compliance_components_and_directives_should_not_generate_a_selectors_array() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 11);
}

#[test]
fn case_012_r3_compiler_compliance_components_and_directives_should_generate_a_pure_function_for_c() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 12);
}

#[test]
fn case_013_r3_compiler_compliance_components_and_directives_should_generate_a_pure_function_for_c() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 13);
}

#[test]
fn case_014_r3_compiler_compliance_components_and_directives_should_not_share_pure_functions_betwe() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 14);
}

#[test]
fn case_015_r3_compiler_compliance_components_and_directives_should_not_share_pure_functions_betwe() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 15);
}

#[test]
fn case_016_r3_compiler_compliance_components_and_directives_should_not_share_pure_functions_betwe() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 16);
}

#[test]
fn case_017_r3_compiler_compliance_components_and_directives_should_support_empty_property_binding() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 17);
}

#[test]
fn case_018_r3_compiler_compliance_components_and_directives_should_support_inline_non_literal_tem() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 18);
}

#[test]
fn case_019_r3_compiler_compliance_components_and_directives_should_support_inline_non_literal_tem() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 19);
}

#[test]
fn case_020_r3_compiler_compliance_components_and_directives_should_support_inline_non_literal_tem() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 20);
}

#[test]
fn case_021_r3_compiler_compliance_components_and_directives_should_not_use_reexport_names_inside() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 21);
}

#[test]
fn case_022_r3_compiler_compliance_components_and_directives_should_generate_debug_info_statement() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 22);
}

#[test]
fn case_023_r3_compiler_compliance_components_and_directives_should_support_nested_component_decla() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 23);
}

#[test]
fn case_024_r3_compiler_compliance_components_and_directives_content_projection_should_support_con() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 24);
}

#[test]
fn case_025_r3_compiler_compliance_components_and_directives_content_projection_should_support_mul() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 25);
}

#[test]
fn case_026_r3_compiler_compliance_components_and_directives_content_projection_should_support_con() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 26);
}

#[test]
fn case_027_r3_compiler_compliance_components_and_directives_content_projection_should_support_con() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 27);
}

#[test]
fn case_028_r3_compiler_compliance_components_and_directives_content_projection_should_parse_the_s() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 28);
}

#[test]
fn case_029_r3_compiler_compliance_components_and_directives_content_projection_should_take_the_fi() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 29);
}

#[test]
fn case_030_r3_compiler_compliance_components_and_directives_content_projection_should_include_par() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 30);
}

#[test]
fn case_031_r3_compiler_compliance_components_and_directives_content_projection_should_capture_the() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 31);
}

#[test]
fn case_032_r3_compiler_compliance_components_and_directives_content_projection_support_projectas() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 32);
}

#[test]
fn case_033_r3_compiler_compliance_components_and_directives_content_projection_should_support_fal() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 33);
}

#[test]
fn case_034_r3_compiler_compliance_components_and_directives_lifecycle_hooks_local_reference() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 34);
}

#[test]
fn case_035_r3_compiler_compliance_components_and_directives_lifecycle_hooks_local_references_in_n() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 35);
}

#[test]
fn case_036_r3_compiler_compliance_components_and_directives_lifecycle_hooks_should_support_local() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 36);
}

#[test]
fn case_037_r3_compiler_compliance_components_and_directives_lifecycle_hooks_should_gen_hooks_with() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 37);
}

#[test]
fn case_038_r3_compiler_compliance_components_and_directives_pipes_should_render_pipes() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 38);
}

#[test]
fn case_039_r3_compiler_compliance_components_and_directives_pipes_should_use_appropriate_function() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 39);
}

#[test]
fn case_040_r3_compiler_compliance_components_and_directives_pipes_should_generate_the_proper_inst() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 40);
}

#[test]
fn case_041_r3_compiler_compliance_components_and_directives_pipes_should_handle_a_pipe_that_does() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 41);
}

#[test]
fn case_042_r3_compiler_compliance_components_and_directives_queries_should_support_view_queries_w() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 42);
}

#[test]
fn case_043_r3_compiler_compliance_components_and_directives_queries_should_support_view_queries_w() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 43);
}

#[test]
fn case_044_r3_compiler_compliance_components_and_directives_queries_should_support_view_queries_w() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 44);
}

#[test]
fn case_045_r3_compiler_compliance_components_and_directives_queries_should_support_static_view_qu() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 45);
}

#[test]
fn case_046_r3_compiler_compliance_components_and_directives_queries_should_support_view_queries_w() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 46);
}

#[test]
fn case_047_r3_compiler_compliance_components_and_directives_queries_should_support_content_querie() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 47);
}

#[test]
fn case_048_r3_compiler_compliance_components_and_directives_queries_should_support_content_querie() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 48);
}

#[test]
fn case_049_r3_compiler_compliance_components_and_directives_queries_should_support_content_querie() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 49);
}

#[test]
fn case_050_r3_compiler_compliance_components_and_directives_queries_should_support_static_content() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 50);
}

#[test]
fn case_051_r3_compiler_compliance_components_and_directives_queries_should_support_content_querie() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 51);
}

#[test]
fn case_052_r3_compiler_compliance_components_and_directives_queries_should_support_query_emitdist() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 52);
}

#[test]
fn case_053_r3_compiler_compliance_components_and_directives_standalone_should_properly_compile_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 53);
}

#[test]
fn case_054_r3_compiler_compliance_components_and_directives_standalone_should_properly_compile_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 54);
}

#[test]
fn case_055_r3_compiler_compliance_components_and_directives_standalone_should_properly_compile_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 55);
}

#[test]
fn case_056_r3_compiler_compliance_components_and_directives_standalone_should_generate_dependenci() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 56);
}

#[test]
fn case_057_r3_compiler_compliance_components_and_directives_standalone_should_support_recursivity() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 57);
}

#[test]
fn case_058_r3_compiler_compliance_components_and_directives_standalone_should_optimize_injector_i() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 58);
}

#[test]
fn case_059_r3_compiler_compliance_components_and_directives_standalone_should_handle_a_forwardref() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 59);
}
