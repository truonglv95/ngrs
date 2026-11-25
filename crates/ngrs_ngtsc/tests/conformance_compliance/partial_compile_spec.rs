//! 1:1 conformance specs for `@angular/compiler-cli/test/compliance/partial/generate_golden_partial.ts (GOLDEN_PARTIAL.js)`.

use crate::compliance_harness::{ComplianceSuiteMode, run_compliance_test_by_index};

#[test]
fn case_000_model_inputs_should_capture_input_output_pair_in_a_directive_definition() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 0);
}

#[test]
fn case_001_model_inputs_should_capture_input_output_pair_in_a_component_definition() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 1);
}

#[test]
fn case_002_model_inputs_should_handle_a_mix_of_zone_and_model_inputs() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 2);
}

#[test]
fn case_003_output_function_should_generate_an_output_mapping_for_the_directive() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 3);
}

#[test]
fn case_004_output_function_should_generate_an_output_mapping_for_the_component() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 4);
}

#[test]
fn case_005_output_function_should_handle_a_mix_of_decorator_based_and_initializer_based_outputs() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 5);
}

#[test]
fn case_006_r3_compiler_compliance_class_metadata_should_capture_angular_class_decorators() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 6);
}

#[test]
fn case_007_r3_compiler_compliance_class_metadata_should_capture_angular_property_decorators() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 7);
}

#[test]
fn case_008_r3_compiler_compliance_class_metadata_should_capture_constructor_parameters() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 8);
}

#[test]
fn case_009_r3_compiler_compliance_components_and_directives_should_instantiate_directives_in_a_cl() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 9);
}

#[test]
fn case_010_r3_compiler_compliance_components_and_directives_should_instantiate_pipes_in_a_closure() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 10);
}

#[test]
fn case_011_r3_compiler_compliance_components_and_directives_should_split_multiple_exportas_values() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 11);
}

#[test]
fn case_012_r3_compiler_compliance_components_and_directives_should_not_generate_a_selectors_array() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 12);
}

#[test]
fn case_013_r3_compiler_compliance_components_and_directives_should_generate_a_pure_function_for_c() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 13);
}

#[test]
fn case_014_r3_compiler_compliance_components_and_directives_should_generate_a_pure_function_for_c() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 14);
}

#[test]
fn case_015_r3_compiler_compliance_components_and_directives_should_not_share_pure_functions_betwe() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 15);
}

#[test]
fn case_016_r3_compiler_compliance_components_and_directives_should_not_share_pure_functions_betwe() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 16);
}

#[test]
fn case_017_r3_compiler_compliance_components_and_directives_should_not_share_pure_functions_betwe() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 17);
}

#[test]
fn case_018_r3_compiler_compliance_components_and_directives_should_support_empty_property_binding() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 18);
}

#[test]
fn case_019_r3_compiler_compliance_components_and_directives_should_support_inline_non_literal_tem() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 19);
}

#[test]
fn case_020_r3_compiler_compliance_components_and_directives_should_support_inline_non_literal_tem() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 20);
}

#[test]
fn case_021_r3_compiler_compliance_components_and_directives_should_support_inline_non_literal_tem() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 21);
}

#[test]
fn case_022_r3_compiler_compliance_components_and_directives_should_not_use_reexport_names_inside() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 22);
}

#[test]
fn case_023_r3_compiler_compliance_components_and_directives_should_support_nested_component_decla() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 23);
}

#[test]
fn case_024_r3_compiler_compliance_components_and_directives_content_projection_should_support_con() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 24);
}

#[test]
fn case_025_r3_compiler_compliance_components_and_directives_content_projection_should_support_mul() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 25);
}

#[test]
fn case_026_r3_compiler_compliance_components_and_directives_content_projection_should_support_con() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 26);
}

#[test]
fn case_027_r3_compiler_compliance_components_and_directives_content_projection_should_support_con() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 27);
}

#[test]
fn case_028_r3_compiler_compliance_components_and_directives_content_projection_should_parse_the_s() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 28);
}

#[test]
fn case_029_r3_compiler_compliance_components_and_directives_content_projection_should_take_the_fi() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 29);
}

#[test]
fn case_030_r3_compiler_compliance_components_and_directives_content_projection_should_include_par() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 30);
}

#[test]
fn case_031_r3_compiler_compliance_components_and_directives_content_projection_should_capture_the() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 31);
}

#[test]
fn case_032_r3_compiler_compliance_components_and_directives_content_projection_support_projectas() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 32);
}

#[test]
fn case_033_r3_compiler_compliance_components_and_directives_content_projection_should_support_fal() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 33);
}

#[test]
fn case_034_r3_compiler_compliance_components_and_directives_lifecycle_hooks_local_reference() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 34);
}

#[test]
fn case_035_r3_compiler_compliance_components_and_directives_lifecycle_hooks_local_references_in_n() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 35);
}

#[test]
fn case_036_r3_compiler_compliance_components_and_directives_lifecycle_hooks_should_support_local() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 36);
}

#[test]
fn case_037_r3_compiler_compliance_components_and_directives_lifecycle_hooks_should_gen_hooks_with() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 37);
}

#[test]
fn case_038_r3_compiler_compliance_components_and_directives_pipes_should_render_pipes() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 38);
}

#[test]
fn case_039_r3_compiler_compliance_components_and_directives_pipes_should_use_appropriate_function() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 39);
}

#[test]
fn case_040_r3_compiler_compliance_components_and_directives_pipes_should_generate_the_proper_inst() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 40);
}

#[test]
fn case_041_r3_compiler_compliance_components_and_directives_pipes_should_handle_a_pipe_that_does() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 41);
}

#[test]
fn case_042_r3_compiler_compliance_components_and_directives_queries_should_support_view_queries_w() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 42);
}

#[test]
fn case_043_r3_compiler_compliance_components_and_directives_queries_should_support_view_queries_w() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 43);
}

#[test]
fn case_044_r3_compiler_compliance_components_and_directives_queries_should_support_view_queries_w() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 44);
}

#[test]
fn case_045_r3_compiler_compliance_components_and_directives_queries_should_support_static_view_qu() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 45);
}

#[test]
fn case_046_r3_compiler_compliance_components_and_directives_queries_should_support_view_queries_w() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 46);
}

#[test]
fn case_047_r3_compiler_compliance_components_and_directives_queries_should_support_content_querie() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 47);
}

#[test]
fn case_048_r3_compiler_compliance_components_and_directives_queries_should_support_content_querie() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 48);
}

#[test]
fn case_049_r3_compiler_compliance_components_and_directives_queries_should_support_content_querie() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 49);
}

#[test]
fn case_050_r3_compiler_compliance_components_and_directives_queries_should_support_static_content() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 50);
}

#[test]
fn case_051_r3_compiler_compliance_components_and_directives_queries_should_support_content_querie() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 51);
}

#[test]
fn case_052_r3_compiler_compliance_components_and_directives_queries_should_support_query_emitdist() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 52);
}

#[test]
fn case_053_r3_compiler_compliance_components_and_directives_standalone_should_properly_compile_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 53);
}

#[test]
fn case_054_r3_compiler_compliance_components_and_directives_standalone_should_properly_compile_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 54);
}

#[test]
fn case_055_r3_compiler_compliance_components_and_directives_standalone_should_generate_dependenci() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 55);
}

#[test]
fn case_056_r3_compiler_compliance_components_and_directives_standalone_should_support_recursivity() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 56);
}

#[test]
fn case_057_r3_compiler_compliance_components_and_directives_standalone_should_optimize_injector_i() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 57);
}

#[test]
fn case_058_r3_compiler_compliance_components_and_directives_standalone_should_handle_a_forwardref() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 58);
}

#[test]
fn case_059_r3_compiler_compliance_components_and_directives_template_variables_should_support_emb() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 59);
}

#[test]
fn case_060_r3_compiler_compliance_components_and_directives_template_variables_should_support_a_l() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 60);
}

#[test]
fn case_061_r3_compiler_compliance_components_and_directives_template_variables_should_support_acc() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 61);
}

#[test]
fn case_062_r3_compiler_compliance_components_and_directives_template_variables_should_generate_co() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 62);
}

#[test]
fn case_063_r3_compiler_compliance_components_and_directives_value_composition_should_support_comp() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 63);
}

#[test]
fn case_064_r3_compiler_compliance_components_and_directives_value_composition_should_convert_my_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 64);
}

#[test]
fn case_065_r3_compiler_compliance_components_and_directives_value_composition_should_support_comp() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 65);
}

#[test]
fn case_066_r3_compiler_compliance_components_and_directives_value_composition_should_not_treat_el() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 66);
}

#[test]
fn case_067_r3_compiler_compliance_components_and_directives_value_composition_should_support_stru() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 67);
}

#[test]
fn case_068_r3_compiler_compliance_components_and_directives_value_composition_should_support_arra() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 68);
}

#[test]
fn case_069_r3_compiler_compliance_components_and_directives_value_composition_should_support_9_bi() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 69);
}

#[test]
fn case_070_r3_compiler_compliance_components_and_directives_value_composition_should_support_spre() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 70);
}

#[test]
fn case_071_r3_compiler_compliance_components_and_directives_value_composition_should_support_obje() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 71);
}

#[test]
fn case_072_r3_compiler_compliance_components_and_directives_value_composition_should_support_obje() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 72);
}

#[test]
fn case_073_r3_compiler_compliance_components_and_directives_value_composition_should_support_void() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 73);
}

#[test]
fn case_074_r3_compiler_compliance_components_and_directives_value_composition_should_support_expr() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 74);
}

#[test]
fn case_075_r3_compiler_compliance_components_and_directives_value_composition_should_support_numb() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 75);
}

