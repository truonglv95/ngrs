//! 1:1 port of `@angular/compiler-cli/test/compliance/full/full_compile_spec.ts`
//! (Shard 2/11: cases 60..=119 of 620).

#![allow(clippy::needless_raw_string_hashes)]
#[path = "conformance_ngtsc_main_cli/env.rs"]
mod env;

#[path = "conformance_ngtsc_main_cli/compliance_harness.rs"]
mod compliance_harness;

use compliance_harness::{ComplianceSuiteMode, run_compliance_test_by_index};

#[test]
fn case_060_r3_compiler_compliance_components_and_directives_standalone_should_generate_dependenci() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 60);
}

#[test]
fn case_061_r3_compiler_compliance_components_and_directives_standalone_should_support_recursivity() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 61);
}

#[test]
fn case_062_r3_compiler_compliance_components_and_directives_standalone_should_optimize_injector_i() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 62);
}

#[test]
fn case_063_r3_compiler_compliance_components_and_directives_standalone_should_handle_a_forwardref() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 63);
}

#[test]
fn case_064_r3_compiler_compliance_components_and_directives_standalone_should_properly_compile_fo() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 64);
}

#[test]
fn case_065_r3_compiler_compliance_components_and_directives_template_variables_should_support_emb() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 65);
}

#[test]
fn case_066_r3_compiler_compliance_components_and_directives_template_variables_should_support_a_l() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 66);
}

#[test]
fn case_067_r3_compiler_compliance_components_and_directives_template_variables_should_support_acc() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 67);
}

#[test]
fn case_068_r3_compiler_compliance_components_and_directives_template_variables_should_generate_co() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 68);
}

#[test]
fn case_069_r3_compiler_compliance_components_and_directives_value_composition_should_instantiate() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 69);
}

#[test]
fn case_070_r3_compiler_compliance_components_and_directives_value_composition_should_support_comp() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 70);
}

#[test]
fn case_071_r3_compiler_compliance_components_and_directives_value_composition_should_convert_my_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 71);
}

#[test]
fn case_072_r3_compiler_compliance_components_and_directives_value_composition_should_support_comp() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 72);
}

#[test]
fn case_073_r3_compiler_compliance_components_and_directives_value_composition_should_not_treat_el() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 73);
}

#[test]
fn case_074_r3_compiler_compliance_components_and_directives_value_composition_should_support_stru() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 74);
}

#[test]
fn case_075_r3_compiler_compliance_components_and_directives_value_composition_should_support_arra() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 75);
}

#[test]
fn case_076_r3_compiler_compliance_components_and_directives_value_composition_should_support_9_bi() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 76);
}

#[test]
fn case_077_r3_compiler_compliance_components_and_directives_value_composition_should_support_spre() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 77);
}

#[test]
fn case_078_r3_compiler_compliance_components_and_directives_value_composition_should_support_obje() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 78);
}

#[test]
fn case_079_r3_compiler_compliance_components_and_directives_value_composition_should_support_obje() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 79);
}

#[test]
fn case_080_r3_compiler_compliance_components_and_directives_value_composition_should_support_void() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 80);
}

#[test]
fn case_081_r3_compiler_compliance_components_and_directives_value_composition_should_support_expr() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 81);
}

#[test]
fn case_082_r3_compiler_compliance_components_and_directives_value_composition_should_support_numb() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 82);
}

#[test]
fn case_083_r3_compiler_compliance_components_and_directives_value_composition_should_support_temp() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 83);
}

#[test]
fn case_084_r3_compiler_compliance_components_and_directives_value_composition_should_support_tagg() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 84);
}

#[test]
fn case_085_r3_compiler_compliance_components_and_directives_value_composition_should_optimize_reg() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 85);
}

#[test]
fn case_086_r3_compiler_compliance_components_and_directives_value_composition_should_not_optimize() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 86);
}

#[test]
fn case_087_r3_compiler_compliance_components_and_directives_value_composition_should_not_optimize() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 87);
}

#[test]
fn case_088_r3_compiler_compliance_components_and_directives_value_composition_should_support_rest() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 88);
}

