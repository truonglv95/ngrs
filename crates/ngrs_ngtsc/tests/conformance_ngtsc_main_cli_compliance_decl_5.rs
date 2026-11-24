//! 1:1 port of `@angular/compiler-cli/test/compliance/declaration-only/declaration_only_emit_spec.ts`
//! (Shard 5/11: cases 240..=299 of 630).

#![allow(clippy::needless_raw_string_hashes)]
#[path = "conformance_ngtsc_main_cli/env.rs"]
mod env;

#[path = "conformance_ngtsc_main_cli/compliance_harness.rs"]
mod compliance_harness;

use compliance_harness::{ComplianceSuiteMode, run_compliance_test_by_index};

#[test]
fn case_240_r3_view_compiler_control_flow_should_generate_an_if_block_with_an_aliased_expression() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 240);
}

#[test]
fn case_241_r3_view_compiler_control_flow_should_expose_the_alias_to_nested_conditional_blocks() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 241);
}

#[test]
fn case_242_r3_view_compiler_control_flow_should_expose_the_alias_to_nested_event_listeners() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 242);
}

#[test]
fn case_243_r3_view_compiler_control_flow_should_generate_a_basic_for_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 243);
}

#[test]
fn case_244_r3_view_compiler_control_flow_should_generate_a_for_block_with_an_empty_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 244);
}

#[test]
fn case_245_r3_view_compiler_control_flow_should_generate_a_for_block_that_tracks_by_index() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 245);
}

#[test]
fn case_246_r3_view_compiler_control_flow_should_generate_a_for_block_that_tracks_by_a_field_on_th() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 246);
}

#[test]
fn case_247_r3_view_compiler_control_flow_should_generate_a_nested_for_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 247);
}

#[test]
fn case_248_r3_view_compiler_control_flow_should_generate_a_for_block_with_template_variables() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 248);
}

#[test]
fn case_249_r3_view_compiler_control_flow_should_generate_a_for_block_with_aliased_template_variab() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 249);
}

#[test]
fn case_250_r3_view_compiler_control_flow_should_generate_a_for_block_with_references_both_to_orig() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 250);
}

#[test]
fn case_251_r3_view_compiler_control_flow_should_be_able_to_refer_to_aliased_template_variables_in() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 251);
}

#[test]
fn case_252_r3_view_compiler_control_flow_should_be_able_to_use_for_loop_variables_in_an_event_lis() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 252);
}

#[test]
fn case_253_r3_view_compiler_control_flow_should_parenthesize_context_variables_used_in_an_express() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 253);
}

#[test]
fn case_254_r3_view_compiler_control_flow_should_implicitly_allocate_data_slots_for_primary_and_em() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 254);
}

#[test]
fn case_255_r3_view_compiler_control_flow_should_not_expose_for_loop_variables_to_the_surrounding() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 255);
}

#[test]
fn case_256_r3_view_compiler_control_flow_should_optimize_tracking_function_that_calls_a_method_on() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 256);
}

#[test]
fn case_257_r3_view_compiler_control_flow_should_optimize_tracking_function_that_calls_a_method_on() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 257);
}

#[test]
fn case_258_r3_view_compiler_control_flow_should_optimize_tracking_function_that_calls_a_method_on() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 258);
}

#[test]
fn case_259_r3_view_compiler_control_flow_should_reuse_identical_pure_tracking_functions() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 259);
}

#[test]
fn case_260_r3_view_compiler_control_flow_should_reuse_identical_impure_tracking_functions() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 260);
}

#[test]
fn case_261_r3_view_compiler_control_flow_should_preserve_object_and_array_literals_inside_trackin() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 261);
}

#[test]
fn case_262_r3_view_compiler_control_flow_should_generate_an_for_loop_block_using_a_pipe_in_its_ex() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 262);
}

#[test]
fn case_263_r3_view_compiler_control_flow_should_generate_an_if_block_with_an_element_root_node() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 263);
}

#[test]
fn case_264_r3_view_compiler_control_flow_should_generate_an_if_block_with_namespaced_element_root() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 264);
}

#[test]
fn case_265_r3_view_compiler_control_flow_should_generate_an_if_block_with_an_ng_template_root_nod() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 265);
}

#[test]
fn case_266_r3_view_compiler_control_flow_should_generate_an_if_block_with_an_element_root_node_pr() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 266);
}

