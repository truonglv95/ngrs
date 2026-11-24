//! 1:1 port of `@angular/compiler-cli/test/compliance/codegen/codegen_compile_spec.ts`
//! (Shard 8/17: cases 245..=279 of 561).

#![allow(clippy::needless_raw_string_hashes)]
#[path = "conformance_ngtsc_main_cli/env.rs"]
mod env;

#[path = "conformance_ngtsc_main_cli/compliance_harness.rs"]
mod compliance_harness;

use compliance_harness::{ComplianceSuiteMode, run_compliance_test_by_index};

#[test]
fn case_245_r3_view_compiler_control_flow_should_generate_a_basic_for_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 245);
}

#[test]
fn case_246_r3_view_compiler_control_flow_should_generate_a_for_block_with_an_empty_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 246);
}

#[test]
fn case_247_r3_view_compiler_control_flow_should_generate_a_for_block_that_tracks_by_index() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 247);
}

#[test]
fn case_248_r3_view_compiler_control_flow_should_generate_a_for_block_that_tracks_by_a_field_on_th() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 248);
}

#[test]
fn case_249_r3_view_compiler_control_flow_should_generate_a_nested_for_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 249);
}

#[test]
fn case_250_r3_view_compiler_control_flow_should_generate_a_for_block_with_template_variables() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 250);
}

#[test]
fn case_251_r3_view_compiler_control_flow_should_generate_a_for_block_with_aliased_template_variab() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 251);
}

#[test]
fn case_252_r3_view_compiler_control_flow_should_generate_a_for_block_with_references_both_to_orig() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 252);
}

#[test]
fn case_253_r3_view_compiler_control_flow_should_be_able_to_refer_to_aliased_template_variables_in() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 253);
}

#[test]
fn case_254_r3_view_compiler_control_flow_should_be_able_to_use_for_loop_variables_in_an_event_lis() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 254);
}

#[test]
fn case_255_r3_view_compiler_control_flow_should_parenthesize_context_variables_used_in_an_express() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 255);
}

#[test]
fn case_256_r3_view_compiler_control_flow_should_implicitly_allocate_data_slots_for_primary_and_em() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 256);
}

#[test]
fn case_257_r3_view_compiler_control_flow_should_not_expose_for_loop_variables_to_the_surrounding() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 257);
}

#[test]
fn case_258_r3_view_compiler_control_flow_should_optimize_tracking_function_that_calls_a_method_on() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 258);
}

#[test]
fn case_259_r3_view_compiler_control_flow_should_optimize_tracking_function_that_calls_a_method_on() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 259);
}

#[test]
fn case_260_r3_view_compiler_control_flow_should_optimize_tracking_function_that_calls_a_method_on() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 260);
}

#[test]
fn case_261_r3_view_compiler_control_flow_should_reuse_identical_pure_tracking_functions() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 261);
}

#[test]
fn case_262_r3_view_compiler_control_flow_should_reuse_identical_impure_tracking_functions() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 262);
}

#[test]
fn case_263_r3_view_compiler_control_flow_should_preserve_object_and_array_literals_inside_trackin() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 263);
}

#[test]
fn case_264_r3_view_compiler_control_flow_should_generate_an_for_loop_block_using_a_pipe_in_its_ex() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 264);
}

#[test]
fn case_265_r3_view_compiler_control_flow_should_generate_an_if_block_with_an_element_root_node() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 265);
}

#[test]
fn case_266_r3_view_compiler_control_flow_should_generate_an_if_block_with_namespaced_element_root() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 266);
}

#[test]
fn case_267_r3_view_compiler_control_flow_should_generate_an_if_block_with_an_ng_template_root_nod() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 267);
}

#[test]
fn case_268_r3_view_compiler_control_flow_should_generate_an_if_block_with_an_element_root_node_pr() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 268);
}

#[test]
fn case_269_r3_view_compiler_control_flow_should_generate_a_for_block_with_an_element_root_node() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 269);
}

#[test]
fn case_270_r3_view_compiler_control_flow_should_generate_a_for_block_with_an_ng_template_root_nod() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 270);
}

#[test]
fn case_271_r3_view_compiler_control_flow_should_generate_a_for_block_with_an_element_root_node_pr() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 271);
}

#[test]
fn case_272_r3_view_compiler_control_flow_should_generate_a_switch_block_with_cases_that_have_elem() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 272);
}

#[test]
fn case_273_r3_view_compiler_control_flow_should_generate_a_switch_block_with_cases_that_have_elem() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 273);
}

#[test]
fn case_274_r3_view_compiler_control_flow_should_generate_a_switch_block_with_cases_that_have_ng_t() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 274);
}

#[test]
fn case_275_r3_view_compiler_control_flow_should_generate_a_switch_block_with_multiple_consecutive() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 275);
}

#[test]
fn case_276_r3_view_compiler_control_flow_should_generate_computed_for_loop_variables_that_depend() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 276);
}

#[test]
fn case_277_r3_view_compiler_control_flow_should_generate_computed_for_loop_variables_that_depend() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 277);
}

#[test]
fn case_278_r3_view_compiler_control_flow_should_generate_tracking_function_in_a_nested_for_loop() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 278);
}

#[test]
fn case_279_r3_view_compiler_control_flow_should_support_multiple_control_flow_components_with_sam() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 279);
}
