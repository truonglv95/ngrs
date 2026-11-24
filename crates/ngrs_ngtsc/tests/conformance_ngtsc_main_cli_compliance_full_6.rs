//! 1:1 port of `@angular/compiler-cli/test/compliance/full/full_compile_spec.ts`
//! (Shard 6/11: cases 300..=359 of 620).

#![allow(clippy::needless_raw_string_hashes)]
#[path = "conformance_ngtsc_main_cli/env.rs"]
mod env;

#[path = "conformance_ngtsc_main_cli/compliance_harness.rs"]
mod compliance_harness;

use compliance_harness::{ComplianceSuiteMode, run_compliance_test_by_index};

#[test]
fn case_300_r3_view_compiler_deferred_should_generate_a_deferred_block_with_secondary_blocks() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 300);
}

#[test]
fn case_301_r3_view_compiler_deferred_should_generate_a_deferred_block_with_placeholder_block_para() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 301);
}

#[test]
fn case_302_r3_view_compiler_deferred_should_generate_a_deferred_block_with_loading_block_paramete() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 302);
}

#[test]
fn case_303_r3_view_compiler_deferred_should_generate_a_deferred_block_with_local_dependencies() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 303);
}

#[test]
fn case_304_r3_view_compiler_deferred_should_generate_a_deferred_block_with_no_dependencies_follow() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 304);
}

#[test]
fn case_305_r3_view_compiler_deferred_should_generate_a_deferred_block_with_external_dependencies() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 305);
}

#[test]
fn case_306_r3_view_compiler_deferred_should_generate_a_deferred_block_with_triggers() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 306);
}

#[test]
fn case_307_r3_view_compiler_deferred_should_generate_a_deferred_block_with_prefetch_triggers() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 307);
}

#[test]
fn case_308_r3_view_compiler_deferred_should_generate_a_deferred_block_with_hydrate_triggers() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 308);
}

#[test]
fn case_309_r3_view_compiler_deferred_should_insert_hydrate_triggers_before_all_other_triggers() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 309);
}

#[test]
fn case_310_r3_view_compiler_deferred_should_emit_enableincrementalhydrationruntime_only_once_per() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 310);
}

#[test]
fn case_311_r3_view_compiler_deferred_should_wire_incremental_hydration_only_on_the_component_whos() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 311);
}

#[test]
fn case_312_r3_view_compiler_deferred_should_generate_a_deferred_block_with_a_when_trigger_that_ha() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 312);
}

#[test]
fn case_313_r3_view_compiler_deferred_should_generate_a_deferred_block_with_an_interaction_trigger() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 313);
}

#[test]
fn case_314_r3_view_compiler_deferred_should_generate_a_deferred_block_with_an_interaction_trigger() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 314);
}

#[test]
fn case_315_r3_view_compiler_deferred_should_generate_a_deferred_block_with_an_interaction_trigger() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 315);
}

#[test]
fn case_316_r3_view_compiler_deferred_should_generate_a_deferred_block_with_implicit_trigger_refer() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 316);
}

#[test]
fn case_317_r3_view_compiler_deferred_should_generate_a_deferred_block_with_implicit_trigger_refer() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 317);
}

#[test]
fn case_318_r3_view_compiler_deferred_should_generate_a_deferred_block_with_default_imports() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 318);
}

#[test]
fn case_319_r3_view_compiler_deferred_should_generate_a_lazy_deferred_block_with_empty_and_placeho() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 319);
}

#[test]
fn case_320_r3_view_compiler_deferred_should_handle_a_component_with_deferred_blocks_that_share_th() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 320);
}

#[test]
fn case_321_r3_view_compiler_deferred_should_generate_a_defer_block_with_a_on_viewport_trigger_tha() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 321);
}

#[test]
fn case_322_r3_view_compiler_deferred_should_generate_a_defer_block_with_a_prefetch_on_viewport_tr() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 322);
}

#[test]
fn case_323_r3_view_compiler_deferred_should_generate_a_defer_block_with_a_hydrate_on_viewport_tri() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 323);
}

#[test]
fn case_324_r3_view_compiler_deferred_should_generate_a_defer_block_with_an_on_idle_trigger_that_h() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 324);
}

#[test]
fn case_325_r3_view_compiler_deferred_should_not_drop_static_import_when_a_sibling_symbol_is_refer() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 325);
}

