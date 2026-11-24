//! 1:1 port of `@angular/compiler-cli/test/compliance/codegen/codegen_compile_spec.ts`
//! (Shard 4/17: cases 105..=139 of 561).

#![allow(clippy::needless_raw_string_hashes)]
#[path = "conformance_ngtsc_main_cli/env.rs"]
mod env;

#[path = "conformance_ngtsc_main_cli/compliance_harness.rs"]
mod compliance_harness;

use compliance_harness::{ComplianceSuiteMode, run_compliance_test_by_index};

#[test]
fn case_105_r3_view_compiler_animations_should_generate_animate_enter_instructions_on_element_with() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 105);
}

#[test]
fn case_106_r3_view_compiler_animations_should_generate_animate_enter_instructions_on_element_with() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 106);
}

#[test]
fn case_107_r3_view_compiler_animations_should_generate_animate_enter_instructions_with_host_bindi() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 107);
}

#[test]
fn case_108_r3_view_compiler_animations_should_generate_animate_enter_instructions_with_host_bindi() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 108);
}

#[test]
fn case_109_r3_view_compiler_animations_should_generate_animate_enter_instructions_on_element_with() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 109);
}

#[test]
fn case_110_r3_view_compiler_animations_should_generate_animate_enter_instructions_on_element_with() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 110);
}

#[test]
fn case_111_r3_view_compiler_animations_should_generate_animate_leave_instructions_on_element_with() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 111);
}

#[test]
fn case_112_r3_view_compiler_animations_should_generate_animate_leave_instructions_on_element_with() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 112);
}

#[test]
fn case_113_r3_view_compiler_animations_should_generate_animate_leave_instructions_on_element_with() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 113);
}

#[test]
fn case_114_r3_view_compiler_animations_should_generate_animate_leave_instructions_with_host_bindi() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 114);
}

#[test]
fn case_115_r3_view_compiler_animations_should_generate_animate_leave_instructions_with_host_bindi() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 115);
}

#[test]
fn case_116_r3_view_compiler_animations_should_not_generate_animate_leave_when_using_animate_as_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 116);
}

#[test]
fn case_117_r3_view_compiler_any_should_strip_out_any_wrappers() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 117);
}

#[test]
fn case_118_r3_view_compiler_any_should_preserve_any_if_it_is_accessed_through_this() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 118);
}

#[test]
fn case_119_r3_view_compiler_hello_world_should_be_able_to_generate_the_hello_world_component() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 119);
}

#[test]
fn case_120_r3_view_compiler_interpolations_should_generate_a_correct_call_to_textinterpolatev_wit() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 120);
}

#[test]
fn case_121_r3_view_compiler_legacy_animations_should_not_register_any_attr_attributes_as_static_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 121);
}

#[test]
fn case_122_r3_view_compiler_legacy_animations_should_dedup_multiple_event_listeners() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 122);
}

#[test]
fn case_123_r3_view_compiler_nullish_coalescing_should_handle_nullish_coalescing_inside_interpolat() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 123);
}

#[test]
fn case_124_r3_view_compiler_nullish_coalescing_should_handle_nullish_coalescing_inside_property_b() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 124);
}

#[test]
fn case_125_r3_view_compiler_nullish_coalescing_should_handle_nullish_coalescing_inside_host_bindi() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 125);
}

#[test]
fn case_126_r3_view_compiler_nullish_coalescing_should_preserve_required_parentheses_for_nullish_c() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 126);
}

#[test]
fn case_127_r3_view_compiler_nullish_coalescing_should_preserve_required_parentheses_for_nullish_c() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 127);
}

#[test]
fn case_128_r3_view_compiler_safe_access_should_handle_safe_keyed_reads_inside_templates() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 128);
}

#[test]
fn case_129_r3_view_compiler_safe_access_should_handle_safe_keyed_reads_inside_templates_with_lega() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 129);
}

#[test]
fn case_130_r3_view_compiler_safe_access_should_handle_deep_safe_property_reads_inside_templates() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 130);
}

#[test]
fn case_131_r3_view_compiler_safe_access_should_handle_deep_safe_property_reads_inside_templates_w() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 131);
}

#[test]
fn case_132_r3_view_compiler_safe_access_should_handle_property_reads_requiring_temporary_variable() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 132);
}

#[test]
fn case_133_r3_view_compiler_safe_access_should_handle_property_reads_requiring_temporary_variable() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 133);
}

#[test]
fn case_134_r3_view_compiler_safe_access_should_handle_safe_method_calls_inside_templates() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 134);
}

#[test]
fn case_135_r3_view_compiler_safe_access_should_handle_safe_method_calls_inside_templates_with_leg() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 135);
}

#[test]
fn case_136_r3_view_compiler_safe_access_should_handle_safe_calls_inside_templates() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 136);
}

#[test]
fn case_137_r3_view_compiler_safe_access_should_handle_safe_calls_inside_templates_with_legacyopti() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 137);
}

#[test]
fn case_138_r3_view_compiler_safe_access_should_handle_non_null_assertions_after_a_safe_access() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 138);
}

#[test]
fn case_139_r3_view_compiler_safe_access_should_handle_non_null_assertions_after_a_safe_access_wit() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 139);
}
