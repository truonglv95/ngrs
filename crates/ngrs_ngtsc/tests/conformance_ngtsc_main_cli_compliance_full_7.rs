//! 1:1 port of `@angular/compiler-cli/test/compliance/full/full_compile_spec.ts`
//! (Shard 7/11: cases 360..=419 of 620).

#![allow(clippy::needless_raw_string_hashes)]
#[path = "conformance_ngtsc_main_cli/env.rs"]
mod env;

#[path = "conformance_ngtsc_main_cli/compliance_harness.rs"]
mod compliance_harness;

use compliance_harness::{ComplianceSuiteMode, run_compliance_test_by_index};

#[test]
fn case_360_r3_view_compiler_i18n_element_attributes_should_support_i18n_attributes_on_explicit_ng() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 360);
}

#[test]
fn case_361_r3_view_compiler_i18n_element_attributes_should_support_i18n_attributes_on_explicit_ng() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 361);
}

#[test]
fn case_362_r3_view_compiler_i18n_element_attributes_should_support_i18n_attributes_with_interpola() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 362);
}

#[test]
fn case_363_r3_view_compiler_i18n_element_attributes_should_support_i18n_attributes_with_interpola() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 363);
}

#[test]
fn case_364_r3_view_compiler_i18n_element_attributes_should_not_create_translations_for_empty_attr() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 364);
}

#[test]
fn case_365_r3_view_compiler_i18n_element_attributes_should_not_create_translations_for_bound_attr() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 365);
}

#[test]
fn case_366_r3_view_compiler_i18n_element_attributes_should_translate_static_attributes() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 366);
}

#[test]
fn case_367_r3_view_compiler_i18n_element_attributes_should_translate_static_attributes_when_used() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 367);
}

#[test]
fn case_368_r3_view_compiler_i18n_element_attributes_should_support_interpolation() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 368);
}

#[test]
fn case_369_r3_view_compiler_i18n_element_attributes_should_correctly_bind_to_context_in_nested_te() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 369);
}

#[test]
fn case_370_r3_view_compiler_i18n_element_attributes_should_support_complex_expressions_in_interpo() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 370);
}

#[test]
fn case_371_r3_view_compiler_i18n_element_attributes_should_support_complex_expressions_in_interpo() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 371);
}

#[test]
fn case_372_r3_view_compiler_i18n_element_attributes_should_work_correctly_when_placed_on_i18n_roo() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 372);
}

#[test]
fn case_373_r3_view_compiler_i18n_element_attributes_should_sanitize_ids_and_generate_proper_varia() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 373);
}

#[test]
fn case_374_r3_view_compiler_i18n_es5_support_should_generate_es5_compliant_localized_messages_if() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 374);
}

#[test]
fn case_375_r3_view_compiler_i18n_icu_logic_should_handle_single_icus() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 375);
}

#[test]
fn case_376_r3_view_compiler_i18n_icu_logic_should_properly_escape_quotes_in_content() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 376);
}

#[test]
fn case_377_r3_view_compiler_i18n_icu_logic_should_support_icu_only_templates() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 377);
}

#[test]
fn case_378_r3_view_compiler_i18n_icu_logic_should_generate_i18n_instructions_for_icus_generated_o() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 378);
}

#[test]
fn case_379_r3_view_compiler_i18n_icu_logic_should_handle_icus_with_html() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 379);
}

#[test]
fn case_380_r3_view_compiler_i18n_icu_logic_should_handle_icus_with_expressions() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 380);
}

#[test]
fn case_381_r3_view_compiler_i18n_icu_logic_should_handle_multiple_icus_in_one_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 381);
}

#[test]
fn case_382_r3_view_compiler_i18n_icu_logic_should_handle_multiple_icus_that_share_same_placeholde() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 382);
}

#[test]
fn case_383_r3_view_compiler_i18n_icu_logic_should_handle_nested_icus() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 383);
}

#[test]
fn case_384_r3_view_compiler_i18n_icu_logic_nested_with_interpolations_in_other_blocks() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 384);
}

#[test]
fn case_385_r3_view_compiler_i18n_icu_logic_should_handle_icus_in_different_contexts() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 385);
}

#[test]
fn case_386_r3_view_compiler_i18n_icu_logic_should_handle_icus_with_interpolations() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 386);
}

#[test]
fn case_387_r3_view_compiler_i18n_icu_logic_should_handle_icus_with_named_interpolations() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 387);
}

#[test]
fn case_388_r3_view_compiler_i18n_icu_logic_should_attach_metadata_in_case_an_icu_represents_the_w() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 388);
}

