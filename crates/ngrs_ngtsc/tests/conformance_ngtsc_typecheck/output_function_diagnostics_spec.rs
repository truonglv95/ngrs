// 1:1 port of `@angular/compiler-cli/src/ngtsc/typecheck/test/output_function_diagnostics.spec.ts`.

use crate::test_case_helper::{
    ExpectedDiagnostic, TestCase, TestInput, TestOutput, type_check_diagnose,
};

fn cases() -> Vec<TestCase> {
    vec![
        {
            let mut c = TestCase::new("basic output", r#"<div dir (evt)="$event.bla">"#);
            c.outputs = vec![("evt", TestOutput::new("OutputEmitterRef<string>"))];
            c.expected = vec![ExpectedDiagnostic::Exact(
                "TestComponent.html(1, 24): Property 'bla' does not exist on type 'string'.",
            )];
            c
        },
        {
            let mut c = TestCase::new("output with void type", r#"<div dir (evt)="$event.x">"#);
            c.outputs = vec![("evt", TestOutput::new("OutputEmitterRef<void>"))];
            c.expected = vec![ExpectedDiagnostic::Exact(
                "TestComponent.html(1, 24): Property 'x' does not exist on type 'void'.",
            )];
            c
        },
        {
            let mut c =
                TestCase::new("two way data binding, invalid", r#"<div dir [(value)]="bla">"#);
            c.inputs = vec![("value", TestInput::new("InputSignal<string>", true))];
            c.outputs = vec![("valueChange", TestOutput::new("OutputEmitterRef<string>"))];
            c.component = Some("bla = true;");
            c.expected = vec![ExpectedDiagnostic::Exact(
                "TestComponent.html(1, 12): Type 'boolean' is not assignable to type 'string'.",
            )];
            c
        },
        {
            let mut c =
                TestCase::new("two way data binding, valid", r#"<div dir [(value)]="bla">"#);
            c.inputs = vec![("value", TestInput::new("InputSignal<string>", true))];
            c.outputs = vec![("valueChange", TestOutput::new("OutputEmitterRef<string>"))];
            c.component = Some("bla: string = ''");
            c
        },
        {
            let mut c = TestCase::new(
                "complex output object",
                r#"<div dir (evt)="x = $event.works">"#,
            );
            c.outputs = vec![("evt", TestOutput::new("OutputEmitterRef<{works: boolean}>"))];
            c.component = Some("x: never = null!");
            c.expected = vec![ExpectedDiagnostic::Exact(
                "TestComponent.html(1, 17): Type 'boolean' is not assignable to type 'never'.",
            )];
            c
        },
        {
            let mut c = TestCase::new(
                "mixing decorator-based and initializer-based outputs",
                r#"<div dir (evt1)="x1 = $event" (evt2)="x2 = $event">"#,
            );
            c.outputs = vec![
                ("evt1", TestOutput::new("EventEmitter<string>")),
                ("evt2", TestOutput::new("OutputEmitterRef<string>")),
            ];
            c.component = Some("x1: never = null!;\nx2: never = null!;");
            c.expected = vec![
                ExpectedDiagnostic::Exact(
                    "TestComponent.html(1, 18): Type 'string' is not assignable to type 'never'.",
                ),
                ExpectedDiagnostic::Exact(
                    "TestComponent.html(1, 39): Type 'string' is not assignable to type 'never'.",
                ),
            ];
            c
        },
        {
            let mut c =
                TestCase::new("allows access to protected output", r#"<div dir (evt)="true">"#);
            c.outputs = vec![(
                "evt",
                TestOutput::restricted("OutputEmitterRef<string>", "protected"),
            )];
            c
        },
    ]
}

macro_rules! output_fn_test {
    ($fn_name:ident, $strict_fn_name:ident, $idx:expr) => {
        #[test]
        fn $fn_name() {
            let all = cases();
            type_check_diagnose(&all[$idx], false);
        }

        #[test]
        fn $strict_fn_name() {
            let all = cases();
            type_check_diagnose(&all[$idx], true);
        }
    };
}

output_fn_test!(case_0_basic_output, strict_case_0_basic_output, 0);
output_fn_test!(case_1_output_void, strict_case_1_output_void, 1);
output_fn_test!(case_2_two_way_invalid, strict_case_2_two_way_invalid, 2);
output_fn_test!(case_3_two_way_valid, strict_case_3_two_way_valid, 3);
output_fn_test!(case_4_complex_output_object, strict_case_4_complex_output_object, 4);
output_fn_test!(case_5_mixing_outputs, strict_case_5_mixing_outputs, 5);
output_fn_test!(case_6_protected_output, strict_case_6_protected_output, 6);