#[test]
fn case_076_r3_compiler_compliance_components_and_directives_value_composition_should_support_temp() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 76);
}

#[test]
fn case_077_r3_compiler_compliance_components_and_directives_value_composition_should_support_tagg() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 77);
}

#[test]
fn case_078_r3_compiler_compliance_components_and_directives_value_composition_should_optimize_reg() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 78);
}

#[test]
fn case_079_r3_compiler_compliance_components_and_directives_value_composition_should_not_optimize() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 79);
}

#[test]
fn case_080_r3_compiler_compliance_components_and_directives_value_composition_should_not_optimize() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 80);
}

#[test]
fn case_081_r3_compiler_compliance_components_and_directives_value_composition_should_support_rest() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 81);
}

#[test]
fn case_082_r3_compiler_compliance_components_and_directives_value_composition_should_support_doll() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 82);
}

#[test]
fn case_083_r3_compiler_compliance_components_and_directives_value_composition_should_support_inli() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 83);
}

#[test]
fn case_084_r3_compiler_compliance_elements_should_handle_svg() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 84);
}

#[test]
fn case_085_r3_compiler_compliance_elements_should_handle_svg_with_an_embedded_ng_template() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 85);
}

#[test]
fn case_086_r3_compiler_compliance_elements_should_handle_mathml() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 86);
}

#[test]
fn case_087_r3_compiler_compliance_elements_should_translate_dom_structure() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 87);
}

#[test]
fn case_088_r3_compiler_compliance_elements_should_support_namespaced_attributes() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 88);
}

#[test]
fn case_089_r3_compiler_compliance_elements_should_support_ng_container() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 89);
}

#[test]
fn case_090_r3_compiler_compliance_elements_should_generate_self_closing_elementcontainer_instruct() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 90);
}

#[test]
fn case_091_r3_compiler_compliance_elements_should_bind_to_element_properties() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 91);
}

#[test]
fn case_092_r3_compiler_compliance_elements_should_reserve_slots_for_pure_functions() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 92);
}

#[test]
fn case_093_r3_compiler_compliance_elements_should_reserve_slots_for_pure_functions_in_host_bindin() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 93);
}

#[test]
fn case_094_r3_compiler_compliance_elements_should_bind_to_class_and_style_names() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 94);
}

#[test]
fn case_095_r3_compiler_compliance_elements_should_de_duplicate_attribute_arrays() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 95);
}

#[test]
fn case_096_r3_compiler_compliance_elements_should_specify_security_sensitive_constant_attributes() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 96);
}

#[test]
fn case_097_r3_compiler_compliance_elements_should_validate_iframe_attributes() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 97);
}

#[test]
fn case_098_r3_compiler_compliance_elements_should_support_namespaces_on_attributes() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 98);
}

#[test]
fn case_099_r3_compiler_compliance_ng_modules_should_define_a_basic_ngmodule_linked() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 99);
}

#[test]
fn case_100_r3_compiler_compliance_ng_modules_should_define_an_ngmodule_with_declarations_and_boot() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 100);
}

#[test]
fn case_101_r3_compiler_compliance_ng_modules_should_define_an_ngmodule_with_declarations_and_boot() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 101);
}

#[test]
fn case_102_r3_compiler_compliance_ng_modules_should_define_an_ngmodule_and_injector_with_provider() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 102);
}

#[test]
fn case_103_r3_compiler_compliance_ng_modules_should_define_ngmodules_with_imports_and_exports_jit() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 103);
}

#[test]
fn case_104_r3_compiler_compliance_ng_modules_should_not_process_ngmodules_that_are_marked_jit() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 104);
}

#[test]
fn case_105_r3_compiler_compliance_ng_modules_should_handle_ngmodules_that_extend_other_classes() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 105);
}

#[test]
fn case_106_r3_compiler_compliance_ng_modules_should_handle_ngmodules_with_forward_refs() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 106);
}

#[test]
fn case_107_r3_compiler_compliance_ng_modules_should_not_pass_along_empty_array_fields_to_the_decl() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 107);
}

#[test]
fn case_108_r3_compiler_compliance_ng_modules_should_handle_providers_passed_in_as_a_variable() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 108);
}

#[test]
fn case_109_r3_view_compiler_should_be_able_to_generate_the_todo_example() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 109);
}

#[test]
fn case_110_r3_view_compiler_should_handle_binary_and_unary_operators() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 110);
}

#[test]
fn case_111_r3_view_compiler_animations_should_generate_animate_enter_instructions_on_element_with() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 111);
}

#[test]
fn case_112_r3_view_compiler_animations_should_generate_animate_enter_instructions_on_element_with() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 112);
}

#[test]
fn case_113_r3_view_compiler_animations_should_generate_animate_enter_instructions_with_host_bindi() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 113);
}

#[test]
fn case_114_r3_view_compiler_animations_should_generate_animate_enter_instructions_with_host_bindi() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 114);
}

#[test]
fn case_115_r3_view_compiler_animations_should_generate_animate_enter_instructions_on_element_with() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 115);
}

#[test]
fn case_116_r3_view_compiler_animations_should_generate_animate_enter_instructions_on_element_with() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 116);
}

#[test]
fn case_117_r3_view_compiler_animations_should_generate_animate_leave_instructions_on_element_with() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 117);
}

#[test]
fn case_118_r3_view_compiler_animations_should_generate_animate_leave_instructions_on_element_with() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 118);
}

#[test]
fn case_119_r3_view_compiler_animations_should_generate_animate_leave_instructions_on_element_with() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 119);
}

#[test]
fn case_120_r3_view_compiler_animations_should_generate_animate_leave_instructions_with_host_bindi() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 120);
}

#[test]
fn case_121_r3_view_compiler_animations_should_generate_animate_leave_instructions_with_host_bindi() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 121);
}

#[test]
fn case_122_r3_view_compiler_animations_should_not_generate_animate_leave_when_using_animate_as_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 122);
}

#[test]
fn case_123_r3_view_compiler_any_should_strip_out_any_wrappers() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 123);
}

#[test]
fn case_124_r3_view_compiler_any_should_preserve_any_if_it_is_accessed_through_this() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 124);
}

#[test]
fn case_125_r3_view_compiler_hello_world_should_be_able_to_generate_the_hello_world_component() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 125);
}

#[test]
fn case_126_r3_view_compiler_interpolations_should_generate_a_correct_call_to_textinterpolatev_wit() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 126);
}

#[test]
fn case_127_r3_view_compiler_legacy_animations_should_not_register_any_attr_attributes_as_static_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 127);
}

#[test]
fn case_128_r3_view_compiler_legacy_animations_should_dedup_multiple_event_listeners() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 128);
}

#[test]
fn case_129_r3_view_compiler_nullish_coalescing_should_handle_nullish_coalescing_inside_interpolat() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 129);
}

#[test]
fn case_130_r3_view_compiler_nullish_coalescing_should_handle_nullish_coalescing_inside_property_b() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 130);
}

#[test]
fn case_131_r3_view_compiler_nullish_coalescing_should_handle_nullish_coalescing_inside_host_bindi() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 131);
}

#[test]
fn case_132_r3_view_compiler_nullish_coalescing_should_preserve_required_parentheses_for_nullish_c() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 132);
}

#[test]
fn case_133_r3_view_compiler_safe_access_should_handle_safe_keyed_reads_inside_templates() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 133);
}

#[test]
fn case_134_r3_view_compiler_safe_access_should_handle_deep_safe_property_reads_inside_templates() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 134);
}

#[test]
fn case_135_r3_view_compiler_safe_access_should_handle_property_reads_requiring_temporary_variable() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 135);
}

#[test]
fn case_136_r3_view_compiler_safe_access_should_handle_safe_method_calls_inside_templates() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 136);
}

#[test]
fn case_137_r3_view_compiler_safe_access_should_handle_safe_calls_inside_templates() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 137);
}

#[test]
fn case_138_r3_view_compiler_safe_access_should_handle_non_null_assertions_after_a_safe_access() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 138);
}

#[test]
fn case_139_r3_view_compiler_arrow_functions_should_handle_arrow_functions_that_do_not_depend_on_c() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 139);
}

#[test]
fn case_140_r3_view_compiler_arrow_functions_should_handle_arrow_function_that_only_accesses_the_t() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 140);
}

#[test]
fn case_141_r3_view_compiler_arrow_functions_should_handle_arrow_function_that_has_a_this_access_w() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 141);
}

#[test]
fn case_142_r3_view_compiler_arrow_functions_should_handle_arrow_function_that_accesses_let_declar() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 142);
}

#[test]
fn case_143_r3_view_compiler_arrow_functions_should_handle_arrow_function_that_access_context_in_p() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 143);
}

#[test]
fn case_144_r3_view_compiler_arrow_functions_should_handle_arrow_function_that_is_defined_inside_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 144);
}

#[test]
fn case_145_r3_view_compiler_arrow_functions_should_handle_arrow_function_inside_a_host_binding() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 145);
}

#[test]
fn case_146_r3_view_compiler_arrow_functions_should_handle_arrow_function_inside_a_host_listener() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 146);
}

#[test]
fn case_147_r3_view_compiler_arrow_functions_should_not_produce_pure_functions_for_arrow_function() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 147);
}

#[test]
fn case_148_r3_view_compiler_arrow_functions_should_be_able_to_use_arrow_functions_inside_pure_val() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 148);
}

#[test]
fn case_149_r3_view_compiler_arrow_functions_should_handle_arrow_function_returning_another_arrow() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 149);
}

#[test]
fn case_150_r3_view_compiler_arrow_functions_should_handle_arrow_function_returning_another_arrow() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 150);
}

