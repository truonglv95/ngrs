//! 1:1 port of `@angular/compiler-cli/test/compliance/declaration-only/declaration_only_emit_spec.ts`
//! (Shard 11/11: cases 600..=629 of 630).

#![allow(clippy::needless_raw_string_hashes)]
#[path = "conformance_ngtsc_main_cli/env.rs"]
mod env;

#[path = "conformance_ngtsc_main_cli/compliance_harness.rs"]
mod compliance_harness;

use compliance_harness::{ComplianceSuiteMode, run_compliance_test_by_index};

#[test]
fn case_600_source_mapping_inline_templates_should_map_a_two_way_binding_expression_full_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 600);
}

#[test]
fn case_601_source_mapping_inline_templates_should_map_a_two_way_binding_expression_partial_compil() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 601);
}

#[test]
fn case_602_source_mapping_inline_templates_should_map_a_longhand_two_way_binding_expression_full() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 602);
}

#[test]
fn case_603_source_mapping_inline_templates_should_map_a_longhand_two_way_binding_expression_parti() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 603);
}

#[test]
fn case_604_source_mapping_inline_templates_should_map_a_class_input_binding_full_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 604);
}

#[test]
fn case_605_source_mapping_inline_templates_should_map_a_class_input_binding_partial_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 605);
}

#[test]
fn case_606_source_mapping_inline_templates_should_map_ngif_scenario_full_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 606);
}

#[test]
fn case_607_source_mapping_inline_templates_should_map_ngif_scenario_partial_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 607);
}

#[test]
fn case_608_source_mapping_inline_templates_should_map_ng_template_ngif_scenario_full_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 608);
}

#[test]
fn case_609_source_mapping_inline_templates_should_map_ng_template_ngif_scenario_partial_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 609);
}

#[test]
fn case_610_source_mapping_inline_templates_should_map_ngfor_scenario_partial_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 610);
}

#[test]
fn case_611_source_mapping_inline_templates_should_map_ng_template_ngfor_scenario_full_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 611);
}

#[test]
fn case_612_source_mapping_inline_templates_should_map_ng_template_ngfor_scenario_partial_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 612);
}

#[test]
fn case_613_source_mapping_inline_templates_should_map_default_and_selected_projection_full_compil() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 613);
}

#[test]
fn case_614_source_mapping_inline_templates_should_map_default_and_selected_projection_partial_com() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 614);
}

#[test]
fn case_615_source_mapping_inline_templates_should_create_simple_i18n_message_source_mapping_full() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 615);
}

#[test]
fn case_616_source_mapping_inline_templates_should_create_simple_i18n_message_source_mapping_parti() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 616);
}

#[test]
fn case_617_source_mapping_inline_templates_should_create_placeholder_i18n_message_source_mappings() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 617);
}

#[test]
fn case_618_source_mapping_inline_templates_should_create_placeholder_i18n_message_source_mappings() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 618);
}

#[test]
fn case_619_source_mapping_inline_templates_should_handle_encoded_entities_in_i18n_message_source() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 619);
}

#[test]
fn case_620_source_mapping_inline_templates_should_handle_encoded_entities_in_i18n_message_source() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 620);
}

#[test]
fn case_621_source_mapping_inline_templates_should_correctly_handle_collapsed_whitespace_in_interp() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 621);
}

#[test]
fn case_622_source_mapping_inline_templates_should_correctly_handle_collapsed_whitespace_in_elemen() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 622);
}

#[test]
fn case_623_source_mapping_inline_templates_should_correctly_handle_collapsed_whitespace_in_elemen() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 623);
}

#[test]
fn case_624_source_mapping_inline_templates_should_create_tag_container_placeholder_i18n_message_s() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 624);
}

#[test]
fn case_625_source_mapping_inline_templates_should_create_tag_container_placeholder_i18n_message_s() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 625);
}

#[test]
fn case_626_source_mapping_inline_templates_should_create_simple_string_inline_template_source_map() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 626);
}

#[test]
fn case_627_source_mapping_inline_templates_should_create_simple_string_inline_template_source_map() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 627);
}

#[test]
fn case_628_source_mapping_inline_templates_should_create_correct_inline_template_source_mapping_w() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 628);
}

#[test]
fn case_629_source_mapping_inline_templates_should_create_correct_inline_template_source_mapping_w() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 629);
}
