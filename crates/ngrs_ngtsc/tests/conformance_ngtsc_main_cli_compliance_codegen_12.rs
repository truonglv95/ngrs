//! 1:1 port of `@angular/compiler-cli/test/compliance/codegen/codegen_compile_spec.ts`
//! (Shard 12/17: cases 385..=419 of 561).

#![allow(clippy::needless_raw_string_hashes)]
#[path = "conformance_ngtsc_main_cli/env.rs"]
mod env;

#[path = "conformance_ngtsc_main_cli/compliance_harness.rs"]
mod compliance_harness;

use compliance_harness::{ComplianceSuiteMode, run_compliance_test_by_index};

#[test]
fn case_385_r3_view_compiler_i18n_nested_nodes_should_support_interpolations_with_complex_expressi() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 385);
}

#[test]
fn case_386_r3_view_compiler_i18n_nested_nodes_should_handle_i18n_attributes_with_bindings_in_cont() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 386);
}

#[test]
fn case_387_r3_view_compiler_i18n_nested_nodes_should_handle_i18n_attributes_with_bindings_and_nes() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 387);
}

#[test]
fn case_388_r3_view_compiler_i18n_nested_nodes_should_handle_i18n_attributes_with_bindings_in_cont() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 388);
}

#[test]
fn case_389_r3_view_compiler_i18n_nested_nodes_should_handle_i18n_attributes_in_nested_templates() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 389);
}

#[test]
fn case_390_r3_view_compiler_i18n_nested_nodes_should_ignore_i18n_attributes_on_self_closing_tags() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 390);
}

#[test]
fn case_391_r3_view_compiler_i18n_nested_nodes_should_handle_i18n_context_in_nested_templates() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 391);
}

#[test]
fn case_392_r3_view_compiler_i18n_nested_nodes_should_handle_i18n_attribute_with_directives() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 392);
}

#[test]
fn case_393_r3_view_compiler_i18n_nested_nodes_should_generate_event_listeners_instructions_before() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 393);
}

#[test]
fn case_394_r3_view_compiler_i18n_nested_nodes_should_handle_ng_content_in_i18n_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 394);
}

#[test]
fn case_395_r3_view_compiler_i18n_nested_nodes_should_handle_ng_content_in_i18n_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 395);
}

#[test]
fn case_396_r3_view_compiler_i18n_nested_nodes_should_handle_ng_content_with_i18n_children() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 396);
}

#[test]
fn case_397_r3_view_compiler_i18n_nested_nodes_when_the_last_element_inside_an_i18n_block_has_i18n() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 397);
}

#[test]
fn case_398_r3_view_compiler_i18n_ng_container_ng_template_should_handle_single_translation_messag() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 398);
}

#[test]
fn case_399_r3_view_compiler_i18n_ng_container_ng_template_should_handle_single_translation_messag() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 399);
}

#[test]
fn case_400_r3_view_compiler_i18n_ng_container_ng_template_should_be_able_to_act_as_child_elements() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 400);
}

#[test]
fn case_401_r3_view_compiler_i18n_ng_container_ng_template_should_handle_icus_outside_of_translata() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 401);
}

#[test]
fn case_402_r3_view_compiler_i18n_ng_container_ng_template_should_correctly_propagate_i18n_context() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 402);
}

#[test]
fn case_403_r3_view_compiler_i18n_ng_container_ng_template_should_work_with_icus() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 403);
}

#[test]
fn case_404_r3_view_compiler_i18n_ng_container_ng_template_should_handle_self_closing_tags_as_cont() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 404);
}

#[test]
fn case_405_r3_view_compiler_i18n_ng_container_ng_template_should_not_emit_duplicate_i18n_consts_f() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 405);
}

#[test]
fn case_406_r3_view_compiler_i18n_ng_container_ng_template_should_generate_a_self_closing_containe() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 406);
}

#[test]
fn case_407_r3_view_compiler_i18n_ng_container_ng_template_should_not_generate_a_self_closing_cont() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 407);
}

#[test]
fn case_408_r3_view_compiler_i18n_ng_container_ng_template_should_handle_structural_directives() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 408);
}

#[test]
fn case_409_r3_view_compiler_i18n_ng_container_ng_template_should_handle_structural_directives_wit() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 409);
}

#[test]
fn case_410_r3_view_compiler_i18n_ng_container_ng_template_should_handle_templates_in_sibling_i18n() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 410);
}

#[test]
fn case_411_r3_view_compiler_i18n_self_closing_i18n_instructions_should_be_generated_with_text_onl() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 411);
}

#[test]
fn case_412_r3_view_compiler_i18n_self_closing_i18n_instructions_should_be_generated_for_icu_only() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 412);
}

#[test]
fn case_413_r3_view_compiler_i18n_self_closing_i18n_instructions_should_be_generated_within_ng_con() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 413);
}

#[test]
fn case_414_r3_view_compiler_i18n_self_closing_i18n_instructions_should_not_be_generated_in_case_w() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 414);
}

#[test]
fn case_415_r3_view_compiler_i18n_whitespace_preserving_mode_should_keep_inner_content_of_i18n_blo() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 415);
}

#[test]
fn case_416_r3_view_compiler_input_outputs_should_declare_inputs_outputs_on_a_component() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 416);
}

#[test]
fn case_417_r3_view_compiler_input_outputs_should_declare_inputs_outputs_on_a_directive() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 417);
}

#[test]
fn case_418_r3_view_compiler_let_should_create_a_simple_let_declaration() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 418);
}

#[test]
fn case_419_r3_view_compiler_let_should_create_multiple_let_declarations_that_depend_on_each_other() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 419);
}
