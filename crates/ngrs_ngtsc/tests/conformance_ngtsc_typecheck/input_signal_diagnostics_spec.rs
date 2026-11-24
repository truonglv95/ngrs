// 1:1 port of `@angular/compiler-cli/src/ngtsc/typecheck/test/input_signal_diagnostics_spec.ts`.

use crate::test_case_helper::{ExpectedDiagnostic, TestCase, TestInput, type_check_diagnose};
use crate::test_support::all_enabled_config;

fn cases() -> Vec<TestCase> {
    let mut c_ignore_protected = TestCase::new(
        "allow access to protected input if modifiers are explicitly ignored",
        r#"<div dir [pattern]="'works'">"#,
    );
    c_ignore_protected.inputs = vec![(
        "pattern",
        TestInput::restricted("InputSignal<string>", true, "protected"),
    )];
    let mut cfg1 = all_enabled_config();
    cfg1.honor_access_modifiers_for_input_bindings = false;
    c_ignore_protected.options = Some(cfg1);

    let mut c_ignore_readonly = TestCase::new(
        "allow access to readonly input if modifiers are explicitly ignored",
        r#"<div dir [pattern]="'works'">"#,
    );
    c_ignore_readonly.inputs = vec![(
        "pattern",
        TestInput::restricted("InputSignal<string>", true, "readonly"),
    )];
    let mut cfg2 = all_enabled_config();
    cfg2.honor_access_modifiers_for_input_bindings = false;
    c_ignore_readonly.options = Some(cfg2);

    vec![
        {
            let mut c = TestCase::new("binding via attribute", r#"<div dir show="works">"#);
            c.inputs = vec![("show", TestInput::new("InputSignal<boolean>", true))];
            c.expected = vec![ExpectedDiagnostic::Exact(
                "TestComponent.html(1, 10): Type 'string' is not assignable to type 'boolean'.",
            )];
            c
        },
        {
            let mut c =
                TestCase::new("explicit inline true binding", r#"<div dir [show]="true">"#);
            c.inputs = vec![("show", TestInput::new("InputSignal<boolean>", true))];
            c
        },
        {
            let mut c = TestCase::new(
                "explicit inline false binding",
                r#"<div dir [show]="false">"#,
            );
            c.inputs = vec![("show", TestInput::new("InputSignal<boolean>", true))];
            c
        },
        {
            let mut c = TestCase::new(
                "explicit binding using component field",
                r#"<div dir [show]="prop">"#,
            );
            c.inputs = vec![("show", TestInput::new("InputSignal<boolean>", true))];
            c.component = Some("prop = true;");
            c
        },
        {
            let mut c = TestCase::new(
                "complex object input",
                r#"<div dir [show]="{works: true}">"#,
            );
            c.inputs = vec![("show", TestInput::new("InputSignal<{works: boolean}>", true))];
            c
        },
        {
            let mut c = TestCase::new(
                "complex object input, unexpected extra fields",
                r#"<div dir [show]="{works: true, extraField: true}">"#,
            );
            c.inputs = vec![("show", TestInput::new("InputSignal<{works: boolean}>", true))];
            c.expected = vec![ExpectedDiagnostic::Contains(
                r#"does not exist in type '{ works: boolean; }'."#,
            )];
            c
        },
        {
            let mut c = TestCase::new(
                "complex object input, missing fields",
                r#"<div dir [show]="{}">"#,
            );
            c.inputs = vec![("show", TestInput::new("InputSignal<{works: boolean}>", true))];
            c.expected = vec![ExpectedDiagnostic::Exact(
                "TestComponent.html(1, 11): Property 'works' is missing in type '{}' but required in type '{ works: boolean; }'.",
            )];
            c
        },
        {
            let mut c = TestCase::new(
                "mixing zone and signal inputs, valid",
                r#"<div dir [zoneProp]="'works'" [signalProp]="'stringVal'">"#,
            );
            c.inputs = vec![
                ("zoneProp", TestInput::new("string", false)),
                ("signalProp", TestInput::new("InputSignal<string>", true)),
            ];
            c
        },
        {
            let mut c = TestCase::new(
                "mixing zone and signal inputs, invalid zone binding",
                r#"<div dir [zoneProp]="false" [signalProp]="'stringVal'">"#,
            );
            c.inputs = vec![
                ("zoneProp", TestInput::new("string", false)),
                ("signalProp", TestInput::new("InputSignal<string>", true)),
            ];
            c.expected = vec![ExpectedDiagnostic::Exact(
                "TestComponent.html(1, 11): Type 'boolean' is not assignable to type 'string'.",
            )];
            c
        },
        {
            let mut c = TestCase::new(
                "mixing zone and signal inputs, invalid signal binding",
                r#"<div dir [zoneProp]="'works'" [signalProp]="{}">"#,
            );
            c.inputs = vec![
                ("zoneProp", TestInput::new("string", false)),
                ("signalProp", TestInput::new("InputSignal<string>", true)),
            ];
            c.expected = vec![ExpectedDiagnostic::Exact(
                "TestComponent.html(1, 32): Type '{}' is not assignable to type 'string'.",
            )];
            c
        },
        {
            let mut c = TestCase::new(
                "mixing zone and signal inputs, both invalid",
                r#"<div dir [zoneProp]="false" [signalProp]="{}">"#,
            );
            c.inputs = vec![
                ("zoneProp", TestInput::new("string", false)),
                ("signalProp", TestInput::new("InputSignal<string>", true)),
            ];
            c.expected = vec![
                ExpectedDiagnostic::Exact(
                    "TestComponent.html(1, 11): Type 'boolean' is not assignable to type 'string'.",
                ),
                ExpectedDiagnostic::Exact(
                    "TestComponent.html(1, 30): Type '{}' is not assignable to type 'string'.",
                ),
            ];
            c
        },
        {
            let mut c = TestCase::new(
                "disallows access to protected input",
                r#"<div dir [pattern]="'works'">"#,
            );
            c.inputs = vec![(
                "pattern",
                TestInput::restricted("InputSignal<string>", true, "protected"),
            )];
            c.expected = vec![ExpectedDiagnostic::Exact(
                "TestComponent.html(1, 11): Property 'pattern' is protected and only accessible within class 'Dir' and its subclasses.",
            )];
            c
        },
        {
            let mut c = TestCase::new(
                "allows access to readonly input",
                r#"<div dir [pattern]="'works'">"#,
            );
            c.inputs = vec![(
                "pattern",
                TestInput::restricted("InputSignal<string>", true, "readonly"),
            )];
            c
        },
        c_ignore_protected,
        c_ignore_readonly,
        {
            let mut c = TestCase::new(
                "coercion members are not respected",
                r#"<div dir [pattern]="false">"#,
            );
            c.inputs = vec![("pattern", TestInput::new("InputSignal<string>", true))];
            c.extra_directive_members = vec!["static ngAcceptInputType_pattern: string|boolean"];
            c.expected = vec![ExpectedDiagnostic::Exact(
                "TestComponent.html(1, 11): Type 'boolean' is not assignable to type 'string'.",
            )];
            c
        },
        {
            let mut c = TestCase::new(
                "signal inputs write transform type respected",
                r#"<div dir [pattern]="false">"#,
            );
            c.inputs = vec![(
                "pattern",
                TestInput::new("InputSignalWithTransform<string, string|boolean>", true),
            )];
            c
        },
        {
            let mut c = TestCase::new(
                "generic inference and binding to directive, all signal inputs",
                r#"<div dir [gen]="false" [other]="'invalid'">"#,
            );
            c.inputs = vec![
                ("gen", TestInput::new("InputSignal<T>", true)),
                ("other", TestInput::new("InputSignal<T>", true)),
            ];
            c.directive_generics = Some("<T>");
            c.expected = vec![ExpectedDiagnostic::Exact(
                "TestComponent.html(1, 25): Type 'string' is not assignable to type 'boolean'.",
            )];
            c
        },
        {
            let mut c = TestCase::new(
                "generic inference and binding to directive, mix of zone and signal",
                r#"<div dir [gen]="false" [other]="'invalid'">"#,
            );
            c.inputs = vec![
                ("gen", TestInput::new("InputSignal<T>", true)),
                ("other", TestInput::new("T", false)),
            ];
            c.directive_generics = Some("<T>");
            c.expected = vec![ExpectedDiagnostic::Exact(
                "TestComponent.html(1, 11): Type 'boolean' is not assignable to type 'string'.",
            )];
            c
        },
        {
            let mut c = TestCase::new(
                "generic inference and binding to directive (with `extends boolean`), all signal inputs",
                r#"<div dir [gen]="false" [other]="'invalid'">"#,
            );
            c.inputs = vec![
                ("gen", TestInput::new("InputSignal<T>", true)),
                ("other", TestInput::new("InputSignal<T>", true)),
            ];
            c.directive_generics = Some("<T extends boolean>");
            c.expected = vec![ExpectedDiagnostic::Exact(
                r#"TestComponent.html(1, 25): Type '"invalid"' is not assignable to type 'false'."#,
            )];
            c
        },
        {
            let mut c = TestCase::new(
                "generic inference and binding to directive (with `extends boolean`), mix of zone and signal inputs",
                r#"<div dir [gen]="false" [other]="'invalid'">"#,
            );
            c.inputs = vec![
                ("gen", TestInput::new("InputSignal<T>", true)),
                ("other", TestInput::new("T", false)),
            ];
            c.directive_generics = Some("<T extends boolean>");
            c.expected = vec![ExpectedDiagnostic::Exact(
                "TestComponent.html(1, 25): Type 'string' is not assignable to type 'boolean'.",
            )];
            c
        },
        {
            let mut c = TestCase::new(
                "generic multi-inference and bindings to directive, all signal inputs",
                r#"
              <div dir [gen]="false" [other]="'text'"
                       #ref="dir" (click)="ref.tester = {t: 1, u: 0}">"#,
            );
            c.inputs = vec![
                ("gen", TestInput::new("InputSignal<T>", true)),
                ("other", TestInput::new("InputSignal<U>", true)),
            ];
            c.extra_directive_members = vec!["tester: {t: T, u: U} = null!"];
            c.directive_generics = Some("<T, U>");
            c.expected = vec![
                ExpectedDiagnostic::Exact(
                    "TestComponent.html(3, 58): Type 'number' is not assignable to type 'boolean'.",
                ),
                ExpectedDiagnostic::Exact(
                    "TestComponent.html(3, 64): Type 'number' is not assignable to type 'string'.",
                ),
            ];
            c
        },
        {
            let mut c = TestCase::new(
                "generic multi-inference and bindings to directive, mix of zone and signal inputs",
                r#"
              <div dir [gen]="false" [other]="'text'"
                       #ref="dir" (click)="ref.tester = {t: 1, u: 0}">"#,
            );
            c.inputs = vec![
                ("gen", TestInput::new("InputSignal<T>", true)),
                ("other", TestInput::new("U", false)),
            ];
            c.extra_directive_members = vec!["tester: {t: T, u: U} = null!"];
            c.directive_generics = Some("<T, U>");
            c.expected = vec![
                ExpectedDiagnostic::Exact(
                    "TestComponent.html(3, 58): Type 'number' is not assignable to type 'boolean'.",
                ),
                ExpectedDiagnostic::Exact(
                    "TestComponent.html(3, 64): Type 'number' is not assignable to type 'string'.",
                ),
            ];
            c
        },
        {
            let mut c = TestCase::new(
                "generic multi-inference and bindings to directive, more complicated generic inference",
                r#"
              <div dir [gen]="false" [other]="{u: null}"
                   #ref="dir" (click)="ref.tester = {t: 1, u: 0}">"#,
            );
            c.inputs = vec![
                ("gen", TestInput::new("InputSignal<T>", true)),
                ("other", TestInput::new("InputSignal<{u: U}>", true)),
            ];
            c.extra_directive_members = vec!["tester: {t: T, u: U} = null!"];
            c.directive_generics = Some("<T, U>");
            c.expected = vec![
                ExpectedDiagnostic::Exact(
                    "TestComponent.html(3, 54): Type 'number' is not assignable to type 'boolean'.",
                ),
                ExpectedDiagnostic::Exact(
                    "TestComponent.html(3, 60): Type 'number' is not assignable to type 'null'.",
                ),
            ];
            c
        },
        {
            let mut c = TestCase::new(
                "differing WriteT and ReadT, superset union, valid binding",
                r#"<div dir bla="string value">"#,
            );
            c.inputs = vec![(
                "bla",
                TestInput::new("InputSignalWithTransform<boolean, boolean|string>", true),
            )];
            c
        },
        {
            let mut c = TestCase::new(
                "differing WriteT and ReadT, superset union, invalid binding",
                r#"<div dir [bla]="2">"#,
            );
            c.inputs = vec![(
                "bla",
                TestInput::new("InputSignalWithTransform<boolean, boolean|string>", true),
            )];
            c.expected = vec![ExpectedDiagnostic::Exact(
                "TestComponent.html(1, 11): Type '2' is not assignable to type 'string | boolean'.",
            )];
            c
        },
        {
            let mut c = TestCase::new(
                "differing WriteT and ReadT, divergent, valid binding",
                r#"<div dir bla="works">"#,
            );
            c.inputs = vec![(
                "bla",
                TestInput::new("InputSignalWithTransform<boolean, string>", true),
            )];
            c
        },
        {
            let mut c = TestCase::new(
                "differing WriteT and ReadT, divergent, invalid binding",
                r#"<div dir [bla]="true">"#,
            );
            c.inputs = vec![(
                "bla",
                TestInput::new("InputSignalWithTransform<boolean, string>", true),
            )];
            c.expected = vec![ExpectedDiagnostic::Exact(
                "TestComponent.html(1, 11): Type 'boolean' is not assignable to type 'string'.",
            )];
            c
        },
        {
            let mut c = TestCase::new(
                "differing WriteT and ReadT, generic ctor inference",
                r#"
              <div dir [bla]="prop" #ref="dir"
                   (click)="ref.tester = {t: 0, blaValue: ref.bla()}">"#,
            );
            c.inputs = vec![(
                "bla",
                TestInput::new("InputSignalWithTransform<string, T>", true),
            )];
            c.extra_directive_members = vec!["tester: {t: T, blaValue: never} = null!"];
            c.directive_generics = Some("<T>");
            c.component = Some("prop: HTMLElement = null!");
            c.expected = vec![
                ExpectedDiagnostic::Exact(
                    "TestComponent.html(3, 43): Type 'number' is not assignable to type 'HTMLElement'.",
                ),
                ExpectedDiagnostic::Exact(
                    "TestComponent.html(3, 49): Type 'string' is not assignable to type 'never'.",
                ),
            ];
            c
        },
        {
            let mut c = TestCase::new(
                "inline constructor generic inference",
                r#"<div dir [bla]="prop" #ref="dir" (click)="ref.tester = {t: 0}">"#,
            );
            c.inputs = vec![("bla", TestInput::new("InputSignal<T>", true))];
            c.extra_file_content = Some("class SomeNonExportedClass {}");
            c.extra_directive_members = vec!["tester: {t: T} = null!"];
            c.directive_generics = Some("<T extends SomeNonExportedClass>");
            c.component = Some("prop: HTMLElement = null!");
            c.expected = vec![ExpectedDiagnostic::Exact(
                "TestComponent.html(1, 57): Type 'number' is not assignable to type 'HTMLElement'.",
            )];
            c
        },
    ]
}

macro_rules! input_signal_test {
    ($mode:ident, $fn_name:ident, $strict_fn_name:ident, $idx:expr) => {
        input_signal_test!(@emit $mode, $fn_name, $strict_fn_name, $idx);
    };
    (@emit basic, $fn_name:ident, $strict_fn_name:ident, $idx:expr) => {
        #[test]
        fn $fn_name() {
            let all = cases();
            type_check_diagnose(&all[$idx], false);
        }
    };
    (@emit strict, $fn_name:ident, $strict_fn_name:ident, $idx:expr) => {
        #[test]
        fn $strict_fn_name() {
            let all = cases();
            type_check_diagnose(&all[$idx], true);
        }
    };
}

macro_rules! register_input_signal_tests {
    ($mode:ident) => {
        input_signal_test!($mode, case_00_binding_via_attribute, strict_case_00_binding_via_attribute, 0);
        input_signal_test!($mode, case_01_explicit_inline_true, strict_case_01_explicit_inline_true, 1);
        input_signal_test!($mode, case_02_explicit_inline_false, strict_case_02_explicit_inline_false, 2);
        input_signal_test!($mode, case_03_explicit_component_field, strict_case_03_explicit_component_field, 3);
        input_signal_test!($mode, case_04_complex_object_input, strict_case_04_complex_object_input, 4);
        input_signal_test!($mode, case_05_complex_object_extra_fields, strict_case_05_complex_object_extra_fields, 5);
        input_signal_test!($mode, case_06_complex_object_missing_fields, strict_case_06_complex_object_missing_fields, 6);
        input_signal_test!($mode, case_07_mixing_valid, strict_case_07_mixing_valid, 7);
        input_signal_test!($mode, case_08_mixing_invalid_zone, strict_case_08_mixing_invalid_zone, 8);
        input_signal_test!($mode, case_09_mixing_invalid_signal, strict_case_09_mixing_invalid_signal, 9);
        input_signal_test!($mode, case_10_mixing_both_invalid, strict_case_10_mixing_both_invalid, 10);
        input_signal_test!($mode, case_11_disallows_protected, strict_case_11_disallows_protected, 11);
        input_signal_test!($mode, case_12_allows_readonly, strict_case_12_allows_readonly, 12);
        input_signal_test!($mode, case_13_ignore_modifiers_protected, strict_case_13_ignore_modifiers_protected, 13);
        input_signal_test!($mode, case_14_ignore_modifiers_readonly, strict_case_14_ignore_modifiers_readonly, 14);
        input_signal_test!($mode, case_15_coercion_not_respected, strict_case_15_coercion_not_respected, 15);
        input_signal_test!($mode, case_16_transform_type_respected, strict_case_16_transform_type_respected, 16);
        input_signal_test!($mode, case_17_generic_all_signal, strict_case_17_generic_all_signal, 17);
        input_signal_test!($mode, case_18_generic_mix_zone_signal, strict_case_18_generic_mix_zone_signal, 18);
        input_signal_test!($mode, case_19_generic_extends_bool_all_signal, strict_case_19_generic_extends_bool_all_signal, 19);
        input_signal_test!($mode, case_20_generic_extends_bool_mix, strict_case_20_generic_extends_bool_mix, 20);
        input_signal_test!($mode, case_21_generic_multi_all_signal, strict_case_21_generic_multi_all_signal, 21);
        input_signal_test!($mode, case_22_generic_multi_mix, strict_case_22_generic_multi_mix, 22);
        input_signal_test!($mode, case_23_generic_multi_complex, strict_case_23_generic_multi_complex, 23);
        input_signal_test!($mode, case_24_differing_superset_valid, strict_case_24_differing_superset_valid, 24);
        input_signal_test!($mode, case_25_differing_superset_invalid, strict_case_25_differing_superset_invalid, 25);
        input_signal_test!($mode, case_26_differing_divergent_valid, strict_case_26_differing_divergent_valid, 26);
        input_signal_test!($mode, case_27_differing_divergent_invalid, strict_case_27_differing_divergent_invalid, 27);
        input_signal_test!($mode, case_28_differing_generic_ctor, strict_case_28_differing_generic_ctor, 28);
        input_signal_test!($mode, case_29_inline_ctor_generic, strict_case_29_inline_ctor_generic, 29);
    };
}

register_input_signal_tests!(basic);
register_input_signal_tests!(strict);