#[test]
fn case_151_r3_view_compiler_arrow_functions_should_handle_arrow_function_returning_another_arrow() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 151);
}

#[test]
fn case_152_r3_view_compiler_arrow_functions_should_handle_arrow_function_with_optional_reads() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 152);
}

#[test]
fn case_153_r3_view_compiler_arrow_functions_should_handle_arrow_function_with_optional_reads_in_n() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 153);
}

#[test]
fn case_154_r3_view_compiler_arrow_functions_should_handle_arrow_function_that_is_passed_into_a_pi() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 154);
}

#[test]
fn case_155_r3_view_compiler_arrow_functions_should_handle_arrow_function_using_event() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 155);
}

#[test]
fn case_156_r3_view_compiler_arrow_functions_should_handle_arrow_function_using_loop_variables() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 156);
}

#[test]
fn case_157_r3_view_compiler_bindings_should_emit_bindings_in_the_correct_order() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 157);
}

#[test]
fn case_158_r3_view_compiler_bindings_attribute_bindings_should_chain_multiple_attribute_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 158);
}

#[test]
fn case_159_r3_view_compiler_bindings_attribute_bindings_should_chain_multiple_single_interpolatio() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 159);
}

#[test]
fn case_160_r3_view_compiler_bindings_attribute_bindings_should_chain_attribute_bindings_in_the_pr() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 160);
}

#[test]
fn case_161_r3_view_compiler_bindings_attribute_bindings_should_not_add_interpolated_attributes_to() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 161);
}

#[test]
fn case_162_r3_view_compiler_bindings_attribute_bindings_should_chain_multiple_attribute_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 162);
}

#[test]
fn case_163_r3_view_compiler_bindings_attribute_bindings_should_chain_multiple_attribute_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 163);
}

#[test]
fn case_164_r3_view_compiler_bindings_attribute_bindings_should_exclude_attribute_bindings_from_th() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 164);
}

#[test]
fn case_165_r3_view_compiler_bindings_attribute_bindings_should_generate_the_proper_update_instruc() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 165);
}

#[test]
fn case_166_r3_view_compiler_bindings_attribute_bindings_should_handle_duplicate_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 166);
}

#[test]
fn case_167_r3_view_compiler_bindings_control_bindings_should_generate_control_instruction_for_fie() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 167);
}

#[test]
fn case_168_r3_view_compiler_bindings_control_bindings_should_generate_control_instruction_for_fie() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 168);
}

#[test]
fn case_169_r3_view_compiler_bindings_host_bindings_should_support_host_bindings_to_aria_attribute() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 169);
}

#[test]
fn case_170_r3_view_compiler_bindings_host_bindings_should_support_host_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 170);
}

#[test]
fn case_171_r3_view_compiler_bindings_host_bindings_should_support_host_bindings_with_temporary_ex() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 171);
}

#[test]
fn case_172_r3_view_compiler_bindings_host_bindings_should_support_host_class_bindings_with_tempor() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 172);
}

#[test]
fn case_173_r3_view_compiler_bindings_host_bindings_should_support_host_style_bindings_with_tempor() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 173);
}

#[test]
fn case_174_r3_view_compiler_bindings_host_bindings_should_support_host_bindings_with_pure_functio() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 174);
}

#[test]
fn case_175_r3_view_compiler_bindings_host_bindings_should_support_host_attribute_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 175);
}

#[test]
fn case_176_r3_view_compiler_bindings_host_bindings_should_support_host_attributes() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 176);
}

#[test]
fn case_177_r3_view_compiler_bindings_host_bindings_should_support_host_attributes_together_with_h() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 177);
}

#[test]
fn case_178_r3_view_compiler_bindings_host_bindings_should_chain_multiple_host_property_bindings_i() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 178);
}

#[test]
fn case_179_r3_view_compiler_bindings_host_bindings_should_chain_both_host_properties_in_the_decor() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 179);
}

#[test]
fn case_180_r3_view_compiler_bindings_host_bindings_should_chain_multiple_host_property_bindings_i() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 180);
}

#[test]
fn case_181_r3_view_compiler_bindings_host_bindings_should_chain_multiple_synthetic_properties_int() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 181);
}

#[test]
fn case_182_r3_view_compiler_bindings_host_bindings_should_chain_multiple_host_attribute_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 182);
}

#[test]
fn case_183_r3_view_compiler_bindings_host_bindings_should_chain_both_host_attributes_in_the_decor() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 183);
}

#[test]
fn case_184_r3_view_compiler_bindings_host_bindings_should_chain_multiple_host_attribute_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 184);
}

#[test]
fn case_185_r3_view_compiler_bindings_host_bindings_should_chain_multiple_host_listeners_into_a_si() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 185);
}

#[test]
fn case_186_r3_view_compiler_bindings_host_bindings_should_chain_multiple_synthetic_host_listeners() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 186);
}

#[test]
fn case_187_r3_view_compiler_bindings_host_bindings_should_chain_multiple_regular_and_synthetic_ho() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 187);
}

#[test]
fn case_188_r3_view_compiler_bindings_host_bindings_should_allow_any_in_host_binding_expressions() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 188);
}

#[test]
fn case_189_r3_view_compiler_bindings_host_bindings_should_handle_host_bindings_with_the_same_name() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 189);
}

#[test]
fn case_190_r3_view_compiler_bindings_host_bindings_should_handle_host_bindings_with_quoted_names() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 190);
}

#[test]
fn case_191_r3_view_compiler_bindings_host_bindings_should_sanitize_dangerous_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 191);
}

#[test]
fn case_192_r3_view_compiler_bindings_host_bindings_should_handle_security_sensitive_constant_attr() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 192);
}

#[test]
fn case_193_r3_view_compiler_bindings_host_bindings_should_handle_security_sensitive_style_binding() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 193);
}

#[test]
fn case_194_r3_view_compiler_bindings_host_bindings_should_properly_compiler_host_listeners_with_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 194);
}

#[test]
fn case_195_r3_view_compiler_bindings_host_bindings_should_properly_compiler_host_bindings_that_re() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 195);
}

#[test]
fn case_196_r3_view_compiler_bindings_host_bindings_should_handle_deceptive_attribute_names() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 196);
}

#[test]
fn case_197_r3_view_compiler_bindings_non_bindable_behavior_should_keep_local_ref_for_host_element() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 197);
}

#[test]
fn case_198_r3_view_compiler_bindings_non_bindable_behavior_should_not_have_local_refs_for_nested() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 198);
}

#[test]
fn case_199_r3_view_compiler_bindings_non_bindable_behavior_should_not_process_property_bindings_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 199);
}

#[test]
fn case_200_r3_view_compiler_bindings_non_bindable_behavior_should_not_generate_extra_instructions() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 200);
}

#[test]
fn case_201_r3_view_compiler_bindings_property_bindings_should_generate_attribute_instructions_for() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 201);
}

#[test]
fn case_202_r3_view_compiler_bindings_property_bindings_should_generate_ariaproperty_instructions() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 202);
}

#[test]
fn case_203_r3_view_compiler_bindings_property_bindings_should_generate_bind_instruction() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 203);
}

#[test]
fn case_204_r3_view_compiler_bindings_property_bindings_should_generate_interpolation_instruction() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 204);
}

#[test]
fn case_205_r3_view_compiler_bindings_property_bindings_should_generate_the_proper_update_instruct() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 205);
}

#[test]
fn case_206_r3_view_compiler_bindings_property_bindings_should_not_remap_special_property_names_wh() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 206);
}

#[test]
fn case_207_r3_view_compiler_bindings_property_bindings_should_remap_special_property_names_when_o() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 207);
}

#[test]
fn case_208_r3_view_compiler_bindings_property_bindings_should_emit_temporary_evaluation_within_th() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 208);
}

#[test]
fn case_209_r3_view_compiler_bindings_property_bindings_should_chain_multiple_property_bindings_in() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 209);
}

#[test]
fn case_210_r3_view_compiler_bindings_property_bindings_should_chain_property_bindings_in_the_pres() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 210);
}

#[test]
fn case_211_r3_view_compiler_bindings_property_bindings_should_not_add_interpolated_properties_to() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 211);
}

#[test]
fn case_212_r3_view_compiler_bindings_property_bindings_should_chain_synthetic_property_bindings_t() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 212);
}

#[test]
fn case_213_r3_view_compiler_bindings_property_bindings_should_chain_multiple_property_bindings_on() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 213);
}

#[test]
fn case_214_r3_view_compiler_bindings_property_bindings_should_chain_multiple_property_bindings_wh() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 214);
}

#[test]
fn case_215_r3_view_compiler_bindings_property_bindings_should_chain_multiple_property_bindings_wh() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 215);
}

#[test]
fn case_216_r3_view_compiler_bindings_property_bindings_should_generate_synthetic_bindings_and_lis() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 216);
}

#[test]
fn case_217_r3_view_compiler_bindings_property_bindings_should_sanitize_dangerous_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 217);
}

#[test]
fn case_218_r3_view_compiler_bindings_property_bindings_should_maintain_the_binding_order_between() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 218);
}

#[test]
fn case_219_r3_view_compiler_bindings_text_bindings_should_generate_interpolation_instruction() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 219);
}

#[test]
fn case_220_r3_view_compiler_boundaries_should_generate_boundary_and_error_blocks() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 220);
}

#[test]
fn case_221_r3_view_compiler_boundaries_should_support_let_declaration_of_the_error() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 221);
}

#[test]
fn case_222_r3_view_compiler_boundaries_should_support_retry_function_alias() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 222);
}

#[test]
fn case_223_r3_view_compiler_boundaries_should_support_retry_implicitly() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 223);
}

