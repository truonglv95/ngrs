//! 1:1 port of `@angular/compiler-cli/test/compliance/declaration-only/declaration_only_emit_spec.ts`
//! (Shard 2/11: cases 60..=119 of 630).

#![allow(clippy::needless_raw_string_hashes)]
#[path = "conformance_ngtsc_main_cli/env.rs"]
mod env;

#[path = "conformance_ngtsc_main_cli/compliance_harness.rs"]
mod compliance_harness;

use compliance_harness::{ComplianceSuiteMode, run_compliance_test_by_index};

#[test]
fn case_060_r3_compiler_compliance_components_and_directives_template_variables_should_support_emb() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 60);
}

#[test]
fn case_061_r3_compiler_compliance_components_and_directives_template_variables_should_support_a_l() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 61);
}

#[test]
fn case_062_r3_compiler_compliance_components_and_directives_template_variables_should_support_acc() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 62);
}

#[test]
fn case_063_r3_compiler_compliance_components_and_directives_template_variables_should_generate_co() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 63);
}

#[test]
fn case_064_r3_compiler_compliance_components_and_directives_value_composition_should_instantiate() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 64);
}

#[test]
fn case_065_r3_compiler_compliance_components_and_directives_value_composition_should_support_comp() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 65);
}

#[test]
fn case_066_r3_compiler_compliance_components_and_directives_value_composition_should_convert_my_a() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 66);
}

#[test]
fn case_067_r3_compiler_compliance_components_and_directives_value_composition_should_support_comp() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 67);
}

#[test]
fn case_068_r3_compiler_compliance_components_and_directives_value_composition_should_not_treat_el() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 68);
}

#[test]
fn case_069_r3_compiler_compliance_components_and_directives_value_composition_should_support_stru() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 69);
}

#[test]
fn case_070_r3_compiler_compliance_components_and_directives_value_composition_should_support_arra() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 70);
}

#[test]
fn case_071_r3_compiler_compliance_components_and_directives_value_composition_should_support_9_bi() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 71);
}

#[test]
fn case_072_r3_compiler_compliance_components_and_directives_value_composition_should_support_spre() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 72);
}

#[test]
fn case_073_r3_compiler_compliance_components_and_directives_value_composition_should_support_obje() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 73);
}

#[test]
fn case_074_r3_compiler_compliance_components_and_directives_value_composition_should_support_obje() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 74);
}

#[test]
fn case_075_r3_compiler_compliance_components_and_directives_value_composition_should_support_void() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 75);
}

#[test]
fn case_076_r3_compiler_compliance_components_and_directives_value_composition_should_support_expr() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 76);
}

#[test]
fn case_077_r3_compiler_compliance_components_and_directives_value_composition_should_support_numb() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 77);
}

#[test]
fn case_078_r3_compiler_compliance_components_and_directives_value_composition_should_support_temp() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 78);
}

#[test]
fn case_079_r3_compiler_compliance_components_and_directives_value_composition_should_support_tagg() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 79);
}

#[test]
fn case_080_r3_compiler_compliance_components_and_directives_value_composition_should_optimize_reg() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 80);
}

#[test]
fn case_081_r3_compiler_compliance_components_and_directives_value_composition_should_not_optimize() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 81);
}

#[test]
fn case_082_r3_compiler_compliance_components_and_directives_value_composition_should_not_optimize() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 82);
}

#[test]
fn case_083_r3_compiler_compliance_components_and_directives_value_composition_should_support_rest() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 83);
}

#[test]
fn case_084_r3_compiler_compliance_components_and_directives_value_composition_should_support_doll() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 84);
}

#[test]
fn case_085_r3_compiler_compliance_components_and_directives_value_composition_should_support_inli() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 85);
}

#[test]
fn case_086_r3_compiler_compliance_elements_should_handle_svg() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 86);
}

#[test]
fn case_087_r3_compiler_compliance_elements_should_handle_svg_with_an_embedded_ng_template() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 87);
}

#[test]
fn case_088_r3_compiler_compliance_elements_should_handle_mathml() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 88);
}