#[test]
fn case_389_r3_view_compiler_i18n_icu_logic_should_produce_proper_messages_when_select_or_plural_k() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 389);
}

#[test]
fn case_390_r3_view_compiler_i18n_icu_logic_should_handle_icus_with_element_tags_as_the_root_messa() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 390);
}

#[test]
fn case_391_r3_view_compiler_i18n_icu_logic_should_handles_icus_with_html_content_that_has_interpo() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 391);
}

#[test]
fn case_392_r3_view_compiler_i18n_line_ending_normalization_should_normalize_line_breaks_for_non_l() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 392);
}

#[test]
fn case_393_r3_view_compiler_i18n_line_ending_normalization_should_normalize_line_breaks_for_non_l() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 393);
}

#[test]
fn case_394_r3_view_compiler_i18n_line_ending_normalization_should_normalize_line_breaks_for_non_l() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 394);
}

#[test]
fn case_395_r3_view_compiler_i18n_line_ending_normalization_should_normalize_line_breaks_for_non_l() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 395);
}

#[test]
fn case_396_r3_view_compiler_i18n_line_ending_normalization_should_compute_normalized_legacy_ids_f() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 396);
}

#[test]
fn case_397_r3_view_compiler_i18n_line_ending_normalization_should_compute_normalized_legacy_ids_f() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 397);
}

#[test]
fn case_398_r3_view_compiler_i18n_line_ending_normalization_should_compute_normalized_legacy_ids_f() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 398);
}

#[test]
fn case_399_r3_view_compiler_i18n_line_ending_normalization_should_compute_non_normalized_legacy_i() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 399);
}

#[test]
fn case_400_r3_view_compiler_i18n_localize_legacy_message_ids_should_add_legacy_message_ids_if_ena() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 400);
}

#[test]
fn case_401_r3_view_compiler_i18n_localize_legacy_message_ids_should_not_add_legacy_message_ids_if() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 401);
}

#[test]
fn case_402_r3_view_compiler_i18n_namespaces_should_handle_namespaces_inside_i18n_blocks() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 402);
}

#[test]
fn case_403_r3_view_compiler_i18n_namespaces_should_handle_namespaces_on_i18n_block_containers() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 403);
}

#[test]
fn case_404_r3_view_compiler_i18n_nested_nodes_should_not_produce_instructions_for_empty_content() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 404);
}

#[test]
fn case_405_r3_view_compiler_i18n_nested_nodes_should_ignore_html_comments_within_translated_text() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 405);
}

#[test]
fn case_406_r3_view_compiler_i18n_nested_nodes_should_properly_escape_quotes_in_content() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 406);
}

#[test]
fn case_407_r3_view_compiler_i18n_nested_nodes_should_handle_interpolations_wrapped_in_backticks() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 407);
}

#[test]
fn case_408_r3_view_compiler_i18n_nested_nodes_should_handle_i18n_attributes_with_plain_text_conte() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 408);
}

#[test]
fn case_409_r3_view_compiler_i18n_nested_nodes_should_support_named_interpolations() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 409);
}

#[test]
fn case_410_r3_view_compiler_i18n_nested_nodes_should_support_interpolations_with_complex_expressi() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 410);
}

#[test]
fn case_411_r3_view_compiler_i18n_nested_nodes_should_handle_i18n_attributes_with_bindings_in_cont() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 411);
}

#[test]
fn case_412_r3_view_compiler_i18n_nested_nodes_should_handle_i18n_attributes_with_bindings_and_nes() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 412);
}

#[test]
fn case_413_r3_view_compiler_i18n_nested_nodes_should_handle_i18n_attributes_with_bindings_in_cont() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 413);
}

#[test]
fn case_414_r3_view_compiler_i18n_nested_nodes_should_handle_i18n_attributes_in_nested_templates() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 414);
}

#[test]
fn case_415_r3_view_compiler_i18n_nested_nodes_should_ignore_i18n_attributes_on_self_closing_tags() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 415);
}

#[test]
fn case_416_r3_view_compiler_i18n_nested_nodes_should_handle_i18n_context_in_nested_templates() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 416);
}

#[test]
fn case_417_r3_view_compiler_i18n_nested_nodes_should_handle_i18n_attribute_with_directives() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 417);
}

#[test]
fn case_418_r3_view_compiler_i18n_nested_nodes_should_generate_event_listeners_instructions_before() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 418);
}

#[test]
fn case_419_r3_view_compiler_i18n_nested_nodes_should_handle_ng_content_in_i18n_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 419);
}