#[test]
fn case_224_r3_view_compiler_boundaries_should_support_when_conditions() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 224);
}

#[test]
fn case_225_r3_view_compiler_boundaries_should_support_multiple_error_blocks() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 225);
}

#[test]
fn case_226_r3_view_compiler_boundaries_should_support_nested_boundaries() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 226);
}

#[test]
fn case_227_r3_view_compiler_control_flow_should_generate_a_basic_switch_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 227);
}

#[test]
fn case_228_r3_view_compiler_control_flow_should_generate_a_switch_block_without_a_default_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 228);
}

#[test]
fn case_229_r3_view_compiler_control_flow_should_generate_nested_switch_blocks() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 229);
}

#[test]
fn case_230_r3_view_compiler_control_flow_should_generate_switch_block_with_a_pipe_in_its_expressi() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 230);
}

#[test]
fn case_231_r3_view_compiler_control_flow_should_not_generate_code_for_empty_switch_blocks() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 231);
}

#[test]
fn case_232_r3_view_compiler_control_flow_should_generate_a_basic_if_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 232);
}

#[test]
fn case_233_r3_view_compiler_control_flow_should_generate_a_basic_if_else_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 233);
}

#[test]
fn case_234_r3_view_compiler_control_flow_should_generate_a_basic_if_else_if_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 234);
}

#[test]
fn case_235_r3_view_compiler_control_flow_should_generate_a_nested_if_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 235);
}

#[test]
fn case_236_r3_view_compiler_control_flow_should_generate_an_if_block_using_pipes_in_its_condition() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 236);
}

#[test]
fn case_237_r3_view_compiler_control_flow_should_generate_an_if_block_with_an_aliased_expression() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 237);
}

#[test]
fn case_238_r3_view_compiler_control_flow_should_expose_the_alias_to_nested_conditional_blocks() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 238);
}

#[test]
fn case_239_r3_view_compiler_control_flow_should_expose_the_alias_to_nested_event_listeners() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 239);
}

#[test]
fn case_240_r3_view_compiler_control_flow_should_generate_a_basic_for_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 240);
}

#[test]
fn case_241_r3_view_compiler_control_flow_should_generate_a_for_block_with_an_empty_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 241);
}

#[test]
fn case_242_r3_view_compiler_control_flow_should_generate_a_for_block_that_tracks_by_index() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 242);
}

#[test]
fn case_243_r3_view_compiler_control_flow_should_generate_a_for_block_that_tracks_by_a_field_on_th() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 243);
}

#[test]
fn case_244_r3_view_compiler_control_flow_should_generate_a_nested_for_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 244);
}

#[test]
fn case_245_r3_view_compiler_control_flow_should_generate_a_for_block_with_template_variables() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 245);
}

#[test]
fn case_246_r3_view_compiler_control_flow_should_generate_a_for_block_with_aliased_template_variab() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 246);
}

#[test]
fn case_247_r3_view_compiler_control_flow_should_generate_a_for_block_with_references_both_to_orig() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 247);
}

#[test]
fn case_248_r3_view_compiler_control_flow_should_be_able_to_refer_to_aliased_template_variables_in() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 248);
}

#[test]
fn case_249_r3_view_compiler_control_flow_should_be_able_to_use_for_loop_variables_in_an_event_lis() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 249);
}

#[test]
fn case_250_r3_view_compiler_control_flow_should_parenthesize_context_variables_used_in_an_express() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 250);
}

#[test]
fn case_251_r3_view_compiler_control_flow_should_implicitly_allocate_data_slots_for_primary_and_em() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 251);
}

#[test]
fn case_252_r3_view_compiler_control_flow_should_not_expose_for_loop_variables_to_the_surrounding() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 252);
}

#[test]
fn case_253_r3_view_compiler_control_flow_should_optimize_tracking_function_that_calls_a_method_on() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 253);
}

#[test]
fn case_254_r3_view_compiler_control_flow_should_optimize_tracking_function_that_calls_a_method_on() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 254);
}

#[test]
fn case_255_r3_view_compiler_control_flow_should_optimize_tracking_function_that_calls_a_method_on() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 255);
}

#[test]
fn case_256_r3_view_compiler_control_flow_should_reuse_identical_pure_tracking_functions() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 256);
}

#[test]
fn case_257_r3_view_compiler_control_flow_should_reuse_identical_impure_tracking_functions() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 257);
}

#[test]
fn case_258_r3_view_compiler_control_flow_should_preserve_object_and_array_literals_inside_trackin() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 258);
}

#[test]
fn case_259_r3_view_compiler_control_flow_should_generate_an_for_loop_block_using_a_pipe_in_its_ex() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 259);
}

#[test]
fn case_260_r3_view_compiler_control_flow_should_generate_an_if_block_with_an_element_root_node() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 260);
}

#[test]
fn case_261_r3_view_compiler_control_flow_should_generate_an_if_block_with_namespaced_element_root() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 261);
}

#[test]
fn case_262_r3_view_compiler_control_flow_should_generate_an_if_block_with_an_ng_template_root_nod() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 262);
}

#[test]
fn case_263_r3_view_compiler_control_flow_should_generate_an_if_block_with_an_element_root_node_pr() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 263);
}

#[test]
fn case_264_r3_view_compiler_control_flow_should_generate_a_for_block_with_an_element_root_node() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 264);
}

#[test]
fn case_265_r3_view_compiler_control_flow_should_generate_a_for_block_with_an_ng_template_root_nod() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 265);
}

#[test]
fn case_266_r3_view_compiler_control_flow_should_generate_a_for_block_with_an_element_root_node_pr() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 266);
}

#[test]
fn case_267_r3_view_compiler_control_flow_should_generate_a_switch_block_with_cases_that_have_elem() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 267);
}

#[test]
fn case_268_r3_view_compiler_control_flow_should_generate_a_switch_block_with_cases_that_have_elem() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 268);
}

#[test]
fn case_269_r3_view_compiler_control_flow_should_generate_a_switch_block_with_cases_that_have_ng_t() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 269);
}

#[test]
fn case_270_r3_view_compiler_control_flow_should_generate_a_switch_block_with_multiple_consecutive() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 270);
}

#[test]
fn case_271_r3_view_compiler_control_flow_should_generate_computed_for_loop_variables_that_depend() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 271);
}

#[test]
fn case_272_r3_view_compiler_control_flow_should_generate_computed_for_loop_variables_that_depend() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 272);
}

#[test]
fn case_273_r3_view_compiler_control_flow_should_generate_tracking_function_in_a_nested_for_loop() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 273);
}

#[test]
fn case_274_r3_view_compiler_control_flow_should_support_multiple_control_flow_components_with_sam() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 274);
}

#[test]
fn case_275_r3_view_compiler_control_flow_should_support_expressions_requiring_temporary_variables() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 275);
}

#[test]
fn case_276_r3_view_compiler_control_flow_should_support_as_expression_on_else_if_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 276);
}

#[test]
fn case_277_r3_view_compiler_control_flow_should_support_else_if_with_same_alias_as_if() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 277);
}

#[test]
fn case_278_r3_view_compiler_control_flow_should_support_as_on_multiple_conditional_branches() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 278);
}

#[test]
fn case_279_r3_view_compiler_control_flow_should_support_nested_else_if_with_aliases() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 279);
}

#[test]
fn case_280_r3_view_compiler_deferred_should_generate_a_basic_deferred_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 280);
}

#[test]
fn case_281_r3_view_compiler_deferred_should_generate_a_deferred_block_with_secondary_blocks() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 281);
}

#[test]
fn case_282_r3_view_compiler_deferred_should_generate_a_deferred_block_with_placeholder_block_para() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 282);
}

#[test]
fn case_283_r3_view_compiler_deferred_should_generate_a_deferred_block_with_loading_block_paramete() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 283);
}

#[test]
fn case_284_r3_view_compiler_deferred_should_generate_a_deferred_block_with_local_dependencies() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 284);
}

#[test]
fn case_285_r3_view_compiler_deferred_should_generate_a_deferred_block_with_no_dependencies_follow() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 285);
}

#[test]
fn case_286_r3_view_compiler_deferred_should_generate_a_deferred_block_with_external_dependencies() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 286);
}

#[test]
fn case_287_r3_view_compiler_deferred_should_generate_a_deferred_block_with_triggers() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 287);
}

#[test]
fn case_288_r3_view_compiler_deferred_should_generate_a_deferred_block_with_prefetch_triggers() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 288);
}

#[test]
fn case_289_r3_view_compiler_deferred_should_generate_a_deferred_block_with_hydrate_triggers() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 289);
}

#[test]
fn case_290_r3_view_compiler_deferred_should_insert_hydrate_triggers_before_all_other_triggers() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 290);
}

#[test]
fn case_291_r3_view_compiler_deferred_should_emit_enableincrementalhydrationruntime_only_once_per() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 291);
}

#[test]
fn case_292_r3_view_compiler_deferred_should_wire_incremental_hydration_only_on_the_component_whos() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 292);
}

#[test]
fn case_293_r3_view_compiler_deferred_should_generate_a_deferred_block_with_a_when_trigger_that_ha() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 293);
}

#[test]
fn case_294_r3_view_compiler_deferred_should_generate_a_deferred_block_with_an_interaction_trigger() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 294);
}

#[test]
fn case_295_r3_view_compiler_deferred_should_generate_a_deferred_block_with_an_interaction_trigger() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 295);
}

#[test]
fn case_296_r3_view_compiler_deferred_should_generate_a_deferred_block_with_an_interaction_trigger() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 296);
}

#[test]
fn case_297_r3_view_compiler_deferred_should_generate_a_deferred_block_with_implicit_trigger_refer() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 297);
}