#[test]
fn case_089_r3_compiler_compliance_elements_should_translate_dom_structure() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 89);
}

#[test]
fn case_090_r3_compiler_compliance_elements_should_support_namespaced_attributes() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 90);
}

#[test]
fn case_091_r3_compiler_compliance_elements_should_support_ng_container() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 91);
}

#[test]
fn case_092_r3_compiler_compliance_elements_should_generate_self_closing_elementcontainer_instruct() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 92);
}

#[test]
fn case_093_r3_compiler_compliance_elements_should_bind_to_element_properties() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 93);
}

#[test]
fn case_094_r3_compiler_compliance_elements_should_reserve_slots_for_pure_functions() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 94);
}

#[test]
fn case_095_r3_compiler_compliance_elements_should_reserve_slots_for_pure_functions_in_host_bindin() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 95);
}

#[test]
fn case_096_r3_compiler_compliance_elements_should_bind_to_class_and_style_names() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 96);
}

#[test]
fn case_097_r3_compiler_compliance_elements_should_de_duplicate_attribute_arrays() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 97);
}

#[test]
fn case_098_r3_compiler_compliance_elements_should_specify_security_sensitive_constant_attributes() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 98);
}

#[test]
fn case_099_r3_compiler_compliance_elements_should_validate_iframe_attributes() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 99);
}

#[test]
fn case_100_r3_compiler_compliance_elements_should_support_namespaces_on_attributes() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 100);
}

#[test]
fn case_101_r3_compiler_compliance_ng_modules_should_define_a_basic_ngmodule_linked() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 101);
}

#[test]
fn case_102_r3_compiler_compliance_ng_modules_should_define_a_basic_ngmodule_full_local() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 102);
}

#[test]
fn case_103_r3_compiler_compliance_ng_modules_should_define_an_ngmodule_with_declarations_and_boot() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 103);
}

#[test]
fn case_104_r3_compiler_compliance_ng_modules_should_define_an_ngmodule_with_declarations_and_boot() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 104);
}

#[test]
fn case_105_r3_compiler_compliance_ng_modules_should_define_an_ngmodule_and_injector_with_provider() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 105);
}

#[test]
fn case_106_r3_compiler_compliance_ng_modules_should_define_ngmodules_with_imports_and_exports() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 106);
}

#[test]
fn case_107_r3_compiler_compliance_ng_modules_should_define_ngmodules_with_imports_and_exports_jit() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 107);
}

#[test]
fn case_108_r3_compiler_compliance_ng_modules_should_not_process_ngmodules_that_are_marked_jit() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 108);
}

#[test]
fn case_109_r3_compiler_compliance_ng_modules_should_handle_ngmodules_that_extend_other_classes() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 109);
}

#[test]
fn case_110_r3_compiler_compliance_ng_modules_should_not_pass_along_empty_array_fields_to_the_decl() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 110);
}

#[test]
fn case_111_r3_compiler_compliance_ng_modules_should_handle_providers_passed_in_as_a_variable() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 111);
}

#[test]
fn case_112_r3_view_compiler_should_be_able_to_generate_the_todo_example() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 112);
}

#[test]
fn case_113_r3_view_compiler_should_handle_binary_and_unary_operators() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 113);
}

#[test]
fn case_114_r3_view_compiler_animations_should_generate_animate_enter_instructions_on_element_with() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 114);
}

#[test]
fn case_115_r3_view_compiler_animations_should_generate_animate_enter_instructions_on_element_with() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 115);
}

#[test]
fn case_116_r3_view_compiler_animations_should_generate_animate_enter_instructions_with_host_bindi() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 116);
}

#[test]
fn case_117_r3_view_compiler_animations_should_generate_animate_enter_instructions_with_host_bindi() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 117);
}

#[test]
fn case_118_r3_view_compiler_animations_should_generate_animate_enter_instructions_on_element_with() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 118);
}

#[test]
fn case_119_r3_view_compiler_animations_should_generate_animate_enter_instructions_on_element_with() {
    run_compliance_test_by_index(ComplianceSuiteMode::DeclarationOnlyEmit, 119);
}
