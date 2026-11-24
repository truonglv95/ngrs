//! 1:1 port of `@angular/compiler-cli/test/compliance/full/full_compile_spec.ts`
//! (Shard 8/11: cases 420..=479 of 620).

#![allow(clippy::needless_raw_string_hashes)]
#[path = "conformance_ngtsc_main_cli/env.rs"]
mod env;

#[path = "conformance_ngtsc_main_cli/compliance_harness.rs"]
mod compliance_harness;

use compliance_harness::{ComplianceSuiteMode, run_compliance_test_by_index};

#[test]
fn case_420_r3_view_compiler_i18n_nested_nodes_should_handle_ng_content_in_i18n_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 420);
}

#[test]
fn case_421_r3_view_compiler_i18n_nested_nodes_should_handle_ng_content_with_i18n_children() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 421);
}

#[test]
fn case_422_r3_view_compiler_i18n_nested_nodes_when_the_last_element_inside_an_i18n_block_has_i18n() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 422);
}

#[test]
fn case_423_r3_view_compiler_i18n_ng_container_ng_template_should_handle_single_translation_messag() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 423);
}

#[test]
fn case_424_r3_view_compiler_i18n_ng_container_ng_template_should_handle_single_translation_messag() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 424);
}

#[test]
fn case_425_r3_view_compiler_i18n_ng_container_ng_template_should_be_able_to_act_as_child_elements() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 425);
}

#[test]
fn case_426_r3_view_compiler_i18n_ng_container_ng_template_should_handle_icus_outside_of_translata() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 426);
}

#[test]
fn case_427_r3_view_compiler_i18n_ng_container_ng_template_should_correctly_propagate_i18n_context() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 427);
}

#[test]
fn case_428_r3_view_compiler_i18n_ng_container_ng_template_should_work_with_icus() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 428);
}

#[test]
fn case_429_r3_view_compiler_i18n_ng_container_ng_template_should_handle_self_closing_tags_as_cont() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 429);
}

#[test]
fn case_430_r3_view_compiler_i18n_ng_container_ng_template_should_not_emit_duplicate_i18n_consts_f() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 430);
}

#[test]
fn case_431_r3_view_compiler_i18n_ng_container_ng_template_should_not_emit_duplicate_i18n_consts_f() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 431);
}

#[test]
fn case_432_r3_view_compiler_i18n_ng_container_ng_template_should_generate_a_self_closing_containe() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 432);
}

#[test]
fn case_433_r3_view_compiler_i18n_ng_container_ng_template_should_not_generate_a_self_closing_cont() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 433);
}

#[test]
fn case_434_r3_view_compiler_i18n_ng_container_ng_template_should_handle_structural_directives() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 434);
}

#[test]
fn case_435_r3_view_compiler_i18n_ng_container_ng_template_should_handle_structural_directives_wit() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 435);
}

#[test]
fn case_436_r3_view_compiler_i18n_ng_container_ng_template_should_handle_templates_in_sibling_i18n() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 436);
}

#[test]
fn case_437_r3_view_compiler_i18n_self_closing_i18n_instructions_should_be_generated_with_text_onl() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 437);
}

#[test]
fn case_438_r3_view_compiler_i18n_self_closing_i18n_instructions_should_be_generated_for_icu_only() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 438);
}

#[test]
fn case_439_r3_view_compiler_i18n_self_closing_i18n_instructions_should_be_generated_within_ng_con() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 439);
}

#[test]
fn case_440_r3_view_compiler_i18n_self_closing_i18n_instructions_should_not_be_generated_in_case_w() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 440);
}

#[test]
fn case_441_r3_view_compiler_i18n_whitespace_preserving_mode_should_keep_inner_content_of_i18n_blo() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 441);
}

#[test]
fn case_442_r3_view_compiler_input_outputs_should_declare_inputs_outputs_on_a_component() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 442);
}

#[test]
fn case_443_r3_view_compiler_input_outputs_should_declare_inputs_outputs_on_a_directive() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 443);
}

#[test]
fn case_444_r3_view_compiler_input_outputs_should_declare_inputs_with_transform_functions() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 444);
}

#[test]
fn case_445_r3_view_compiler_let_should_create_a_simple_let_declaration() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 445);
}

#[test]
fn case_446_r3_view_compiler_let_should_create_multiple_let_declarations_that_depend_on_each_other() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 446);
}

