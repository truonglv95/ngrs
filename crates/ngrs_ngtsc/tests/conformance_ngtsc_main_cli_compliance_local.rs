//! 1:1 port of `@angular/compiler-cli/test/compliance/local/local_compile_spec.ts`
//! (Shard 1/1: cases 0..=13 of 14).

#![allow(clippy::needless_raw_string_hashes)]
#[path = "conformance_ngtsc_main_cli/env.rs"]
mod env;

#[path = "conformance_ngtsc_main_cli/compliance_harness.rs"]
mod compliance_harness;

use compliance_harness::{ComplianceSuiteMode, run_compliance_test_by_index};

#[test]
fn case_000_r3_compiler_compliance_class_metadata_should_guard_unverified_constructor_parameter_ty() {
    run_compliance_test_by_index(ComplianceSuiteMode::LocalCompile, 0);
}

#[test]
fn case_001_r3_compiler_compliance_components_and_directives_should_generate_debug_info_statement() {
    run_compliance_test_by_index(ComplianceSuiteMode::LocalCompile, 1);
}

#[test]
fn case_002_r3_compiler_compliance_components_and_directives_standalone_should_properly_compile_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::LocalCompile, 2);
}

#[test]
fn case_003_r3_compiler_compliance_components_and_directives_standalone_should_properly_compile_fo() {
    run_compliance_test_by_index(ComplianceSuiteMode::LocalCompile, 3);
}

#[test]
fn case_004_r3_compiler_compliance_components_and_directives_value_composition_should_instantiate() {
    run_compliance_test_by_index(ComplianceSuiteMode::LocalCompile, 4);
}

#[test]
fn case_005_r3_compiler_compliance_ng_modules_should_define_a_basic_ngmodule_full_local() {
    run_compliance_test_by_index(ComplianceSuiteMode::LocalCompile, 5);
}

#[test]
fn case_006_r3_compiler_compliance_ng_modules_should_define_an_ngmodule_and_injector_with_provider() {
    run_compliance_test_by_index(ComplianceSuiteMode::LocalCompile, 6);
}

#[test]
fn case_007_r3_compiler_compliance_ng_modules_should_define_ngmodules_with_imports_and_exports() {
    run_compliance_test_by_index(ComplianceSuiteMode::LocalCompile, 7);
}

#[test]
fn case_008_r3_compiler_compliance_ng_modules_should_not_process_ngmodules_that_are_marked_jit() {
    run_compliance_test_by_index(ComplianceSuiteMode::LocalCompile, 8);
}

#[test]
fn case_009_r3_compiler_compliance_ng_modules_should_handle_ngmodules_that_extend_other_classes() {
    run_compliance_test_by_index(ComplianceSuiteMode::LocalCompile, 9);
}

#[test]
fn case_010_r3_compiler_compliance_ng_modules_should_not_pass_along_empty_array_fields_to_the_decl() {
    run_compliance_test_by_index(ComplianceSuiteMode::LocalCompile, 10);
}

#[test]
fn case_011_r3_compiler_compliance_ng_modules_should_handle_providers_passed_in_as_a_variable() {
    run_compliance_test_by_index(ComplianceSuiteMode::LocalCompile, 11);
}

#[test]
fn case_012_r3_compiler_compliance_ng_modules_should_exercise_all_ngmodule_options_in_local_and_op() {
    run_compliance_test_by_index(ComplianceSuiteMode::LocalCompile, 12);
}

#[test]
fn case_013_r3_view_compiler_dom_only_should_use_the_dom_only_instruction_set_in_full_compilation() {
    run_compliance_test_by_index(ComplianceSuiteMode::LocalCompile, 13);
}
