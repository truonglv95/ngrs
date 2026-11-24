//! 1:1 port of `@angular/compiler-cli/test/compliance/codegen/codegen_compile_spec.ts`
//! (Shard 7/17: cases 210..=244 of 561).

#![allow(clippy::needless_raw_string_hashes)]
#[path = "conformance_ngtsc_main_cli/env.rs"]
mod env;

#[path = "conformance_ngtsc_main_cli/compliance_harness.rs"]
mod compliance_harness;

use compliance_harness::{ComplianceSuiteMode, run_compliance_test_by_index};

#[test]
fn case_210_r3_view_compiler_bindings_property_bindings_should_not_remap_special_property_names_wh() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 210);
}

#[test]
fn case_211_r3_view_compiler_bindings_property_bindings_should_remap_special_property_names_when_o() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 211);
}

#[test]
fn case_212_r3_view_compiler_bindings_property_bindings_should_emit_temporary_evaluation_within_th() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 212);
}

#[test]
fn case_213_r3_view_compiler_bindings_property_bindings_should_emit_temporary_evaluation_within_th() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 213);
}

#[test]
fn case_214_r3_view_compiler_bindings_property_bindings_should_chain_multiple_property_bindings_in() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 214);
}

#[test]
fn case_215_r3_view_compiler_bindings_property_bindings_should_chain_property_bindings_in_the_pres() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 215);
}

#[test]
fn case_216_r3_view_compiler_bindings_property_bindings_should_not_add_interpolated_properties_to() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 216);
}

#[test]
fn case_217_r3_view_compiler_bindings_property_bindings_should_chain_synthetic_property_bindings_t() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 217);
}

#[test]
fn case_218_r3_view_compiler_bindings_property_bindings_should_chain_multiple_property_bindings_on() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 218);
}

#[test]
fn case_219_r3_view_compiler_bindings_property_bindings_should_chain_multiple_property_bindings_wh() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 219);
}

#[test]
fn case_220_r3_view_compiler_bindings_property_bindings_should_chain_multiple_property_bindings_wh() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 220);
}

#[test]
fn case_221_r3_view_compiler_bindings_property_bindings_should_generate_synthetic_bindings_and_lis() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 221);
}

#[test]
fn case_222_r3_view_compiler_bindings_property_bindings_should_sanitize_dangerous_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 222);
}

#[test]
fn case_223_r3_view_compiler_bindings_property_bindings_should_maintain_the_binding_order_between() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 223);
}

#[test]
fn case_224_r3_view_compiler_bindings_text_bindings_should_generate_interpolation_instruction() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 224);
}

#[test]
fn case_225_r3_view_compiler_boundaries_should_generate_boundary_and_error_blocks() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 225);
}

#[test]
fn case_226_r3_view_compiler_boundaries_should_support_let_declaration_of_the_error() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 226);
}

#[test]
fn case_227_r3_view_compiler_boundaries_should_support_retry_function_alias() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 227);
}

#[test]
fn case_228_r3_view_compiler_boundaries_should_support_retry_implicitly() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 228);
}

#[test]
fn case_229_r3_view_compiler_boundaries_should_support_when_conditions() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 229);
}

#[test]
fn case_230_r3_view_compiler_boundaries_should_support_multiple_error_blocks() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 230);
}

#[test]
fn case_231_r3_view_compiler_boundaries_should_support_nested_boundaries() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 231);
}

#[test]
fn case_232_r3_view_compiler_control_flow_should_generate_a_basic_switch_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 232);
}

#[test]
fn case_233_r3_view_compiler_control_flow_should_generate_a_switch_block_without_a_default_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 233);
}

#[test]
fn case_234_r3_view_compiler_control_flow_should_generate_nested_switch_blocks() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 234);
}

#[test]
fn case_235_r3_view_compiler_control_flow_should_generate_switch_block_with_a_pipe_in_its_expressi() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 235);
}

#[test]
fn case_236_r3_view_compiler_control_flow_should_not_generate_code_for_empty_switch_blocks() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 236);
}

#[test]
fn case_237_r3_view_compiler_control_flow_should_generate_a_basic_if_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 237);
}

#[test]
fn case_238_r3_view_compiler_control_flow_should_generate_a_basic_if_else_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 238);
}

#[test]
fn case_239_r3_view_compiler_control_flow_should_generate_a_basic_if_else_if_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 239);
}

#[test]
fn case_240_r3_view_compiler_control_flow_should_generate_a_nested_if_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 240);
}

#[test]
fn case_241_r3_view_compiler_control_flow_should_generate_an_if_block_using_pipes_in_its_condition() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 241);
}

#[test]
fn case_242_r3_view_compiler_control_flow_should_generate_an_if_block_with_an_aliased_expression() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 242);
}

#[test]
fn case_243_r3_view_compiler_control_flow_should_expose_the_alias_to_nested_conditional_blocks() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 243);
}

#[test]
fn case_244_r3_view_compiler_control_flow_should_expose_the_alias_to_nested_event_listeners() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 244);
}