#[test]
fn case_298_r3_view_compiler_deferred_should_generate_a_deferred_block_with_implicit_trigger_refer() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 298);
}

#[test]
fn case_299_r3_view_compiler_deferred_should_generate_a_deferred_block_with_default_imports() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 299);
}

#[test]
fn case_300_r3_view_compiler_deferred_should_generate_a_lazy_deferred_block_with_empty_and_placeho() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 300);
}

#[test]
fn case_301_r3_view_compiler_deferred_should_handle_a_component_with_deferred_blocks_that_share_th() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 301);
}

#[test]
fn case_302_r3_view_compiler_deferred_should_generate_a_defer_block_with_a_on_viewport_trigger_tha() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 302);
}

#[test]
fn case_303_r3_view_compiler_deferred_should_generate_a_defer_block_with_a_prefetch_on_viewport_tr() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 303);
}

#[test]
fn case_304_r3_view_compiler_deferred_should_generate_a_defer_block_with_a_hydrate_on_viewport_tri() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 304);
}

#[test]
fn case_305_r3_view_compiler_deferred_should_generate_a_defer_block_with_an_on_idle_trigger_that_h() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 305);
}

#[test]
fn case_306_r3_view_compiler_deferred_should_not_drop_static_import_when_a_sibling_symbol_is_refer() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 306);
}

#[test]
fn case_307_r3_view_compiler_di_di_should_create_factory_methods() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 307);
}

#[test]
fn case_308_r3_view_compiler_di_di_should_create_a_factory_definition_for_an_injectable() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 308);
}

#[test]
fn case_309_r3_view_compiler_di_di_should_create_a_factory_definition_for_an_injectable_with_an_ov() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 309);
}

#[test]
fn case_310_r3_view_compiler_di_di_should_delegate_directly_to_the_alternate_factory_when_setting() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 310);
}

#[test]
fn case_311_r3_view_compiler_di_di_should_not_delegate_directly_to_the_alternate_factory_when_sett() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 311);
}

#[test]
fn case_312_r3_view_compiler_di_di_should_delegate_directly_to_the_alternate_class_factory_when_se() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 312);
}

#[test]
fn case_313_r3_view_compiler_di_di_should_not_delegate_directly_to_the_alternate_class_when_settin() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 313);
}

#[test]
fn case_314_r3_view_compiler_di_di_should_unwrap_forward_refs_when_delegating_to_a_different_class() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 314);
}

#[test]
fn case_315_r3_view_compiler_di_di_should_support_forward_refs_in_a_providedin_clause() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 315);
}

#[test]
fn case_316_r3_view_compiler_di_di_should_have_the_pipe_factory_take_precedence_over_the_injectabl() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 316);
}

#[test]
fn case_317_r3_view_compiler_directives_host_directives_should_create_a_basic_hostdirectives_defin() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 317);
}

#[test]
fn case_318_r3_view_compiler_directives_host_directives_should_create_hostdirective_definitions_fo() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 318);
}

#[test]
fn case_319_r3_view_compiler_directives_host_directives_should_handle_a_forwardref_used_in_hostdir() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 319);
}

#[test]
fn case_320_r3_view_compiler_directives_host_directives_should_handle_the_inputs_and_outputs_optio() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 320);
}

#[test]
fn case_321_r3_view_compiler_directives_host_directives_should_handle_aliases_to_aliased_inputs_an() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 321);
}

#[test]
fn case_322_r3_view_compiler_directives_matching_should_not_match_directives_on_i18n_attribute() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 322);
}

#[test]
fn case_323_r3_view_compiler_directives_matching_should_not_match_directives_on_i18n_prefixed_attr() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 323);
}

#[test]
fn case_324_r3_view_compiler_directives_matching_should_match_directives_on_property_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 324);
}

#[test]
fn case_325_r3_view_compiler_directives_matching_should_match_directives_on_ng_templates() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 325);
}

#[test]
fn case_326_r3_view_compiler_directives_matching_should_match_directives_on_ng_container() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 326);
}

#[test]
fn case_327_r3_view_compiler_directives_matching_should_match_directives_on_ng_template_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 327);
}

#[test]
fn case_328_r3_view_compiler_directives_matching_should_match_structural_directives() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 328);
}

#[test]
fn case_329_r3_view_compiler_directives_matching_should_match_directives_on_element_outputs() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 329);
}

#[test]
fn case_330_r3_view_compiler_i18n_should_allow_repeating_the_same_placeholder() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 330);
}

#[test]
fn case_331_r3_view_compiler_i18n_should_support_i18n_message_with_multiple_pipes() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 331);
}

#[test]
fn case_332_r3_view_compiler_i18n_should_support_i18n_nodes_with_icus_inside() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 332);
}

#[test]
fn case_333_r3_view_compiler_i18n_should_handle_a_component_with_many_i18n_elements() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 333);
}

#[test]
fn case_334_r3_view_compiler_i18n_should_handle_a_component_with_many_i18n_attributes() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 334);
}

#[test]
fn case_335_r3_view_compiler_i18n_blocks_should_support_if_blocks() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 335);
}

#[test]
fn case_336_r3_view_compiler_i18n_blocks_should_support_switch_blocks() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 336);
}

#[test]
fn case_337_r3_view_compiler_i18n_blocks_should_support_for_blocks() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 337);
}

#[test]
fn case_338_r3_view_compiler_i18n_blocks_should_support_defer_blocks() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 338);
}

#[test]
fn case_339_r3_view_compiler_i18n_element_attributes_should_add_the_meaning_and_description_as_jsd() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 339);
}

#[test]
fn case_340_r3_view_compiler_i18n_element_attributes_should_support_i18n_attributes_on_explicit_ng() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 340);
}

#[test]
fn case_341_r3_view_compiler_i18n_element_attributes_should_support_i18n_attributes_on_explicit_ng() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 341);
}

#[test]
fn case_342_r3_view_compiler_i18n_element_attributes_should_support_i18n_attributes_with_interpola() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 342);
}

#[test]
fn case_343_r3_view_compiler_i18n_element_attributes_should_support_i18n_attributes_with_interpola() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 343);
}

#[test]
fn case_344_r3_view_compiler_i18n_element_attributes_should_not_create_translations_for_empty_attr() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 344);
}

#[test]
fn case_345_r3_view_compiler_i18n_element_attributes_should_not_create_translations_for_bound_attr() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 345);
}

#[test]
fn case_346_r3_view_compiler_i18n_element_attributes_should_translate_static_attributes() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 346);
}

#[test]
fn case_347_r3_view_compiler_i18n_element_attributes_should_translate_static_attributes_when_used() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 347);
}

#[test]
fn case_348_r3_view_compiler_i18n_element_attributes_should_support_interpolation() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 348);
}

#[test]
fn case_349_r3_view_compiler_i18n_element_attributes_should_correctly_bind_to_context_in_nested_te() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 349);
}

#[test]
fn case_350_r3_view_compiler_i18n_element_attributes_should_support_complex_expressions_in_interpo() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 350);
}

#[test]
fn case_351_r3_view_compiler_i18n_element_attributes_should_work_correctly_when_placed_on_i18n_roo() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 351);
}

#[test]
fn case_352_r3_view_compiler_i18n_element_attributes_should_sanitize_ids_and_generate_proper_varia() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 352);
}

#[test]
fn case_353_r3_view_compiler_i18n_icu_logic_should_handle_single_icus() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 353);
}

#[test]
fn case_354_r3_view_compiler_i18n_icu_logic_should_properly_escape_quotes_in_content() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 354);
}

#[test]
fn case_355_r3_view_compiler_i18n_icu_logic_should_support_icu_only_templates() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 355);
}

#[test]
fn case_356_r3_view_compiler_i18n_icu_logic_should_generate_i18n_instructions_for_icus_generated_o() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 356);
}

#[test]
fn case_357_r3_view_compiler_i18n_icu_logic_should_handle_icus_with_html() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 357);
}

#[test]
fn case_358_r3_view_compiler_i18n_icu_logic_should_handle_icus_with_expressions() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 358);
}

#[test]
fn case_359_r3_view_compiler_i18n_icu_logic_should_handle_multiple_icus_in_one_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 359);
}

#[test]
fn case_360_r3_view_compiler_i18n_icu_logic_should_handle_multiple_icus_that_share_same_placeholde() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 360);
}

#[test]
fn case_361_r3_view_compiler_i18n_icu_logic_should_handle_nested_icus() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 361);
}

#[test]
fn case_362_r3_view_compiler_i18n_icu_logic_nested_with_interpolations_in_other_blocks() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 362);
}

#[test]
fn case_363_r3_view_compiler_i18n_icu_logic_should_handle_icus_in_different_contexts() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 363);
}

#[test]
fn case_364_r3_view_compiler_i18n_icu_logic_should_handle_icus_with_interpolations() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 364);
}

#[test]
fn case_365_r3_view_compiler_i18n_icu_logic_should_handle_icus_with_named_interpolations() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 365);
}

#[test]
fn case_366_r3_view_compiler_i18n_icu_logic_should_attach_metadata_in_case_an_icu_represents_the_w() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 366);
}

#[test]
fn case_367_r3_view_compiler_i18n_icu_logic_should_produce_proper_messages_when_select_or_plural_k() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 367);
}

#[test]
fn case_368_r3_view_compiler_i18n_icu_logic_should_handle_icus_with_element_tags_as_the_root_messa() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 368);
}

#[test]
fn case_369_r3_view_compiler_i18n_icu_logic_should_handles_icus_with_html_content_that_has_interpo() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 369);
}

