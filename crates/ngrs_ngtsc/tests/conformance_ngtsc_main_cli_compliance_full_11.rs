//! 1:1 port of `@angular/compiler-cli/test/compliance/full/full_compile_spec.ts`
//! (Shard 11/11: cases 600..=619 of 620).

#![allow(clippy::needless_raw_string_hashes)]
#[path = "conformance_ngtsc_main_cli/env.rs"]
mod env;

#[path = "conformance_ngtsc_main_cli/compliance_harness.rs"]
mod compliance_harness;

use compliance_harness::{ComplianceSuiteMode, run_compliance_test_by_index};

#[test]
fn case_600_source_mapping_inline_templates_should_map_a_simple_input_binding_expression_full_comp() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 600);
}

#[test]
fn case_601_source_mapping_inline_templates_should_map_a_complex_input_binding_expression_full_com() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 601);
}

#[test]
fn case_602_source_mapping_inline_templates_should_map_a_longhand_input_binding_expression_full_co() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 602);
}

#[test]
fn case_603_source_mapping_inline_templates_should_map_a_simple_output_binding_expression_full_com() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 603);
}

#[test]
fn case_604_source_mapping_inline_templates_should_map_a_complex_output_binding_expression_full_co() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 604);
}

#[test]
fn case_605_source_mapping_inline_templates_should_map_a_longhand_output_binding_expression_full_c() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 605);
}

#[test]
fn case_606_source_mapping_inline_templates_should_map_a_two_way_binding_expression_full_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 606);
}

#[test]
fn case_607_source_mapping_inline_templates_should_map_a_longhand_two_way_binding_expression_full() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 607);
}

#[test]
fn case_608_source_mapping_inline_templates_should_map_a_class_input_binding_full_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 608);
}

#[test]
fn case_609_source_mapping_inline_templates_should_map_ngif_scenario_full_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 609);
}

#[test]
fn case_610_source_mapping_inline_templates_should_map_ng_template_ngif_scenario_full_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 610);
}

#[test]
fn case_611_source_mapping_inline_templates_should_map_ng_template_ngfor_scenario_full_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 611);
}

#[test]
fn case_612_source_mapping_inline_templates_should_map_default_and_selected_projection_full_compil() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 612);
}

#[test]
fn case_613_source_mapping_inline_templates_should_create_simple_i18n_message_source_mapping_full() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 613);
}

#[test]
fn case_614_source_mapping_inline_templates_should_create_placeholder_i18n_message_source_mappings() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 614);
}

#[test]
fn case_615_source_mapping_inline_templates_should_handle_encoded_entities_in_i18n_message_source() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 615);
}

#[test]
fn case_616_source_mapping_inline_templates_should_correctly_handle_collapsed_whitespace_in_elemen() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 616);
}

#[test]
fn case_617_source_mapping_inline_templates_should_create_tag_container_placeholder_i18n_message_s() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 617);
}

#[test]
fn case_618_source_mapping_inline_templates_should_create_simple_string_inline_template_source_map() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 618);
}

#[test]
fn case_619_source_mapping_inline_templates_should_create_correct_inline_template_source_mapping_w() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 619);
}