#[test]
fn case_326_r3_view_compiler_di_di_should_create_factory_methods() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 326);
}

#[test]
fn case_327_r3_view_compiler_di_di_should_create_a_factory_definition_for_an_injectable() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 327);
}

#[test]
fn case_328_r3_view_compiler_di_di_should_create_a_factory_definition_for_an_injectable_with_an_ov() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 328);
}

#[test]
fn case_329_r3_view_compiler_di_di_should_delegate_directly_to_the_alternate_factory_when_setting() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 329);
}

#[test]
fn case_330_r3_view_compiler_di_di_should_not_delegate_directly_to_the_alternate_factory_when_sett() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 330);
}

#[test]
fn case_331_r3_view_compiler_di_di_should_delegate_directly_to_the_alternate_class_factory_when_se() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 331);
}

#[test]
fn case_332_r3_view_compiler_di_di_should_not_delegate_directly_to_the_alternate_class_when_settin() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 332);
}

#[test]
fn case_333_r3_view_compiler_di_di_should_unwrap_forward_refs_when_delegating_to_a_different_class() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 333);
}

#[test]
fn case_334_r3_view_compiler_di_di_should_support_forward_refs_in_a_providedin_clause() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 334);
}

#[test]
fn case_335_r3_view_compiler_di_di_should_have_the_pipe_factory_take_precedence_over_the_injectabl() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 335);
}

#[test]
fn case_336_r3_view_compiler_directives_host_directives_should_create_a_basic_hostdirectives_defin() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 336);
}

#[test]
fn case_337_r3_view_compiler_directives_host_directives_should_create_hostdirective_definitions_fo() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 337);
}

#[test]
fn case_338_r3_view_compiler_directives_host_directives_should_handle_a_forwardref_used_in_hostdir() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 338);
}

#[test]
fn case_339_r3_view_compiler_directives_host_directives_should_handle_the_inputs_and_outputs_optio() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 339);
}

#[test]
fn case_340_r3_view_compiler_directives_host_directives_should_handle_aliases_to_aliased_inputs_an() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 340);
}

#[test]
fn case_341_r3_view_compiler_directives_matching_should_not_match_directives_on_i18n_attribute() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 341);
}

#[test]
fn case_342_r3_view_compiler_directives_matching_should_not_match_directives_on_i18n_prefixed_attr() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 342);
}

#[test]
fn case_343_r3_view_compiler_directives_matching_should_match_directives_on_property_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 343);
}

#[test]
fn case_344_r3_view_compiler_directives_matching_should_match_directives_on_ng_templates() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 344);
}

#[test]
fn case_345_r3_view_compiler_directives_matching_should_match_directives_on_ng_container() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 345);
}

#[test]
fn case_346_r3_view_compiler_directives_matching_should_match_directives_on_ng_template_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 346);
}

#[test]
fn case_347_r3_view_compiler_directives_matching_should_match_structural_directives() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 347);
}

#[test]
fn case_348_r3_view_compiler_directives_matching_should_match_directives_on_element_outputs() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 348);
}

#[test]
fn case_349_r3_view_compiler_dom_only_should_use_the_dom_only_instruction_set_in_full_compilation() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 349);
}

#[test]
fn case_350_r3_view_compiler_i18n_should_allow_repeating_the_same_placeholder() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 350);
}

#[test]
fn case_351_r3_view_compiler_i18n_should_support_i18n_message_with_multiple_pipes() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 351);
}

#[test]
fn case_352_r3_view_compiler_i18n_should_support_i18n_nodes_with_icus_inside() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 352);
}

#[test]
fn case_353_r3_view_compiler_i18n_should_handle_a_component_with_many_i18n_elements() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 353);
}

#[test]
fn case_354_r3_view_compiler_i18n_should_handle_a_component_with_many_i18n_attributes() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 354);
}

#[test]
fn case_355_r3_view_compiler_i18n_blocks_should_support_if_blocks() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 355);
}

#[test]
fn case_356_r3_view_compiler_i18n_blocks_should_support_switch_blocks() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 356);
}

#[test]
fn case_357_r3_view_compiler_i18n_blocks_should_support_for_blocks() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 357);
}

#[test]
fn case_358_r3_view_compiler_i18n_blocks_should_support_defer_blocks() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 358);
}

#[test]
fn case_359_r3_view_compiler_i18n_element_attributes_should_add_the_meaning_and_description_as_jsd() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 359);
}
