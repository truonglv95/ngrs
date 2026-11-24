//! 1:1 port of `@angular/compiler-cli/test/compliance/codegen/codegen_compile_spec.ts`
//! (Shard 15/17: cases 490..=524 of 561).

#![allow(clippy::needless_raw_string_hashes)]
#[path = "conformance_ngtsc_main_cli/env.rs"]
mod env;

#[path = "conformance_ngtsc_main_cli/compliance_harness.rs"]
mod compliance_harness;

use compliance_harness::{ComplianceSuiteMode, run_compliance_test_by_index};

#[test]
fn case_490_r3_view_compiler_styling_component_animations_should_generate_any_animation_triggers_i() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 490);
}

#[test]
fn case_491_r3_view_compiler_styling_component_animations_should_generate_animation_listeners() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 491);
}

#[test]
fn case_492_r3_view_compiler_styling_component_animations_should_generate_animation_host_binding_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 492);
}

#[test]
fn case_493_r3_view_compiler_styling_component_styles_should_pass_in_the_component_metadata_styles() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 493);
}

#[test]
fn case_494_r3_view_compiler_styling_component_styles_should_pass_in_the_component_metadata_styles() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 494);
}

#[test]
fn case_495_r3_view_compiler_styling_component_styles_should_pass_in_styles_but_skip_shimming_the() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 495);
}

#[test]
fn case_496_r3_view_compiler_styling_component_styles_should_pass_in_the_component_metadata_styles() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 496);
}

#[test]
fn case_497_r3_view_compiler_styling_host_bindings_should_generate_style_class_instructions_for_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 497);
}

#[test]
fn case_498_r3_view_compiler_styling_host_bindings_should_generate_style_class_instructions_for_mu() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 498);
}

#[test]
fn case_499_r3_view_compiler_styling_host_bindings_should_generate_override_instructions_for_only() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 499);
}

#[test]
fn case_500_r3_view_compiler_styling_host_bindings_should_support_class_interpolation() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 500);
}

#[test]
fn case_501_r3_view_compiler_styling_host_bindings_should_support_style_interpolation() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 501);
}

#[test]
fn case_502_r3_view_compiler_styling_host_bindings_should_generate_styling_instructions_for_multip() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 502);
}

#[test]
fn case_503_r3_view_compiler_styling_host_bindings_should_not_mangle_css_custom_property_names() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 503);
}

#[test]
fn case_504_r3_view_compiler_styling_interpolations_should_generate_the_proper_update_instructions() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 504);
}

#[test]
fn case_505_r3_view_compiler_styling_interpolations_should_generate_the_proper_update_instructions() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 505);
}

#[test]
fn case_506_r3_view_compiler_styling_interpolations_should_generate_update_instructions_for_interp() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 506);
}

#[test]
fn case_507_r3_view_compiler_styling_interpolations_should_generate_update_instructions_for_interp() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 507);
}

#[test]
fn case_508_r3_view_compiler_styling_interpolations_should_generate_update_instructions_for_interp() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 508);
}

#[test]
fn case_509_r3_view_compiler_styling_mixed_style_and_class_should_split_style_and_class_bindings_i() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 509);
}

#[test]
fn case_510_r3_view_compiler_styling_mixed_style_and_class_should_stamp_out_pipe_definitions_in_th() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 510);
}

#[test]
fn case_511_r3_view_compiler_styling_mixed_style_and_class_should_properly_offset_multiple_style_p() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 511);
}

#[test]
fn case_512_r3_view_compiler_styling_mixed_style_and_class_should_always_generate_advance_statemen() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 512);
}

#[test]
fn case_513_r3_view_compiler_styling_style_bindings_should_create_style_instructions_on_the_elemen() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 513);
}

#[test]
fn case_514_r3_view_compiler_styling_style_bindings_should_correctly_count_the_total_slots_require() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 514);
}

#[test]
fn case_515_r3_view_compiler_styling_style_bindings_should_place_initial_multi_singular_and_applic() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 515);
}

#[test]
fn case_516_r3_view_compiler_styling_style_bindings_should_assign_a_sanitizer_instance_to_the_elem() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 516);
}

#[test]
fn case_517_r3_view_compiler_styling_style_bindings_should_support_style_foo_suffix_style_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 517);
}

#[test]
fn case_518_r3_view_compiler_styling_style_bindings_should_not_create_instructions_for_empty_style() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 518);
}

#[test]
fn case_519_r3_view_compiler_styling_style_bindings_should_support_style_bindings_with_a_colon_at() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 519);
}

#[test]
fn case_520_r3_view_compiler_styling_style_bindings_should_handle_duplicate_style_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 520);
}

#[test]
fn case_521_r3_view_compiler_styling_style_bindings_should_not_mangle_css_custom_property_names() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 521);
}

#[test]
fn case_522_r3_view_compiler_template_should_correctly_bind_to_context_in_nested_template() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 522);
}

#[test]
fn case_523_r3_view_compiler_template_should_correctly_bind_to_context_in_nested_template_with_man() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 523);
}

#[test]
fn case_524_r3_view_compiler_template_should_correctly_bind_to_implicit_receiver_in_template() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 524);
}