#[test]
fn case_267_r3_view_compiler_control_flow_should_generate_a_for_block_with_an_element_root_node() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 267);
}

#[test]
fn case_268_r3_view_compiler_control_flow_should_generate_a_for_block_with_an_ng_template_root_nod() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 268);
}

#[test]
fn case_269_r3_view_compiler_control_flow_should_generate_a_for_block_with_an_element_root_node_pr() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 269);
}

#[test]
fn case_270_r3_view_compiler_control_flow_should_generate_a_switch_block_with_cases_that_have_elem() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 270);
}

#[test]
fn case_271_r3_view_compiler_control_flow_should_generate_a_switch_block_with_cases_that_have_elem() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 271);
}

#[test]
fn case_272_r3_view_compiler_control_flow_should_generate_a_switch_block_with_cases_that_have_ng_t() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 272);
}

#[test]
fn case_273_r3_view_compiler_control_flow_should_generate_a_switch_block_with_multiple_consecutive() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 273);
}

#[test]
fn case_274_r3_view_compiler_control_flow_should_generate_computed_for_loop_variables_that_depend() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 274);
}

#[test]
fn case_275_r3_view_compiler_control_flow_should_generate_computed_for_loop_variables_that_depend() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 275);
}

#[test]
fn case_276_r3_view_compiler_control_flow_should_generate_tracking_function_in_a_nested_for_loop() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 276);
}

#[test]
fn case_277_r3_view_compiler_control_flow_should_support_multiple_control_flow_components_with_sam() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 277);
}

#[test]
fn case_278_r3_view_compiler_control_flow_should_support_expressions_requiring_temporary_variables() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 278);
}

#[test]
fn case_279_r3_view_compiler_control_flow_should_support_as_expression_on_else_if_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 279);
}

#[test]
fn case_280_r3_view_compiler_control_flow_should_support_else_if_with_same_alias_as_if() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 280);
}

#[test]
fn case_281_r3_view_compiler_control_flow_should_support_as_on_multiple_conditional_branches() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 281);
}

#[test]
fn case_282_r3_view_compiler_control_flow_should_support_nested_else_if_with_aliases() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 282);
}

#[test]
fn case_283_r3_view_compiler_deferred_should_generate_a_basic_deferred_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 283);
}

#[test]
fn case_284_r3_view_compiler_deferred_should_generate_a_deferred_block_with_secondary_blocks() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 284);
}

#[test]
fn case_285_r3_view_compiler_deferred_should_generate_a_deferred_block_with_placeholder_block_para() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 285);
}

#[test]
fn case_286_r3_view_compiler_deferred_should_generate_a_deferred_block_with_loading_block_paramete() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 286);
}

#[test]
fn case_287_r3_view_compiler_deferred_should_generate_a_deferred_block_with_local_dependencies() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 287);
}

#[test]
fn case_288_r3_view_compiler_deferred_should_generate_a_deferred_block_with_no_dependencies_follow() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 288);
}

#[test]
fn case_289_r3_view_compiler_deferred_should_generate_a_deferred_block_with_external_dependencies() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 289);
}

#[test]
fn case_290_r3_view_compiler_deferred_should_generate_a_deferred_block_with_triggers() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 290);
}

#[test]
fn case_291_r3_view_compiler_deferred_should_generate_a_deferred_block_with_prefetch_triggers() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 291);
}

#[test]
fn case_292_r3_view_compiler_deferred_should_generate_a_deferred_block_with_hydrate_triggers() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 292);
}

#[test]
fn case_293_r3_view_compiler_deferred_should_insert_hydrate_triggers_before_all_other_triggers() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 293);
}

#[test]
fn case_294_r3_view_compiler_deferred_should_emit_enableincrementalhydrationruntime_only_once_per() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 294);
}

#[test]
fn case_295_r3_view_compiler_deferred_should_wire_incremental_hydration_only_on_the_component_whos() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 295);
}

#[test]
fn case_296_r3_view_compiler_deferred_should_generate_a_deferred_block_with_a_when_trigger_that_ha() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 296);
}

#[test]
fn case_297_r3_view_compiler_deferred_should_generate_a_deferred_block_with_an_interaction_trigger() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 297);
}

#[test]
fn case_298_r3_view_compiler_deferred_should_generate_a_deferred_block_with_an_interaction_trigger() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 298);
}

#[test]
fn case_299_r3_view_compiler_deferred_should_generate_a_deferred_block_with_an_interaction_trigger() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 299);
}