#[test]
fn case_370_r3_view_compiler_i18n_line_ending_normalization_should_normalize_line_breaks_for_non_l() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 370);
}

#[test]
fn case_371_r3_view_compiler_i18n_line_ending_normalization_should_normalize_line_breaks_for_non_l() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 371);
}

#[test]
fn case_372_r3_view_compiler_i18n_line_ending_normalization_should_normalize_line_breaks_for_non_l() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 372);
}

#[test]
fn case_373_r3_view_compiler_i18n_line_ending_normalization_should_normalize_line_breaks_for_non_l() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 373);
}

#[test]
fn case_374_r3_view_compiler_i18n_localize_legacy_message_ids_should_not_add_legacy_message_ids_if() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 374);
}

#[test]
fn case_375_r3_view_compiler_i18n_namespaces_should_handle_namespaces_inside_i18n_blocks() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 375);
}

#[test]
fn case_376_r3_view_compiler_i18n_namespaces_should_handle_namespaces_on_i18n_block_containers() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 376);
}

#[test]
fn case_377_r3_view_compiler_i18n_nested_nodes_should_not_produce_instructions_for_empty_content() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 377);
}

#[test]
fn case_378_r3_view_compiler_i18n_nested_nodes_should_ignore_html_comments_within_translated_text() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 378);
}

#[test]
fn case_379_r3_view_compiler_i18n_nested_nodes_should_properly_escape_quotes_in_content() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 379);
}

#[test]
fn case_380_r3_view_compiler_i18n_nested_nodes_should_handle_interpolations_wrapped_in_backticks() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 380);
}

#[test]
fn case_381_r3_view_compiler_i18n_nested_nodes_should_handle_i18n_attributes_with_plain_text_conte() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 381);
}

#[test]
fn case_382_r3_view_compiler_i18n_nested_nodes_should_support_named_interpolations() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 382);
}

#[test]
fn case_383_r3_view_compiler_i18n_nested_nodes_should_support_interpolations_with_complex_expressi() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 383);
}

#[test]
fn case_384_r3_view_compiler_i18n_nested_nodes_should_handle_i18n_attributes_with_bindings_in_cont() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 384);
}

#[test]
fn case_385_r3_view_compiler_i18n_nested_nodes_should_handle_i18n_attributes_with_bindings_and_nes() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 385);
}

#[test]
fn case_386_r3_view_compiler_i18n_nested_nodes_should_handle_i18n_attributes_with_bindings_in_cont() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 386);
}

#[test]
fn case_387_r3_view_compiler_i18n_nested_nodes_should_handle_i18n_attributes_in_nested_templates() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 387);
}

#[test]
fn case_388_r3_view_compiler_i18n_nested_nodes_should_ignore_i18n_attributes_on_self_closing_tags() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 388);
}

#[test]
fn case_389_r3_view_compiler_i18n_nested_nodes_should_handle_i18n_context_in_nested_templates() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 389);
}

#[test]
fn case_390_r3_view_compiler_i18n_nested_nodes_should_handle_i18n_attribute_with_directives() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 390);
}

#[test]
fn case_391_r3_view_compiler_i18n_nested_nodes_should_generate_event_listeners_instructions_before() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 391);
}

#[test]
fn case_392_r3_view_compiler_i18n_nested_nodes_should_handle_ng_content_in_i18n_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 392);
}

#[test]
fn case_393_r3_view_compiler_i18n_nested_nodes_should_handle_ng_content_in_i18n_block() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 393);
}

#[test]
fn case_394_r3_view_compiler_i18n_nested_nodes_should_handle_ng_content_with_i18n_children() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 394);
}

#[test]
fn case_395_r3_view_compiler_i18n_nested_nodes_when_the_last_element_inside_an_i18n_block_has_i18n() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 395);
}

#[test]
fn case_396_r3_view_compiler_i18n_ng_container_ng_template_should_handle_single_translation_messag() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 396);
}

#[test]
fn case_397_r3_view_compiler_i18n_ng_container_ng_template_should_handle_single_translation_messag() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 397);
}

#[test]
fn case_398_r3_view_compiler_i18n_ng_container_ng_template_should_be_able_to_act_as_child_elements() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 398);
}

#[test]
fn case_399_r3_view_compiler_i18n_ng_container_ng_template_should_handle_icus_outside_of_translata() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 399);
}

#[test]
fn case_400_r3_view_compiler_i18n_ng_container_ng_template_should_correctly_propagate_i18n_context() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 400);
}

#[test]
fn case_401_r3_view_compiler_i18n_ng_container_ng_template_should_work_with_icus() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 401);
}

#[test]
fn case_402_r3_view_compiler_i18n_ng_container_ng_template_should_handle_self_closing_tags_as_cont() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 402);
}

#[test]
fn case_403_r3_view_compiler_i18n_ng_container_ng_template_should_not_emit_duplicate_i18n_consts_f() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 403);
}

#[test]
fn case_404_r3_view_compiler_i18n_ng_container_ng_template_should_not_emit_duplicate_i18n_consts_f() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 404);
}

#[test]
fn case_405_r3_view_compiler_i18n_ng_container_ng_template_should_generate_a_self_closing_containe() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 405);
}

#[test]
fn case_406_r3_view_compiler_i18n_ng_container_ng_template_should_not_generate_a_self_closing_cont() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 406);
}

#[test]
fn case_407_r3_view_compiler_i18n_ng_container_ng_template_should_handle_structural_directives() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 407);
}

#[test]
fn case_408_r3_view_compiler_i18n_ng_container_ng_template_should_handle_structural_directives_wit() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 408);
}

#[test]
fn case_409_r3_view_compiler_i18n_ng_container_ng_template_should_handle_templates_in_sibling_i18n() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 409);
}

#[test]
fn case_410_r3_view_compiler_i18n_self_closing_i18n_instructions_should_be_generated_with_text_onl() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 410);
}

#[test]
fn case_411_r3_view_compiler_i18n_self_closing_i18n_instructions_should_be_generated_for_icu_only() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 411);
}

#[test]
fn case_412_r3_view_compiler_i18n_self_closing_i18n_instructions_should_be_generated_within_ng_con() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 412);
}

#[test]
fn case_413_r3_view_compiler_i18n_self_closing_i18n_instructions_should_not_be_generated_in_case_w() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 413);
}

#[test]
fn case_414_r3_view_compiler_i18n_whitespace_preserving_mode_should_keep_inner_content_of_i18n_blo() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 414);
}

#[test]
fn case_415_r3_view_compiler_input_outputs_should_declare_inputs_outputs_on_a_component() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 415);
}

#[test]
fn case_416_r3_view_compiler_input_outputs_should_declare_inputs_outputs_on_a_directive() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 416);
}

#[test]
fn case_417_r3_view_compiler_input_outputs_should_declare_inputs_with_transform_functions() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 417);
}

#[test]
fn case_418_r3_view_compiler_let_should_create_a_simple_let_declaration() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 418);
}

#[test]
fn case_419_r3_view_compiler_let_should_create_multiple_let_declarations_that_depend_on_each_other() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 419);
}

#[test]
fn case_420_r3_view_compiler_let_should_create_a_let_using_a_pipe() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 420);
}

#[test]
fn case_421_r3_view_compiler_let_should_be_able_to_use_let_declarations_in_event_listeners() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 421);
}

#[test]
fn case_422_r3_view_compiler_let_should_be_able_to_use_let_declarations_in_child_views() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 422);
}

#[test]
fn case_423_r3_view_compiler_let_should_share_let_declarations_between_parent_and_child_views() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 423);
}

#[test]
fn case_424_r3_view_compiler_let_should_be_able_to_use_let_declarations_in_event_listeners_inside() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 424);
}

#[test]
fn case_425_r3_view_compiler_let_should_be_able_to_use_local_references_in_let_declarations() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 425);
}

#[test]
fn case_426_r3_view_compiler_let_should_be_able_to_use_forward_references_defined_after_the_let_de() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 426);
}

#[test]
fn case_427_r3_view_compiler_let_should_be_able_to_use_for_loop_variables_in_let_declarations() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 427);
}

#[test]
fn case_428_r3_view_compiler_let_should_transform_an_invalid_let_reference_to_a_placeholder() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 428);
}

#[test]
fn case_429_r3_view_compiler_let_should_remove_a_single_unused_let_declaration() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 429);
}

#[test]
fn case_430_r3_view_compiler_let_should_remove_a_chain_of_unused_let_declarations() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 430);
}

#[test]
fn case_431_r3_view_compiler_let_should_remove_only_the_unused_let_declarations_from_the_middle_of() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 431);
}

#[test]
fn case_432_r3_view_compiler_let_should_not_remove_let_declarations_that_are_only_used_in_an_event() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 432);
}

#[test]
fn case_433_r3_view_compiler_let_should_not_remove_let_declarations_that_are_only_used_in_a_child() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 433);
}

#[test]
fn case_434_r3_view_compiler_let_should_give_precedence_to_local_let_definition_over_one_from_a_pa() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 434);
}

#[test]
fn case_435_r3_view_compiler_let_should_not_optimize_away_declarelet_if_expression_is_using_a_pipe() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 435);
}

#[test]
fn case_436_r3_view_compiler_let_should_handle_an_let_used_only_directly_inside_i18n() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 436);
}

#[test]
fn case_437_r3_view_compiler_let_should_handle_an_let_referenced_inside_a_child_view_inside_i18n() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 437);
}

#[test]
fn case_438_r3_view_compiler_let_should_handle_an_let_referenced_inside_i18n_and_in_a_child_view() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 438);
}

#[test]
fn case_439_r3_view_compiler_let_should_handle_an_let_preceded_by_an_element_with_i18n() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 439);
}

