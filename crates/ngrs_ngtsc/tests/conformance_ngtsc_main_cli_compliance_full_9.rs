//! 1:1 port of `@angular/compiler-cli/test/compliance/full/full_compile_spec.ts`
//! (Shard 9/11: cases 480..=539 of 620).

#![allow(clippy::needless_raw_string_hashes)]
#[path = "conformance_ngtsc_main_cli/env.rs"]
mod env;

#[path = "conformance_ngtsc_main_cli/compliance_harness.rs"]
mod compliance_harness;

use compliance_harness::{ComplianceSuiteMode, run_compliance_test_by_index};

#[test]
fn case_480_r3_view_compiler_listener_should_not_assume_that_event_is_referring_to_an_event_object() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 480);
}

#[test]
fn case_481_r3_view_compiler_listener_should_assume_event_is_referring_to_the_event_variable_in_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 481);
}

#[test]
fn case_482_r3_view_compiler_listener_should_preserve_accesses_to_event_if_it_is_done_through_this() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 482);
}

#[test]
fn case_483_r3_view_compiler_listener_should_generate_the_view_restoration_statements_if_a_keyed_w() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 483);
}

#[test]
fn case_484_r3_view_compiler_listener_should_reference_correct_context_in_listener_inside_embedded() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 484);
}

#[test]
fn case_485_r3_view_compiler_listener_should_generate_a_simple_two_way_binding() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 485);
}

#[test]
fn case_486_r3_view_compiler_listener_should_generate_a_nested_two_way_binding() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 486);
}

#[test]
fn case_487_r3_view_compiler_listener_should_generate_listener_with_multiple_statements() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 487);
}

#[test]
fn case_488_r3_view_compiler_listener_should_maintain_the_binding_order_between_plain_listeners_an() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 488);
}

#[test]
fn case_489_r3_view_compiler_listener_should_generate_a_two_way_binding_to_a_for_loop_variable_tha() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 489);
}

#[test]
fn case_490_r3_view_compiler_listener_should_generate_a_two_way_binding_to_a_any_expression() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 490);
}

#[test]
fn case_491_r3_view_compiler_listener_should_not_generate_restore_reset_view_when_listener_does_no() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 491);
}

#[test]
fn case_492_r3_view_compiler_providers_should_emit_the_providersfeature_feature_when_providers_and() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 492);
}

#[test]
fn case_493_r3_view_compiler_providers_should_emit_the_providersfeature_feature_when_providers_onl() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 493);
}

#[test]
fn case_494_r3_view_compiler_providers_should_emit_the_providersfeature_feature_when_viewproviders() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 494);
}

#[test]
fn case_495_r3_view_compiler_providers_should_not_emit_the_providersfeature_feature_when_no_provid() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 495);
}

#[test]
fn case_496_r3_view_compiler_styling_binding_slots_should_count_only_non_style_and_non_class_host() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 496);
}

#[test]
fn case_497_r3_view_compiler_styling_binding_slots_should_count_only_non_style_and_non_class_host() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 497);
}

#[test]
fn case_498_r3_view_compiler_styling_binding_slots_should_generate_the_correct_amount_of_host_bind() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 498);
}

#[test]
fn case_499_r3_view_compiler_styling_chaining_should_chain_classprop_instruction_calls() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 499);
}

#[test]
fn case_500_r3_view_compiler_styling_chaining_should_chain_styleprop_instruction_calls() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 500);
}

#[test]
fn case_501_r3_view_compiler_styling_chaining_should_chain_mixed_styleprop_and_classprop_calls() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 501);
}

#[test]
fn case_502_r3_view_compiler_styling_chaining_should_chain_style_interpolations_of_the_same_kind() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 502);
}

#[test]
fn case_503_r3_view_compiler_styling_chaining_should_chain_style_interpolations_of_multiple_kinds() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 503);
}

#[test]
fn case_504_r3_view_compiler_styling_chaining_should_break_into_multiple_chains_if_there_are_other() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 504);
}

#[test]
fn case_505_r3_view_compiler_styling_chaining_should_break_into_multiple_chains_if_there_are_other() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 505);
}

#[test]
fn case_506_r3_view_compiler_styling_chaining_should_chain_styling_instructions_inside_host_bindin() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 506);
}