#[test]
fn case_089_r3_compiler_compliance_components_and_directives_value_composition_should_support_doll() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 89);
}

#[test]
fn case_090_r3_compiler_compliance_components_and_directives_value_composition_should_support_inli() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 90);
}

#[test]
fn case_091_r3_compiler_compliance_elements_should_handle_svg() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 91);
}

#[test]
fn case_092_r3_compiler_compliance_elements_should_handle_svg_with_an_embedded_ng_template() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 92);
}

#[test]
fn case_093_r3_compiler_compliance_elements_should_handle_mathml() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 93);
}

#[test]
fn case_094_r3_compiler_compliance_elements_should_translate_dom_structure() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 94);
}

#[test]
fn case_095_r3_compiler_compliance_elements_should_support_namespaced_attributes() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 95);
}

#[test]
fn case_096_r3_compiler_compliance_elements_should_support_ng_container() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 96);
}

#[test]
fn case_097_r3_compiler_compliance_elements_should_generate_self_closing_elementcontainer_instruct() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 97);
}

#[test]
fn case_098_r3_compiler_compliance_elements_should_bind_to_element_properties() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 98);
}

#[test]
fn case_099_r3_compiler_compliance_elements_should_reserve_slots_for_pure_functions() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 99);
}

#[test]
fn case_100_r3_compiler_compliance_elements_should_reserve_slots_for_pure_functions_in_host_bindin() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 100);
}

#[test]
fn case_101_r3_compiler_compliance_elements_should_bind_to_class_and_style_names() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 101);
}

#[test]
fn case_102_r3_compiler_compliance_elements_should_de_duplicate_attribute_arrays() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 102);
}

#[test]
fn case_103_r3_compiler_compliance_elements_should_specify_security_sensitive_constant_attributes() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 103);
}

#[test]
fn case_104_r3_compiler_compliance_elements_should_validate_iframe_attributes() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 104);
}

#[test]
fn case_105_r3_compiler_compliance_elements_should_support_namespaces_on_attributes() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 105);
}

#[test]
fn case_106_r3_compiler_compliance_ng_modules_should_define_a_basic_ngmodule_full_local() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 106);
}

#[test]
fn case_107_r3_compiler_compliance_ng_modules_should_define_an_ngmodule_with_declarations_and_boot() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 107);
}

#[test]
fn case_108_r3_compiler_compliance_ng_modules_should_define_an_ngmodule_and_injector_with_provider() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 108);
}

#[test]
fn case_109_r3_compiler_compliance_ng_modules_should_define_ngmodules_with_imports_and_exports() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 109);
}

#[test]
fn case_110_r3_compiler_compliance_ng_modules_should_not_process_ngmodules_that_are_marked_jit() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 110);
}

#[test]
fn case_111_r3_compiler_compliance_ng_modules_should_handle_ngmodules_that_extend_other_classes() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 111);
}

#[test]
fn case_112_r3_compiler_compliance_ng_modules_should_not_pass_along_empty_array_fields_to_the_decl() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 112);
}

#[test]
fn case_113_r3_compiler_compliance_ng_modules_should_handle_providers_passed_in_as_a_variable() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 113);
}

#[test]
fn case_114_r3_compiler_compliance_ng_modules_should_exercise_all_ngmodule_options_in_local_and_op() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 114);
}

#[test]
fn case_115_r3_view_compiler_should_be_able_to_generate_the_todo_example() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 115);
}

#[test]
fn case_116_r3_view_compiler_should_handle_binary_and_unary_operators() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 116);
}

#[test]
fn case_117_r3_view_compiler_should_handle_binary_and_unary_operators_with_legacyoptionalchaining() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 117);
}

#[test]
fn case_118_r3_view_compiler_animations_should_generate_animate_enter_instructions_on_element_with() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 118);
}

#[test]
fn case_119_r3_view_compiler_animations_should_generate_animate_enter_instructions_on_element_with() {
    run_compliance_test_by_index(ComplianceSuiteMode::FullCompile, 119);
}