#[test]
fn case_440_r3_view_compiler_listener_should_create_listener_instruction_on_element() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 440);
}

#[test]
fn case_441_r3_view_compiler_listener_should_create_listener_instruction_on_other_components() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 441);
}

#[test]
fn case_442_r3_view_compiler_listener_should_create_multiple_listener_instructions_that_share_a_vi() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 442);
}

#[test]
fn case_443_r3_view_compiler_listener_local_refs_in_listeners_defined_before_the_local_refs() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 443);
}

#[test]
fn case_444_r3_view_compiler_listener_should_chain_multiple_listeners_on_the_same_element() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 444);
}

#[test]
fn case_445_r3_view_compiler_listener_should_chain_multiple_listeners_across_elements() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 445);
}

#[test]
fn case_446_r3_view_compiler_listener_should_chain_multiple_listeners_on_the_same_template() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 446);
}

#[test]
fn case_447_r3_view_compiler_listener_should_not_generate_the_event_argument_if_it_is_not_being_us() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 447);
}

#[test]
fn case_448_r3_view_compiler_listener_should_not_generate_the_event_argument_if_it_is_not_being_us() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 448);
}

#[test]
fn case_449_r3_view_compiler_listener_should_generate_the_event_argument_if_it_is_being_used_in_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 449);
}

#[test]
fn case_450_r3_view_compiler_listener_should_generate_host_listeners_for_a_decorator_on_a_property() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 450);
}

#[test]
fn case_451_r3_view_compiler_listener_should_assume_event_is_referring_to_the_event_variable_in_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 451);
}

#[test]
fn case_452_r3_view_compiler_listener_should_preserve_accesses_to_event_if_it_is_done_through_this() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 452);
}

#[test]
fn case_453_r3_view_compiler_listener_should_not_assume_that_event_is_referring_to_an_event_object() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 453);
}

#[test]
fn case_454_r3_view_compiler_listener_should_assume_event_is_referring_to_the_event_variable_in_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 454);
}

#[test]
fn case_455_r3_view_compiler_listener_should_preserve_accesses_to_event_if_it_is_done_through_this() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 455);
}

#[test]
fn case_456_r3_view_compiler_listener_should_generate_the_view_restoration_statements_if_a_keyed_w() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 456);
}

#[test]
fn case_457_r3_view_compiler_listener_should_reference_correct_context_in_listener_inside_embedded() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 457);
}

#[test]
fn case_458_r3_view_compiler_listener_should_generate_a_simple_two_way_binding() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 458);
}

#[test]
fn case_459_r3_view_compiler_listener_should_generate_a_nested_two_way_binding() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 459);
}

#[test]
fn case_460_r3_view_compiler_listener_should_generate_listener_with_multiple_statements() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 460);
}

#[test]
fn case_461_r3_view_compiler_listener_should_maintain_the_binding_order_between_plain_listeners_an() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 461);
}

#[test]
fn case_462_r3_view_compiler_listener_should_generate_a_two_way_binding_to_a_for_loop_variable_tha() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 462);
}

#[test]
fn case_463_r3_view_compiler_listener_should_generate_a_two_way_binding_to_a_any_expression() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 463);
}

#[test]
fn case_464_r3_view_compiler_listener_should_not_generate_restore_reset_view_when_listener_does_no() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 464);
}

#[test]
fn case_465_r3_view_compiler_providers_should_emit_the_providersfeature_feature_when_providers_and() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 465);
}

#[test]
fn case_466_r3_view_compiler_providers_should_emit_the_providersfeature_feature_when_providers_onl() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 466);
}

#[test]
fn case_467_r3_view_compiler_providers_should_emit_the_providersfeature_feature_when_viewproviders() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 467);
}

#[test]
fn case_468_r3_view_compiler_providers_should_not_emit_the_providersfeature_feature_when_no_provid() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 468);
}

#[test]
fn case_469_r3_view_compiler_styling_binding_slots_should_count_only_non_style_and_non_class_host() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 469);
}

#[test]
fn case_470_r3_view_compiler_styling_binding_slots_should_count_only_non_style_and_non_class_host() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 470);
}

#[test]
fn case_471_r3_view_compiler_styling_binding_slots_should_generate_the_correct_amount_of_host_bind() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 471);
}

#[test]
fn case_472_r3_view_compiler_styling_chaining_should_chain_classprop_instruction_calls() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 472);
}

#[test]
fn case_473_r3_view_compiler_styling_chaining_should_chain_styleprop_instruction_calls() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 473);
}

#[test]
fn case_474_r3_view_compiler_styling_chaining_should_chain_mixed_styleprop_and_classprop_calls() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 474);
}

#[test]
fn case_475_r3_view_compiler_styling_chaining_should_chain_style_interpolations_of_the_same_kind() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 475);
}

#[test]
fn case_476_r3_view_compiler_styling_chaining_should_chain_style_interpolations_of_multiple_kinds() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 476);
}

#[test]
fn case_477_r3_view_compiler_styling_chaining_should_break_into_multiple_chains_if_there_are_other() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 477);
}

#[test]
fn case_478_r3_view_compiler_styling_chaining_should_break_into_multiple_chains_if_there_are_other() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 478);
}

#[test]
fn case_479_r3_view_compiler_styling_chaining_should_chain_styling_instructions_inside_host_bindin() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 479);
}

#[test]
fn case_480_r3_view_compiler_styling_class_bindings_should_create_class_styling_instructions_on_th() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 480);
}

#[test]
fn case_481_r3_view_compiler_styling_class_bindings_should_place_initial_multi_singular_and_applic() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 481);
}

#[test]
fn case_482_r3_view_compiler_styling_class_bindings_should_not_generate_the_styling_apply_instruct() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 482);
}

#[test]
fn case_483_r3_view_compiler_styling_class_bindings_should_not_create_instructions_for_empty_class() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 483);
}

#[test]
fn case_484_r3_view_compiler_styling_class_bindings_should_support_class_bindings_on_structural_el() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 484);
}

#[test]
fn case_485_r3_view_compiler_styling_class_bindings_should_handle_class_that_shares_its_name_with() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 485);
}

#[test]
fn case_486_r3_view_compiler_styling_class_bindings_should_handle_bindings_to_classes_with_special() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 486);
}

#[test]
fn case_487_r3_view_compiler_styling_class_bindings_should_handle_bindings_to_classes_with_special() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 487);
}

#[test]
fn case_488_r3_view_compiler_styling_component_animations_should_pass_in_the_component_metadata_an() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 488);
}

#[test]
fn case_489_r3_view_compiler_styling_component_animations_should_include_animations_even_if_the_pr() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 489);
}

#[test]
fn case_490_r3_view_compiler_styling_component_animations_should_generate_any_animation_triggers_i() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 490);
}

#[test]
fn case_491_r3_view_compiler_styling_component_animations_should_generate_animation_listeners() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 491);
}

#[test]
fn case_492_r3_view_compiler_styling_component_animations_should_generate_animation_host_binding_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 492);
}

#[test]
fn case_493_r3_view_compiler_styling_component_styles_should_pass_in_the_component_metadata_styles() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 493);
}

#[test]
fn case_494_r3_view_compiler_styling_component_styles_should_pass_in_the_component_metadata_styles() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 494);
}

#[test]
fn case_495_r3_view_compiler_styling_component_styles_should_pass_in_styles_but_skip_shimming_the() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 495);
}

#[test]
fn case_496_r3_view_compiler_styling_component_styles_should_pass_in_the_component_metadata_styles() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 496);
}

#[test]
fn case_497_r3_view_compiler_styling_host_bindings_should_generate_style_class_instructions_for_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 497);
}

#[test]
fn case_498_r3_view_compiler_styling_host_bindings_should_generate_style_class_instructions_for_mu() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 498);
}

#[test]
fn case_499_r3_view_compiler_styling_host_bindings_should_generate_override_instructions_for_only() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 499);
}

#[test]
fn case_500_r3_view_compiler_styling_host_bindings_should_support_class_interpolation() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 500);
}

#[test]
fn case_501_r3_view_compiler_styling_host_bindings_should_support_style_interpolation() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 501);
}

#[test]
fn case_502_r3_view_compiler_styling_host_bindings_should_generate_styling_instructions_for_multip() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 502);
}

#[test]
fn case_503_r3_view_compiler_styling_host_bindings_should_not_mangle_css_custom_property_names() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 503);
}

#[test]
fn case_504_r3_view_compiler_styling_interpolations_should_generate_the_proper_update_instructions() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 504);
}

#[test]
fn case_505_r3_view_compiler_styling_interpolations_should_generate_the_proper_update_instructions() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 505);
}

#[test]
fn case_506_r3_view_compiler_styling_interpolations_should_generate_update_instructions_for_interp() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 506);
}

#[test]
fn case_507_r3_view_compiler_styling_interpolations_should_generate_update_instructions_for_interp() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 507);
}

#[test]
fn case_508_r3_view_compiler_styling_interpolations_should_generate_update_instructions_for_interp() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 508);
}

#[test]
fn case_509_r3_view_compiler_styling_mixed_style_and_class_should_split_style_and_class_bindings_i() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 509);
}

#[test]
fn case_510_r3_view_compiler_styling_mixed_style_and_class_should_stamp_out_pipe_definitions_in_th() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 510);
}

#[test]
fn case_511_r3_view_compiler_styling_mixed_style_and_class_should_properly_offset_multiple_style_p() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 511);
}

#[test]
fn case_512_r3_view_compiler_styling_mixed_style_and_class_should_always_generate_advance_statemen() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 512);
}

#[test]
fn case_513_r3_view_compiler_styling_style_bindings_should_create_style_instructions_on_the_elemen() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 513);
}