#[test]
fn case_507_r3_view_compiler_styling_class_bindings_should_create_class_styling_instructions_on_th() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 507);
}

#[test]
fn case_508_r3_view_compiler_styling_class_bindings_should_place_initial_multi_singular_and_applic() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 508);
}

#[test]
fn case_509_r3_view_compiler_styling_class_bindings_should_not_generate_the_styling_apply_instruct() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 509);
}

#[test]
fn case_510_r3_view_compiler_styling_class_bindings_should_not_create_instructions_for_empty_class() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 510);
}

#[test]
fn case_511_r3_view_compiler_styling_class_bindings_should_support_class_bindings_on_structural_el() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 511);
}

#[test]
fn case_512_r3_view_compiler_styling_class_bindings_should_handle_class_that_shares_its_name_with() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 512);
}

#[test]
fn case_513_r3_view_compiler_styling_class_bindings_should_handle_bindings_to_classes_with_special() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 513);
}

#[test]
fn case_514_r3_view_compiler_styling_class_bindings_should_handle_bindings_to_classes_with_special() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 514);
}

#[test]
fn case_515_r3_view_compiler_styling_component_animations_should_pass_in_the_component_metadata_an() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 515);
}

#[test]
fn case_516_r3_view_compiler_styling_component_animations_should_include_animations_even_if_the_pr() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 516);
}

#[test]
fn case_517_r3_view_compiler_styling_component_animations_should_generate_any_animation_triggers_i() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 517);
}

#[test]
fn case_518_r3_view_compiler_styling_component_animations_should_generate_animation_listeners() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 518);
}

#[test]
fn case_519_r3_view_compiler_styling_component_animations_should_generate_animation_host_binding_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 519);
}

#[test]
fn case_520_r3_view_compiler_styling_component_styles_should_pass_in_the_component_metadata_styles() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 520);
}

#[test]
fn case_521_r3_view_compiler_styling_component_styles_should_pass_in_the_component_metadata_styles() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 521);
}

#[test]
fn case_522_r3_view_compiler_styling_component_styles_should_pass_in_styles_but_skip_shimming_the() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 522);
}

#[test]
fn case_523_r3_view_compiler_styling_component_styles_should_pass_in_the_component_metadata_styles() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 523);
}

#[test]
fn case_524_r3_view_compiler_styling_component_styles_should_emit_external_runtime_styles_componen() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 524);
}

#[test]
fn case_525_r3_view_compiler_styling_host_bindings_should_generate_style_class_instructions_for_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 525);
}

#[test]
fn case_526_r3_view_compiler_styling_host_bindings_should_generate_style_class_instructions_for_mu() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 526);
}

#[test]
fn case_527_r3_view_compiler_styling_host_bindings_should_generate_override_instructions_for_only() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 527);
}

#[test]
fn case_528_r3_view_compiler_styling_host_bindings_should_support_class_interpolation() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 528);
}

#[test]
fn case_529_r3_view_compiler_styling_host_bindings_should_support_style_interpolation() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 529);
}

#[test]
fn case_530_r3_view_compiler_styling_host_bindings_should_generate_styling_instructions_for_multip() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 530);
}

#[test]
fn case_531_r3_view_compiler_styling_host_bindings_should_not_mangle_css_custom_property_names() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 531);
}

#[test]
fn case_532_r3_view_compiler_styling_interpolations_should_generate_the_proper_update_instructions() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 532);
}

#[test]
fn case_533_r3_view_compiler_styling_interpolations_should_generate_the_proper_update_instructions() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 533);
}

#[test]
fn case_534_r3_view_compiler_styling_interpolations_should_generate_update_instructions_for_interp() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 534);
}

#[test]
fn case_535_r3_view_compiler_styling_interpolations_should_generate_update_instructions_for_interp() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 535);
}

#[test]
fn case_536_r3_view_compiler_styling_interpolations_should_generate_update_instructions_for_interp() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 536);
}

#[test]
fn case_537_r3_view_compiler_styling_invalid_should_throw_for_interpolations_inside_individual_cla() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 537);
}

#[test]
fn case_538_r3_view_compiler_styling_mixed_style_and_class_should_split_style_and_class_bindings_i() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 538);
}

#[test]
fn case_539_r3_view_compiler_styling_mixed_style_and_class_should_stamp_out_pipe_definitions_in_th() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 539);
}
