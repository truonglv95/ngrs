//! 1:1 port of `@angular/compiler-cli/test/compliance/codegen/codegen_compile_spec.ts`
//! (Shard 11/17: cases 350..=384 of 561).

#![allow(clippy::needless_raw_string_hashes)]
#[path = "conformance_ngtsc_main_cli/env.rs"]
mod env;

#[path = "conformance_ngtsc_main_cli/compliance_harness.rs"]
mod compliance_harness;

use compliance_harness::{ComplianceSuiteMode, run_compliance_test_by_index};

#[test]
fn case_350_r3_view_compiler_i18n_element_attributes_should_correctly_bind_to_context_in_nested_te() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 350);
}

#[test]
fn case_351_r3_view_compiler_i18n_element_attributes_should_support_complex_expressions_in_interpo() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 351);
}

#[test]
fn case_352_r3_view_compiler_i18n_element_attributes_should_support_complex_expressions_in_interpo() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 352);
}

#[test]
fn case_353_r3_view_compiler_i18n_element_attributes_should_work_correctly_when_placed_on_i18n_roo() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 353);
}

#[test]
fn case_354_r3_view_compiler_i18n_element_attributes_should_sanitize_ids_and_generate_proper_varia() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 354);
}

#[test]
fn case_355_r3_view_compiler_i18n_icu_logic_should_handle_single_icus() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 355);
}

#[test]
fn case_356_r3_view_compiler_i18n_icu_logic_should_properly_escape_quotes_in_content() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 356);
}

#[test]
fn case_357_r3_view_compiler_i18n_icu_logic_should_support_icu_only_templates() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 357);
}

#[test]
fn case_358_r3_view_compiler_i18n_icu_logic_should_generate_i18n_instructions_for_icus_generated_o() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 358);
}

#[test]
fn case_359_r3_view_compiler_i18n_icu_logic_should_handle_icus_with_html() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 359);
}

#[test]
fn case_360_r3_view_compiler_i18n_icu_logic_should_handle_icus_with_expressions() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 360);
}

#[test]
fn case_361_r3_view_compiler_i18n_icu_logic_should_handle_multiple_icus_in_one_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 361);
}

#[test]
fn case_362_r3_view_compiler_i18n_icu_logic_should_handle_multiple_icus_that_share_same_placeholde() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 362);
}

#[test]
fn case_363_r3_view_compiler_i18n_icu_logic_should_handle_nested_icus() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 363);
}

#[test]
fn case_364_r3_view_compiler_i18n_icu_logic_nested_with_interpolations_in_other_blocks() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 364);
}

#[test]
fn case_365_r3_view_compiler_i18n_icu_logic_should_handle_icus_in_different_contexts() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 365);
}

#[test]
fn case_366_r3_view_compiler_i18n_icu_logic_should_handle_icus_with_interpolations() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 366);
}

#[test]
fn case_367_r3_view_compiler_i18n_icu_logic_should_handle_icus_with_named_interpolations() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 367);
}

#[test]
fn case_368_r3_view_compiler_i18n_icu_logic_should_attach_metadata_in_case_an_icu_represents_the_w() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 368);
}

#[test]
fn case_369_r3_view_compiler_i18n_icu_logic_should_produce_proper_messages_when_select_or_plural_k() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 369);
}

#[test]
fn case_370_r3_view_compiler_i18n_icu_logic_should_handle_icus_with_element_tags_as_the_root_messa() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 370);
}

#[test]
fn case_371_r3_view_compiler_i18n_icu_logic_should_handles_icus_with_html_content_that_has_interpo() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 371);
}

#[test]
fn case_372_r3_view_compiler_i18n_line_ending_normalization_should_normalize_line_breaks_for_non_l() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 372);
}

#[test]
fn case_373_r3_view_compiler_i18n_line_ending_normalization_should_normalize_line_breaks_for_non_l() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 373);
}

#[test]
fn case_374_r3_view_compiler_i18n_line_ending_normalization_should_normalize_line_breaks_for_non_l() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 374);
}

#[test]
fn case_375_r3_view_compiler_i18n_line_ending_normalization_should_normalize_line_breaks_for_non_l() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 375);
}

#[test]
fn case_376_r3_view_compiler_i18n_localize_legacy_message_ids_should_not_add_legacy_message_ids_if() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 376);
}

#[test]
fn case_377_r3_view_compiler_i18n_namespaces_should_handle_namespaces_inside_i18n_blocks() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 377);
}

#[test]
fn case_378_r3_view_compiler_i18n_namespaces_should_handle_namespaces_on_i18n_block_containers() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 378);
}

#[test]
fn case_379_r3_view_compiler_i18n_nested_nodes_should_not_produce_instructions_for_empty_content() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 379);
}

#[test]
fn case_380_r3_view_compiler_i18n_nested_nodes_should_ignore_html_comments_within_translated_text() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 380);
}

#[test]
fn case_381_r3_view_compiler_i18n_nested_nodes_should_properly_escape_quotes_in_content() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 381);
}

#[test]
fn case_382_r3_view_compiler_i18n_nested_nodes_should_handle_interpolations_wrapped_in_backticks() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 382);
}

#[test]
fn case_383_r3_view_compiler_i18n_nested_nodes_should_handle_i18n_attributes_with_plain_text_conte() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 383);
}

#[test]
fn case_384_r3_view_compiler_i18n_nested_nodes_should_support_named_interpolations() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 384);
}