#[test]
fn case_514_r3_view_compiler_styling_style_bindings_should_correctly_count_the_total_slots_require() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 514);
}

#[test]
fn case_515_r3_view_compiler_styling_style_bindings_should_place_initial_multi_singular_and_applic() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 515);
}

#[test]
fn case_516_r3_view_compiler_styling_style_bindings_should_assign_a_sanitizer_instance_to_the_elem() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 516);
}

#[test]
fn case_517_r3_view_compiler_styling_style_bindings_should_support_style_foo_suffix_style_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 517);
}

#[test]
fn case_518_r3_view_compiler_styling_style_bindings_should_not_create_instructions_for_empty_style() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 518);
}

#[test]
fn case_519_r3_view_compiler_styling_style_bindings_should_support_style_bindings_with_a_colon_at() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 519);
}

#[test]
fn case_520_r3_view_compiler_styling_style_bindings_should_handle_duplicate_style_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 520);
}

#[test]
fn case_521_r3_view_compiler_styling_style_bindings_should_not_mangle_css_custom_property_names() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 521);
}

#[test]
fn case_522_r3_view_compiler_template_should_correctly_bind_to_context_in_nested_template() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 522);
}

#[test]
fn case_523_r3_view_compiler_template_should_correctly_bind_to_context_in_nested_template_with_man() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 523);
}

#[test]
fn case_524_r3_view_compiler_template_should_correctly_bind_to_implicit_receiver_in_template() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 524);
}

#[test]
fn case_525_r3_view_compiler_template_should_support_ngfor_context_variables() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 525);
}

#[test]
fn case_526_r3_view_compiler_template_should_support_ngfor_context_variables_in_parent_views() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 526);
}

#[test]
fn case_527_r3_view_compiler_template_should_correctly_skip_contexts_as_needed() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 527);
}

#[test]
fn case_528_r3_view_compiler_template_should_support_ng_template() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 528);
}

#[test]
fn case_529_r3_view_compiler_template_should_support_local_refs_on_ng_template() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 529);
}

#[test]
fn case_530_r3_view_compiler_template_should_support_directive_outputs_on_ng_template() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 530);
}

#[test]
fn case_531_r3_view_compiler_template_should_allow_directive_inputs_as_an_interpolated_prop_on_ng() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 531);
}

#[test]
fn case_532_r3_view_compiler_template_should_allow_directive_inputs_as_an_interpolated_prop_on_ng() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 532);
}

#[test]
fn case_533_r3_view_compiler_template_should_create_unique_template_function_names_even_for_simila() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 533);
}

#[test]
fn case_534_r3_view_compiler_template_should_create_unique_template_function_names_for_ng_content() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 534);
}

#[test]
fn case_535_r3_view_compiler_template_should_create_unique_listener_function_names_even_for_simila() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 535);
}

#[test]
fn case_536_r3_view_compiler_template_should_support_pipes_in_template_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 536);
}

#[test]
fn case_537_r3_view_compiler_template_should_safely_nest_ternary_operations() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 537);
}

#[test]
fn case_538_r3_view_compiler_template_should_handle_shorthand_property_declarations_in_templates() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 538);
}

#[test]
fn case_539_r3_view_compiler_template_should_handle_a_bindings_on_plain_ng_template_elements() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 539);
}

#[test]
fn case_540_r3_view_compiler_template_should_allow_self_closing_custom_elements_in_templates() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 540);
}

#[test]
fn case_541_r3_view_compiler_template_should_not_confuse_self_closing_tag_for_an_end_tag() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 541);
}

#[test]
fn case_542_r3_view_compiler_template_should_handle_structural_directive_on_ng_template() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 542);
}

#[test]
fn case_543_r3_view_compiler_template_should_handle_self_closing_structural_directives() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 543);
}

#[test]
fn case_544_r3_view_compiler_template_should_handle_ngfor_context_variables_when_used_in_bindings() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 544);
}

#[test]
fn case_545_r3_view_compiler_template_should_handle_attribute_bindings_inside_an_ng_template() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 545);
}

#[test]
fn case_546_r3_view_compiler_template_should_handle_implict_contezt_in_ng_template() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 546);
}

#[test]
fn case_547_r3_view_compiler_template_should_break_large_element_creation_chains() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 547);
}

#[test]
fn case_548_service_decorator_should_compile_a_basic_service() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 548);
}

#[test]
fn case_549_service_decorator_should_compile_a_service_with_a_factory() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 549);
}

#[test]
fn case_550_service_decorator_should_compile_a_service_with_autoprovided_false() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 550);
}

#[test]
fn case_551_service_decorator_should_compile_a_service_with_autoprovided_true() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 551);
}

#[test]
fn case_552_service_decorator_should_compile_a_service_with_generic_arguments() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 552);
}

#[test]
fn case_553_signal_inputs_should_capture_signal_based_input_flag_in_directive_definition() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 553);
}

#[test]
fn case_554_signal_inputs_should_capture_signal_based_input_flag_in_component_definition() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 554);
}

#[test]
fn case_555_signal_inputs_should_handle_a_mix_of_zone_and_signal_inputs() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 555);
}

#[test]
fn case_556_signal_inputs_should_not_capture_the_transform_function_in_the_compiled_js_for_signal() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 556);
}

#[test]
fn case_557_signal_inputs_should_support_complex_transform_functions_unlike_the_requirements_with() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 557);
}

#[test]
fn case_558_signal_queries_should_generate_signal_based_query_instructions_for_a_directive() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 558);
}

#[test]
fn case_559_signal_queries_should_generate_signal_based_query_instructions_for_a_component() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 559);
}

#[test]
fn case_560_signal_queries_should_handle_a_mix_of_decorator_based_and_signal_based_queries() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 560);
}

#[test]
fn case_561_source_mapping_external_templates_should_create_external_template_source_mapping_linke() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 561);
}

#[test]
fn case_562_source_mapping_external_templates_should_create_correct_mappings_when_templateurl_is_i() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 562);
}

#[test]
fn case_563_source_mapping_external_templates_should_handle_unusual_escaped_chars_when_source_mapp() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 563);
}

#[test]
fn case_564_source_mapping_inline_templates_should_map_simple_element_with_content_partial_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 564);
}

#[test]
fn case_565_source_mapping_inline_templates_should_map_void_element_partial_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 565);
}

#[test]
fn case_566_source_mapping_inline_templates_should_map_a_mix_of_interpolated_and_static_content_pa() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 566);
}

#[test]
fn case_567_source_mapping_inline_templates_should_map_a_complex_interpolated_expression_partial_c() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 567);
}

#[test]
fn case_568_source_mapping_inline_templates_should_map_interpolated_properties_partial_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 568);
}

#[test]
fn case_569_source_mapping_inline_templates_should_map_interpolation_with_pipe_partial_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 569);
}

#[test]
fn case_570_source_mapping_inline_templates_should_map_a_simple_input_binding_expression_partial_c() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 570);
}

#[test]
fn case_571_source_mapping_inline_templates_should_map_a_complex_input_binding_expression_partial() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 571);
}

#[test]
fn case_572_source_mapping_inline_templates_should_map_a_longhand_input_binding_expression_partial() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 572);
}

#[test]
fn case_573_source_mapping_inline_templates_should_map_a_simple_output_binding_expression_partial() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 573);
}

#[test]
fn case_574_source_mapping_inline_templates_should_map_a_complex_output_binding_expression_partial() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 574);
}

#[test]
fn case_575_source_mapping_inline_templates_should_map_a_longhand_output_binding_expression_partia() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 575);
}

#[test]
fn case_576_source_mapping_inline_templates_should_map_a_two_way_binding_expression_partial_compil() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 576);
}

#[test]
fn case_577_source_mapping_inline_templates_should_map_a_longhand_two_way_binding_expression_parti() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 577);
}

#[test]
fn case_578_source_mapping_inline_templates_should_map_a_class_input_binding_partial_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 578);
}

#[test]
fn case_579_source_mapping_inline_templates_should_map_ngif_scenario_partial_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 579);
}

#[test]
fn case_580_source_mapping_inline_templates_should_map_ng_template_ngif_scenario_partial_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 580);
}

#[test]
fn case_581_source_mapping_inline_templates_should_map_ngfor_scenario_partial_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 581);
}

#[test]
fn case_582_source_mapping_inline_templates_should_map_ng_template_ngfor_scenario_partial_compile() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 582);
}

#[test]
fn case_583_source_mapping_inline_templates_should_map_default_and_selected_projection_partial_com() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 583);
}

#[test]
fn case_584_source_mapping_inline_templates_should_create_simple_i18n_message_source_mapping_parti() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 584);
}

#[test]
fn case_585_source_mapping_inline_templates_should_create_placeholder_i18n_message_source_mappings() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 585);
}

#[test]
fn case_586_source_mapping_inline_templates_should_handle_encoded_entities_in_i18n_message_source() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 586);
}

#[test]
fn case_587_source_mapping_inline_templates_should_correctly_handle_collapsed_whitespace_in_interp() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 587);
}

#[test]
fn case_588_source_mapping_inline_templates_should_correctly_handle_collapsed_whitespace_in_elemen() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 588);
}

#[test]
fn case_589_source_mapping_inline_templates_should_create_tag_container_placeholder_i18n_message_s() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 589);
}

#[test]
fn case_590_source_mapping_inline_templates_should_create_simple_string_inline_template_source_map() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 590);
}

#[test]
fn case_591_source_mapping_inline_templates_should_create_correct_inline_template_source_mapping_w() {
    run_compliance_test_by_index(ComplianceSuiteMode::PartialCompile, 591);
}