#[test]
fn case_447_r3_view_compiler_let_should_create_a_let_using_a_pipe() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 447);
}

#[test]
fn case_448_r3_view_compiler_let_should_be_able_to_use_let_declarations_in_event_listeners() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 448);
}

#[test]
fn case_449_r3_view_compiler_let_should_be_able_to_use_let_declarations_in_child_views() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 449);
}

#[test]
fn case_450_r3_view_compiler_let_should_share_let_declarations_between_parent_and_child_views() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 450);
}

#[test]
fn case_451_r3_view_compiler_let_should_be_able_to_use_let_declarations_in_event_listeners_inside() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 451);
}

#[test]
fn case_452_r3_view_compiler_let_should_be_able_to_use_local_references_in_let_declarations() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 452);
}

#[test]
fn case_453_r3_view_compiler_let_should_be_able_to_use_forward_references_defined_after_the_let_de() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 453);
}

#[test]
fn case_454_r3_view_compiler_let_should_be_able_to_use_for_loop_variables_in_let_declarations() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 454);
}

#[test]
fn case_455_r3_view_compiler_let_should_transform_an_invalid_let_reference_to_a_placeholder() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 455);
}

#[test]
fn case_456_r3_view_compiler_let_should_remove_a_single_unused_let_declaration() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 456);
}

#[test]
fn case_457_r3_view_compiler_let_should_remove_a_chain_of_unused_let_declarations() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 457);
}

#[test]
fn case_458_r3_view_compiler_let_should_remove_only_the_unused_let_declarations_from_the_middle_of() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 458);
}

#[test]
fn case_459_r3_view_compiler_let_should_not_remove_let_declarations_that_are_only_used_in_an_event() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 459);
}

#[test]
fn case_460_r3_view_compiler_let_should_not_remove_let_declarations_that_are_only_used_in_a_child() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 460);
}

#[test]
fn case_461_r3_view_compiler_let_should_give_precedence_to_local_let_definition_over_one_from_a_pa() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 461);
}

#[test]
fn case_462_r3_view_compiler_let_should_not_optimize_away_declarelet_if_expression_is_using_a_pipe() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 462);
}

#[test]
fn case_463_r3_view_compiler_let_should_handle_an_let_used_only_directly_inside_i18n() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 463);
}

#[test]
fn case_464_r3_view_compiler_let_should_handle_an_let_referenced_inside_a_child_view_inside_i18n() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 464);
}

#[test]
fn case_465_r3_view_compiler_let_should_handle_an_let_referenced_inside_i18n_and_in_a_child_view() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 465);
}

#[test]
fn case_466_r3_view_compiler_let_should_handle_an_let_preceded_by_an_element_with_i18n() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 466);
}

#[test]
fn case_467_r3_view_compiler_listener_should_create_listener_instruction_on_element() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 467);
}

#[test]
fn case_468_r3_view_compiler_listener_should_create_listener_instruction_on_other_components() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 468);
}

#[test]
fn case_469_r3_view_compiler_listener_should_create_multiple_listener_instructions_that_share_a_vi() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 469);
}

#[test]
fn case_470_r3_view_compiler_listener_local_refs_in_listeners_defined_before_the_local_refs() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 470);
}

#[test]
fn case_471_r3_view_compiler_listener_should_chain_multiple_listeners_on_the_same_element() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 471);
}

#[test]
fn case_472_r3_view_compiler_listener_should_chain_multiple_listeners_across_elements() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 472);
}

#[test]
fn case_473_r3_view_compiler_listener_should_chain_multiple_listeners_on_the_same_template() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 473);
}

#[test]
fn case_474_r3_view_compiler_listener_should_not_generate_the_event_argument_if_it_is_not_being_us() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 474);
}

#[test]
fn case_475_r3_view_compiler_listener_should_not_generate_the_event_argument_if_it_is_not_being_us() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 475);
}

#[test]
fn case_476_r3_view_compiler_listener_should_generate_the_event_argument_if_it_is_being_used_in_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 476);
}

#[test]
fn case_477_r3_view_compiler_listener_should_generate_host_listeners_for_a_decorator_on_a_property() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 477);
}

#[test]
fn case_478_r3_view_compiler_listener_should_assume_event_is_referring_to_the_event_variable_in_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 478);
}

#[test]
fn case_479_r3_view_compiler_listener_should_preserve_accesses_to_event_if_it_is_done_through_this() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 479);
}
