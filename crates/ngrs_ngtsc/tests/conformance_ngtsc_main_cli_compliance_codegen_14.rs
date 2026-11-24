//! 1:1 port of `@angular/compiler-cli/test/compliance/codegen/codegen_compile_spec.ts`
//! (Shard 14/17: cases 455..=489 of 561).

#![allow(clippy::needless_raw_string_hashes)]
#[path = "conformance_ngtsc_main_cli/env.rs"]
mod env;

#[path = "conformance_ngtsc_main_cli/compliance_harness.rs"]
mod compliance_harness;

use compliance_harness::{ComplianceSuiteMode, run_compliance_test_by_index};

#[test]
fn case_455_r3_view_compiler_listener_should_preserve_accesses_to_event_if_it_is_done_through_this() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 455);
}

#[test]
fn case_456_r3_view_compiler_listener_should_generate_the_view_restoration_statements_if_a_keyed_w() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 456);
}

#[test]
fn case_457_r3_view_compiler_listener_should_reference_correct_context_in_listener_inside_embedded() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 457);
}

#[test]
fn case_458_r3_view_compiler_listener_should_generate_a_simple_two_way_binding() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 458);
}

#[test]
fn case_459_r3_view_compiler_listener_should_generate_a_nested_two_way_binding() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 459);
}

#[test]
fn case_460_r3_view_compiler_listener_should_generate_listener_with_multiple_statements() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 460);
}

#[test]
fn case_461_r3_view_compiler_listener_should_maintain_the_binding_order_between_plain_listeners_an() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 461);
}

#[test]
fn case_462_r3_view_compiler_listener_should_generate_a_two_way_binding_to_a_for_loop_variable_tha() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 462);
}

#[test]
fn case_463_r3_view_compiler_listener_should_generate_a_two_way_binding_to_a_any_expression() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 463);
}

#[test]
fn case_464_r3_view_compiler_listener_should_not_generate_restore_reset_view_when_listener_does_no() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 464);
}

#[test]
fn case_465_r3_view_compiler_providers_should_emit_the_providersfeature_feature_when_providers_and() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 465);
}

#[test]
fn case_466_r3_view_compiler_providers_should_emit_the_providersfeature_feature_when_providers_onl() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 466);
}

#[test]
fn case_467_r3_view_compiler_providers_should_emit_the_providersfeature_feature_when_viewproviders() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 467);
}

#[test]
fn case_468_r3_view_compiler_providers_should_not_emit_the_providersfeature_feature_when_no_provid() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 468);
}

#[test]
fn case_469_r3_view_compiler_styling_binding_slots_should_count_only_non_style_and_non_class_host() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 469);
}

#[test]
fn case_470_r3_view_compiler_styling_binding_slots_should_count_only_non_style_and_non_class_host() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 470);
}

#[test]
fn case_471_r3_view_compiler_styling_binding_slots_should_generate_the_correct_amount_of_host_bind() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 471);
}

#[test]
fn case_472_r3_view_compiler_styling_chaining_should_chain_classprop_instruction_calls() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 472);
}

#[test]
fn case_473_r3_view_compiler_styling_chaining_should_chain_styleprop_instruction_calls() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 473);
}

#[test]
fn case_474_r3_view_compiler_styling_chaining_should_chain_mixed_styleprop_and_classprop_calls() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 474);
}

#[test]
fn case_475_r3_view_compiler_styling_chaining_should_chain_style_interpolations_of_the_same_kind() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 475);
}

#[test]
fn case_476_r3_view_compiler_styling_chaining_should_chain_style_interpolations_of_multiple_kinds() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 476);
}

#[test]
fn case_477_r3_view_compiler_styling_chaining_should_break_into_multiple_chains_if_there_are_other() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 477);
}

#[test]
fn case_478_r3_view_compiler_styling_chaining_should_break_into_multiple_chains_if_there_are_other() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 478);
}

#[test]
fn case_479_r3_view_compiler_styling_chaining_should_chain_styling_instructions_inside_host_bindin() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 479);
}

#[test]
fn case_480_r3_view_compiler_styling_class_bindings_should_create_class_styling_instructions_on_th() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 480);
}

#[test]
fn case_481_r3_view_compiler_styling_class_bindings_should_place_initial_multi_singular_and_applic() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 481);
}

#[test]
fn case_482_r3_view_compiler_styling_class_bindings_should_not_generate_the_styling_apply_instruct() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 482);
}

#[test]
fn case_483_r3_view_compiler_styling_class_bindings_should_not_create_instructions_for_empty_class() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 483);
}

#[test]
fn case_484_r3_view_compiler_styling_class_bindings_should_support_class_bindings_on_structural_el() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 484);
}

#[test]
fn case_485_r3_view_compiler_styling_class_bindings_should_handle_class_that_shares_its_name_with() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 485);
}

#[test]
fn case_486_r3_view_compiler_styling_class_bindings_should_handle_bindings_to_classes_with_special() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 486);
}

#[test]
fn case_487_r3_view_compiler_styling_class_bindings_should_handle_bindings_to_classes_with_special() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 487);
}

#[test]
fn case_488_r3_view_compiler_styling_component_animations_should_pass_in_the_component_metadata_an() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 488);
}

#[test]
fn case_489_r3_view_compiler_styling_component_animations_should_include_animations_even_if_the_pr() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 489);
}
