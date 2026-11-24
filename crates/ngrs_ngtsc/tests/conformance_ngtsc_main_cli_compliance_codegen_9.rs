//! 1:1 port of `@angular/compiler-cli/test/compliance/codegen/codegen_compile_spec.ts`
//! (Shard 9/17: cases 280..=314 of 561).

#![allow(clippy::needless_raw_string_hashes)]
#[path = "conformance_ngtsc_main_cli/env.rs"]
mod env;

#[path = "conformance_ngtsc_main_cli/compliance_harness.rs"]
mod compliance_harness;

use compliance_harness::{ComplianceSuiteMode, run_compliance_test_by_index};

#[test]
fn case_280_r3_view_compiler_control_flow_should_support_expressions_requiring_temporary_variables() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 280);
}

#[test]
fn case_281_r3_view_compiler_control_flow_should_support_expressions_requiring_temporary_variables() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 281);
}

#[test]
fn case_282_r3_view_compiler_control_flow_should_support_as_expression_on_else_if_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 282);
}

#[test]
fn case_283_r3_view_compiler_control_flow_should_support_else_if_with_same_alias_as_if() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 283);
}

#[test]
fn case_284_r3_view_compiler_control_flow_should_support_as_on_multiple_conditional_branches() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 284);
}

#[test]
fn case_285_r3_view_compiler_control_flow_should_support_nested_else_if_with_aliases() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 285);
}

#[test]
fn case_286_r3_view_compiler_deferred_should_generate_a_basic_deferred_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 286);
}

#[test]
fn case_287_r3_view_compiler_deferred_should_generate_a_deferred_block_with_secondary_blocks() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 287);
}

#[test]
fn case_288_r3_view_compiler_deferred_should_generate_a_deferred_block_with_placeholder_block_para() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 288);
}

#[test]
fn case_289_r3_view_compiler_deferred_should_generate_a_deferred_block_with_loading_block_paramete() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 289);
}

#[test]
fn case_290_r3_view_compiler_deferred_should_generate_a_deferred_block_with_local_dependencies() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 290);
}

#[test]
fn case_291_r3_view_compiler_deferred_should_generate_a_deferred_block_with_no_dependencies_follow() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 291);
}

#[test]
fn case_292_r3_view_compiler_deferred_should_generate_a_deferred_block_with_external_dependencies() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 292);
}

#[test]
fn case_293_r3_view_compiler_deferred_should_generate_a_deferred_block_with_triggers() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 293);
}

#[test]
fn case_294_r3_view_compiler_deferred_should_generate_a_deferred_block_with_prefetch_triggers() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 294);
}

#[test]
fn case_295_r3_view_compiler_deferred_should_generate_a_deferred_block_with_hydrate_triggers() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 295);
}

#[test]
fn case_296_r3_view_compiler_deferred_should_insert_hydrate_triggers_before_all_other_triggers() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 296);
}

#[test]
fn case_297_r3_view_compiler_deferred_should_emit_enableincrementalhydrationruntime_only_once_per() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 297);
}

#[test]
fn case_298_r3_view_compiler_deferred_should_wire_incremental_hydration_only_on_the_component_whos() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 298);
}

#[test]
fn case_299_r3_view_compiler_deferred_should_generate_a_deferred_block_with_a_when_trigger_that_ha() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 299);
}

#[test]
fn case_300_r3_view_compiler_deferred_should_generate_a_deferred_block_with_an_interaction_trigger() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 300);
}

#[test]
fn case_301_r3_view_compiler_deferred_should_generate_a_deferred_block_with_an_interaction_trigger() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 301);
}

#[test]
fn case_302_r3_view_compiler_deferred_should_generate_a_deferred_block_with_an_interaction_trigger() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 302);
}

#[test]
fn case_303_r3_view_compiler_deferred_should_generate_a_deferred_block_with_implicit_trigger_refer() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 303);
}

#[test]
fn case_304_r3_view_compiler_deferred_should_generate_a_deferred_block_with_implicit_trigger_refer() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 304);
}

#[test]
fn case_305_r3_view_compiler_deferred_should_generate_a_deferred_block_with_default_imports() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 305);
}

#[test]
fn case_306_r3_view_compiler_deferred_should_generate_a_lazy_deferred_block_with_empty_and_placeho() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 306);
}

#[test]
fn case_307_r3_view_compiler_deferred_should_handle_a_component_with_deferred_blocks_that_share_th() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 307);
}

#[test]
fn case_308_r3_view_compiler_deferred_should_generate_a_defer_block_with_a_on_viewport_trigger_tha() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 308);
}

#[test]
fn case_309_r3_view_compiler_deferred_should_generate_a_defer_block_with_a_prefetch_on_viewport_tr() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 309);
}

#[test]
fn case_310_r3_view_compiler_deferred_should_generate_a_defer_block_with_a_hydrate_on_viewport_tri() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 310);
}

#[test]
fn case_311_r3_view_compiler_deferred_should_generate_a_defer_block_with_an_on_idle_trigger_that_h() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 311);
}

#[test]
fn case_312_r3_view_compiler_deferred_should_not_drop_static_import_when_a_sibling_symbol_is_refer() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 312);
}

#[test]
fn case_313_r3_view_compiler_di_di_should_create_factory_methods() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 313);
}

#[test]
fn case_314_r3_view_compiler_di_di_should_create_a_factory_definition_for_an_injectable() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 314);
}
