//! 1:1 port of `@angular/compiler-cli/test/compliance/codegen/codegen_compile_spec.ts`
//! (Shard 13/17: cases 420..=454 of 561).

#![allow(clippy::needless_raw_string_hashes)]
#[path = "conformance_ngtsc_main_cli/env.rs"]
mod env;

#[path = "conformance_ngtsc_main_cli/compliance_harness.rs"]
mod compliance_harness;

use compliance_harness::{ComplianceSuiteMode, run_compliance_test_by_index};

#[test]
fn case_420_r3_view_compiler_let_should_create_a_let_using_a_pipe() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 420);
}

#[test]
fn case_421_r3_view_compiler_let_should_be_able_to_use_let_declarations_in_event_listeners() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 421);
}

#[test]
fn case_422_r3_view_compiler_let_should_be_able_to_use_let_declarations_in_child_views() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 422);
}

#[test]
fn case_423_r3_view_compiler_let_should_share_let_declarations_between_parent_and_child_views() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 423);
}

#[test]
fn case_424_r3_view_compiler_let_should_be_able_to_use_let_declarations_in_event_listeners_inside() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 424);
}

#[test]
fn case_425_r3_view_compiler_let_should_be_able_to_use_local_references_in_let_declarations() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 425);
}

#[test]
fn case_426_r3_view_compiler_let_should_be_able_to_use_forward_references_defined_after_the_let_de() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 426);
}

#[test]
fn case_427_r3_view_compiler_let_should_be_able_to_use_for_loop_variables_in_let_declarations() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 427);
}

#[test]
fn case_428_r3_view_compiler_let_should_transform_an_invalid_let_reference_to_a_placeholder() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 428);
}

#[test]
fn case_429_r3_view_compiler_let_should_remove_a_single_unused_let_declaration() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 429);
}

#[test]
fn case_430_r3_view_compiler_let_should_remove_a_chain_of_unused_let_declarations() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 430);
}

#[test]
fn case_431_r3_view_compiler_let_should_remove_only_the_unused_let_declarations_from_the_middle_of() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 431);
}

#[test]
fn case_432_r3_view_compiler_let_should_not_remove_let_declarations_that_are_only_used_in_an_event() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 432);
}

#[test]
fn case_433_r3_view_compiler_let_should_not_remove_let_declarations_that_are_only_used_in_a_child() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 433);
}

#[test]
fn case_434_r3_view_compiler_let_should_give_precedence_to_local_let_definition_over_one_from_a_pa() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 434);
}

#[test]
fn case_435_r3_view_compiler_let_should_not_optimize_away_declarelet_if_expression_is_using_a_pipe() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 435);
}

#[test]
fn case_436_r3_view_compiler_let_should_handle_an_let_used_only_directly_inside_i18n() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 436);
}

#[test]
fn case_437_r3_view_compiler_let_should_handle_an_let_referenced_inside_a_child_view_inside_i18n() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 437);
}

#[test]
fn case_438_r3_view_compiler_let_should_handle_an_let_referenced_inside_i18n_and_in_a_child_view() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 438);
}

#[test]
fn case_439_r3_view_compiler_let_should_handle_an_let_preceded_by_an_element_with_i18n() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 439);
}

#[test]
fn case_440_r3_view_compiler_listener_should_create_listener_instruction_on_element() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 440);
}

#[test]
fn case_441_r3_view_compiler_listener_should_create_listener_instruction_on_other_components() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 441);
}

#[test]
fn case_442_r3_view_compiler_listener_should_create_multiple_listener_instructions_that_share_a_vi() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 442);
}

#[test]
fn case_443_r3_view_compiler_listener_local_refs_in_listeners_defined_before_the_local_refs() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 443);
}

#[test]
fn case_444_r3_view_compiler_listener_should_chain_multiple_listeners_on_the_same_element() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 444);
}

#[test]
fn case_445_r3_view_compiler_listener_should_chain_multiple_listeners_across_elements() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 445);
}

#[test]
fn case_446_r3_view_compiler_listener_should_chain_multiple_listeners_on_the_same_template() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 446);
}

#[test]
fn case_447_r3_view_compiler_listener_should_not_generate_the_event_argument_if_it_is_not_being_us() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 447);
}

#[test]
fn case_448_r3_view_compiler_listener_should_not_generate_the_event_argument_if_it_is_not_being_us() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 448);
}

#[test]
fn case_449_r3_view_compiler_listener_should_generate_the_event_argument_if_it_is_being_used_in_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 449);
}

#[test]
fn case_450_r3_view_compiler_listener_should_generate_host_listeners_for_a_decorator_on_a_property() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 450);
}

#[test]
fn case_451_r3_view_compiler_listener_should_assume_event_is_referring_to_the_event_variable_in_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 451);
}

#[test]
fn case_452_r3_view_compiler_listener_should_preserve_accesses_to_event_if_it_is_done_through_this() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 452);
}

#[test]
fn case_453_r3_view_compiler_listener_should_not_assume_that_event_is_referring_to_an_event_object() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 453);
}

#[test]
fn case_454_r3_view_compiler_listener_should_assume_event_is_referring_to_the_event_variable_in_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 454);
}
