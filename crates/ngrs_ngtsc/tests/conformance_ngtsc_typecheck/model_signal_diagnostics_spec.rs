// 1:1 port of `@angular/compiler-cli/src/ngtsc/typecheck/test/model_signal_diagnostics_spec.ts`.

use crate::test_case_helper::{
    ExpectedDiagnostic, TestCase, TestInput, TestOutput, type_check_diagnose,
};
use crate::test_support::all_enabled_config;

fn cases() -> Vec<TestCase> {
    let mut c_ignore_protected = TestCase::new(
        "allow access to protected model if modifiers are explicitly ignored",
        r#"<div dir [pattern]="'works'">"#,
    );
    c_ignore_protected.inputs = vec![(
        "pattern",
        TestInput::restricted("ModelSignal<string>", true, "protected"),
    )];
    c_ignore_protected.outputs = vec![("patternChange", TestOutput::new("ModelSignal<string>"))];
    let mut cfg1 = all_enabled_config();
    cfg1.honor_access_modifiers_for_input_bindings = false;
    c_ignore_protected.options = Some(cfg1);

    let mut c_ignore_readonly = TestCase::new(
        "allow access to readonly input if modifiers are explicitly ignored",
        r#"<div dir [pattern]="'works'">"#,
    );
    c_ignore_readonly.inputs = vec![(
        "pattern",
        TestInput::restricted("ModelSignal<string>", true, "readonly"),
    )];
    c_ignore_readonly.outputs = vec![("patternChange", TestOutput::new("ModelSignal<string>"))];
    let mut cfg2 = all_enabled_config();
    cfg2.honor_access_modifiers_for_input_bindings = false;
    c_ignore_readonly.options = Some(cfg2);

    vec![
        {
            let mut c = TestCase::new("static binding", r#"<div dir show="works">"#);
            c.inputs = vec![("show", TestInput::new("ModelSignal<boolean>", true))];
            c.outputs = vec![("showChange", TestOutput::new("ModelSignal<boolean>"))];
            c.expected = vec![ExpectedDiagnostic::Exact(
                "TestComponent.html(1, 10): Type 'string' is not assignable to type 'boolean'.",
            )];
            c
        },
        {
            let mut c = TestCase::new("one-way property binding", r#"<div dir [show]="prop">"#);
            c.inputs = vec![("show", TestInput::new("ModelSignal<boolean>", true))];
            c.outputs = vec![("showChange", TestOutput::new("ModelSignal<boolean>"))];
            c.component = Some("prop = true;");
            c
        },
        {
            let mut c = TestCase::new(
                "complex object one-way binding",
                r#"<div dir [show]="{works: true}">"#,
            );
            c.inputs = vec![("show", TestInput::new("ModelSignal<{works: boolean}>", true))];
            c.outputs = vec![(
                "showChange",
                TestOutput::new("ModelSignal<{works: boolean}>"),
            )];
            c
        },
        {
            let mut c = TestCase::new(
                "complex object one-way binding, unexpected extra fields",
                r#"<div dir [show]="{works: true, extraField: true}">"#,
            );
            c.inputs = vec![("show", TestInput::new("ModelSignal<{works: boolean}>", true))];
            c.outputs = vec![("showChange", TestOutput::new("ModelSignal<boolean>"))];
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
            c.inputs = vec![("show", TestInput::new("ModelSignal<{works: boolean}>", true))];
            c.outputs = vec![("showChange", TestOutput::new("ModelSignal<boolean>"))];
            c.expected = vec![ExpectedDiagnostic::Exact(
                "TestComponent.html(1, 11): Property 'works' is missing in type '{}' but required in type '{ works: boolean; }'.",
            )];
            c
        },
        {
            let mut c = TestCase::new(
                "mixing zone input and model, valid",
                r#"<div dir [zoneProp]="'works'" [signalProp]="'stringVal'">"#,
            );
            c.inputs = vec![
                ("zoneProp", TestInput::new("string", false)),
                ("signalProp", TestInput::new("ModelSignal<string>", true)),
            ];
            c.outputs = vec![("signalPropChange", TestOutput::new("ModelSignal<string>"))];
            c
        },
        {
            let mut c = TestCase::new(
                "mixing zone input and model, invalid zone binding",
                r#"<div dir [zoneProp]="false" [signalProp]="'stringVal'">"#,
            );
            c.inputs = vec![
                ("zoneProp", TestInput::new("string", false)),
                ("signalProp", TestInput::new("ModelSignal<string>", true)),
            ];
            c.outputs = vec![("signalPropChange", TestOutput::new("ModelSignal<string>"))];
            c.expected = vec![ExpectedDiagnostic::Exact(
                "TestComponent.html(1, 11): Type 'boolean' is not assignable to type 'string'.",
            )];
            c
        },
        {
            let mut c = TestCase::new(
                "mixing zone input and model, invalid signal binding",
                r#"<div dir [zoneProp]="'works'" [signalProp]="{}">"#,
            );
            c.inputs = vec![
                ("zoneProp", TestInput::new("string", false)),
                ("signalProp", TestInput::new("ModelSignal<string>", true)),
            ];
            c.outputs = vec![("signalPropChange", TestOutput::new("ModelSignal<string>"))];
            c.expected = vec![ExpectedDiagnostic::Exact(
                "TestComponent.html(1, 32): Type '{}' is not assignable to type 'string'.",
            )];
            c
        },
        {
            let mut c = TestCase::new(
                "mixing zone input and model, both invalid",
                r#"<div dir [zoneProp]="false" [signalProp]="{}">"#,
            );
            c.inputs = vec![
                ("zoneProp", TestInput::new("string", false)),
                ("signalProp", TestInput::new("ModelSignal<string>", true)),
            ];
            c.outputs = vec![("signalPropChange", TestOutput::new("ModelSignal<string>"))];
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
                "disallows access to protected model",
                r#"<div dir [pattern]="'works'">"#,
            );
            c.inputs = vec![(
                "pattern",
                TestInput::restricted("ModelSignal<string>", true, "protected"),
            )];
            c.outputs = vec![("patternChange", TestOutput::new("ModelSignal<string>"))];
            c.expected = vec![ExpectedDiagnostic::Exact(
                "TestComponent.html(1, 11): Property 'pattern' is protected and only accessible within class 'Dir' and its subclasses.",
            )];
            c
        },
        {
            let mut c = TestCase::new(
                "allows access to readonly model by default",
                r#"<div dir [pattern]="'works'">"#,
            );
            c.inputs = vec![(
                "pattern",
                TestInput::restricted("ModelSignal<string>", true, "readonly"),
            )];
            c.outputs = vec![("patternChange", TestOutput::new("ModelSignal<string>"))];
            c
        },
        c_ignore_protected,
        c_ignore_readonly,
        {
            let mut c = TestCase::new(
                "coercion members are not respected",
                r#"<div dir [pattern]="false">"#,
            );
            c.inputs = vec![("pattern", TestInput::new("ModelSignal<string>", true))];
            c.outputs = vec![("patternChange", TestOutput::new("ModelSignal<string>"))];
            c.extra_directive_members = vec!["static ngAcceptInputType_pattern: string|boolean"];
            c.expected = vec![ExpectedDiagnostic::Exact(
                "TestComponent.html(1, 11): Type 'boolean' is not assignable to type 'string'.",
            )];
            c
        },
        {
            let mut c = TestCase::new(
                "generic inference and one-way binding to directive, all model inputs",
                r#"<div dir [gen]="false" [other]="'invalid'">"#,
            );
            c.inputs = vec![
                ("gen", TestInput::new("ModelSignal<T>", true)),
                ("other", TestInput::new("ModelSignal<T>", true)),
            ];
            c.outputs = vec![
                ("genChange", TestOutput::new("ModelSignal<T>")),
                ("otherChange", TestOutput::new("ModelSignal<T>")),
            ];
            c.directive_generics = Some("<T>");
            c.expected = vec![ExpectedDiagnostic::Exact(
                "TestComponent.html(1, 25): Type 'string' is not assignable to type 'boolean'.",
            )];
            c
        },
        {
            let mut c = TestCase::new(
                "generic inference and one-way binding to directive, mix of zone input and model",
                r#"<div dir [gen]="false" [other]="'invalid'">"#,
            );
            c.inputs = vec![
                ("gen", TestInput::new("ModelSignal<T>", true)),
                ("other", TestInput::new("T", false)),
            ];
            c.outputs = vec![("genChange", TestOutput::new("ModelSignal<T>"))];
            c.directive_generics = Some("<T>");
            c.expected = vec![ExpectedDiagnostic::Exact(
                "TestComponent.html(1, 11): Type 'boolean' is not assignable to type 'string'.",
            )];
            c
        },
        {
            let mut c = TestCase::new(
                "generic inference and one-way binding to directive (with `extends boolean`), all model inputs",
                r#"<div dir [gen]="false" [other]="'invalid'">"#,
            );
            c.inputs = vec![
                ("gen", TestInput::new("ModelSignal<T>", true)),
                ("other", TestInput::new("ModelSignal<T>", true)),
            ];
            c.outputs = vec![
                ("genChange", TestOutput::new("ModelSignal<T>")),
                ("otherChange", TestOutput::new("ModelSignal<T>")),
            ];
            c.directive_generics = Some("<T extends boolean>");
            c.expected = vec![ExpectedDiagnostic::Exact(
                r#"TestComponent.html(1, 25): Type '"invalid"' is not assignable to type 'false'."#,
            )];
            c
        },
        {
            let mut c = TestCase::new(
                "generic inference and one-way binding to directive (with `extends boolean`), mix of zone inputs and model",
                r#"<div dir [gen]="false" [other]="'invalid'">"#,
            );
            c.inputs = vec![
                ("gen", TestInput::new("ModelSignal<T>", true)),
                ("other", TestInput::new("T", false)),
            ];
            c.outputs = vec![("genChange", TestOutput::new("ModelSignal<T>"))];
            c.directive_generics = Some("<T extends boolean>");
            c.expected = vec![ExpectedDiagnostic::Exact(
                "TestComponent.html(1, 25): Type 'string' is not assignable to type 'boolean'.",
            )];
            c
        },
        {
            let mut c = TestCase::new(
                "generic multi-inference and one-way bindings to directive, all model inputs",
                r#"
              <div dir [gen]="false" [other]="'text'"
                       #ref="dir" (click)="ref.tester = {t: 1, u: 0}">"#,
            );
            c.inputs = vec![
                ("gen", TestInput::new("ModelSignal<T>", true)),
                ("other", TestInput::new("ModelSignal<U>", true)),
            ];
            c.outputs = vec![
                ("genChange", TestOutput::new("ModelSignal<T>")),
                ("otherChange", TestOutput::new("ModelSignal<U>")),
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
                "generic multi-inference and one-way bindings to directive, mix of zone inputs and models",
                r#"
              <div dir [gen]="false" [other]="'text'"
                       #ref="dir" (click)="ref.tester = {t: 1, u: 0}">"#,
            );
            c.inputs = vec![
                ("gen", TestInput::new("ModelSignal<T>", true)),
                ("other", TestInput::new("U", false)),
            ];
            c.outputs = vec![("genChange", TestOutput::new("ModelSignal<T>"))];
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
                "generic multi-inference and one-way bindings to directive, more complicated generic inference",
                r#"
              <div dir [gen]="false" [other]="{u: null}"
                   #ref="dir" (click)="ref.tester = {t: 1, u: 0}">"#,
            );
            c.inputs = vec![
                ("gen", TestInput::new("ModelSignal<T>", true)),
                ("other", TestInput::new("ModelSignal<{u: U}>", true)),
            ];
            c.outputs = vec![
                ("genChange", TestOutput::new("ModelSignal<T>")),
                ("otherChange", TestOutput::new("ModelSignal<{u: U}>")),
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
                "inline constructor generic inference, one-way binding",
                r#"<div dir [bla]="prop" #ref="dir" (click)="ref.tester = {t: 0}">"#,
            );
            c.inputs = vec![("bla", TestInput::new("ModelSignal<T>", true))];
            c.outputs = vec![("blaChange", TestOutput::new("ModelSignal<T>"))];
            c.extra_file_content = Some("class SomeNonExportedClass {}");
            c.extra_directive_members = vec!["tester: {t: T} = null!"];
            c.directive_generics = Some("<T extends SomeNonExportedClass>");
            c.component = Some("prop: HTMLElement = null!");
            c.expected = vec![ExpectedDiagnostic::Exact(
                "TestComponent.html(1, 57): Type 'number' is not assignable to type 'HTMLElement'.",
            )];
            c
        },
        {
            let mut c = TestCase::new(
                "generic inference and two-way binding to directive, all model inputs",
                r#"<div dir [(gen)]="genVal" [(other)]="otherVal">"#,
            );
            c.inputs = vec![
                ("gen", TestInput::new("ModelSignal<T>", true)),
                ("other", TestInput::new("ModelSignal<T>", true)),
            ];
            c.outputs = vec![
                ("genChange", TestOutput::new("ModelSignal<T>")),
                ("otherChange", TestOutput::new("ModelSignal<T>")),
            ];
            c.directive_generics = Some("<T>");
            c.component = Some("genVal!: boolean;\notherVal!: string;");
            c.expected = vec![ExpectedDiagnostic::Exact(
                "TestComponent.html(1, 29): Type 'string' is not assignable to type 'boolean'.",
            )];
            c
        },
        {
            let mut c = TestCase::new(
                "generic inference and two-way binding to directive, mix of zone input and model",
                r#"<div dir [(gen)]="genVal" [(other)]="otherVal">"#,
            );
            c.inputs = vec![
                ("gen", TestInput::new("ModelSignal<T>", true)),
                ("other", TestInput::new("T", false)),
            ];
            c.outputs = vec![
                ("genChange", TestOutput::new("ModelSignal<T>")),
                ("otherChange", TestOutput::new("EventEmitter<T>")),
            ];
            c.directive_generics = Some("<T>");
            c.component = Some("genVal!: boolean;\notherVal!: string;");
            c.expected = vec![ExpectedDiagnostic::Exact(
                "TestComponent.html(1, 12): Type 'boolean' is not assignable to type 'string'.",
            )];
            c
        },
        {
            let mut c = TestCase::new(
                "generic inference and two-way binding to directive (with `extends boolean`), all model inputs",
                r#"<div dir [(gen)]="genVal" [(other)]="otherVal">"#,
            );
            c.inputs = vec![
                ("gen", TestInput::new("ModelSignal<T>", true)),
                ("other", TestInput::new("ModelSignal<T>", true)),
            ];
            c.outputs = vec![
                ("genChange", TestOutput::new("ModelSignal<T>")),
                ("otherChange", TestOutput::new("ModelSignal<T>")),
            ];
            c.directive_generics = Some("<T extends boolean>");
            c.component = Some("genVal!: boolean;\notherVal!: string;");
            c.expected = vec![ExpectedDiagnostic::Exact(
                "TestComponent.html(1, 29): Type 'string' is not assignable to type 'boolean'.",
            )];
            c
        },
        {
            let mut c = TestCase::new(
                "generic inference and two-way binding to directive (with `extends boolean`), mix of zone inputs and model",
                r#"<div dir [(gen)]="genVal" [(other)]="otherVal">"#,
            );
            c.inputs = vec![
                ("gen", TestInput::new("ModelSignal<T>", true)),
                ("other", TestInput::new("T", false)),
            ];
            c.outputs = vec![
                ("genChange", TestOutput::new("ModelSignal<T>")),
                ("otherChange", TestOutput::new("EventEmitter<T>")),
            ];
            c.directive_generics = Some("<T extends boolean>");
            c.component = Some("genVal!: boolean;\notherVal!: string;");
            c.expected = vec![ExpectedDiagnostic::Exact(
                "TestComponent.html(1, 29): Type 'string' is not assignable to type 'boolean'.",
            )];
            c
        },
        {
            let mut c = TestCase::new(
                "generic multi-inference and two-way bindings to directive, all model inputs",
                r#"
              <div dir [(gen)]="genVal" [(other)]="otherVal"
                       #ref="dir" (click)="ref.tester = {t: 1, u: 0}">"#,
            );
            c.inputs = vec![
                ("gen", TestInput::new("ModelSignal<T>", true)),
                ("other", TestInput::new("ModelSignal<U>", true)),
            ];
            c.outputs = vec![
                ("genChange", TestOutput::new("ModelSignal<T>")),
                ("otherChange", TestOutput::new("ModelSignal<U>")),
            ];
            c.extra_directive_members = vec!["tester: {t: T, u: U} = null!"];
            c.directive_generics = Some("<T, U>");
            c.component = Some("genVal!: boolean;\notherVal!: string;");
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
                "generic multi-inference and two-way bindings to directive, mix of zone inputs and models",
                r#"
              <div dir [(gen)]="genVal" [(other)]="otherVal"
                       #ref="dir" (click)="ref.tester = {t: 1, u: 0}">"#,
            );
            c.inputs = vec![
                ("gen", TestInput::new("ModelSignal<T>", true)),
                ("other", TestInput::new("U", false)),
            ];
            c.outputs = vec![
                ("genChange", TestOutput::new("ModelSignal<T>")),
                ("otherChange", TestOutput::new("EventEmitter<U>")),
            ];
            c.extra_directive_members = vec!["tester: {t: T, u: U} = null!"];
            c.directive_generics = Some("<T, U>");
            c.component = Some("genVal!: boolean;\notherVal!: string;");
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
                "generic multi-inference and two-way bindings to directive, more complicated generic inference",
                r#"
              <div dir [(gen)]="genVal" [(other)]="otherVal"
                   #ref="dir" (click)="ref.tester = {t: 1, u: 0}">"#,
            );
            c.inputs = vec![
                ("gen", TestInput::new("ModelSignal<T>", true)),
                ("other", TestInput::new("ModelSignal<{u: U}>", true)),
            ];
            c.outputs = vec![
                ("genChange", TestOutput::new("ModelSignal<T>")),
                ("otherChange", TestOutput::new("ModelSignal<{u: U}>")),
            ];
            c.extra_directive_members = vec!["tester: {t: T, u: U} = null!"];
            c.directive_generics = Some("<T, U>");
            c.component = Some("genVal!: boolean;\notherVal!: {u: null};");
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
                "inline constructor generic inference, two-way binding",
                r#"<div dir [(bla)]="prop" #ref="dir" (click)="ref.tester = {t: 0}">"#,
            );
            c.inputs = vec![("bla", TestInput::new("ModelSignal<T>", true))];
            c.outputs = vec![("blaChange", TestOutput::new("ModelSignal<T>"))];
            c.extra_file_content = Some("class SomeNonExportedClass {}");
            c.extra_directive_members = vec!["tester: {t: T} = null!"];
            c.directive_generics = Some("<T extends SomeNonExportedClass>");
            c.component = Some("prop: HTMLElement = null!");
            c.expected = vec![ExpectedDiagnostic::Exact(
                "TestComponent.html(1, 59): Type 'number' is not assignable to type 'HTMLElement'.",
            )];
            c
        },
        {
            let mut c = TestCase::new(
                "one-way output binding to a model",
                r#"<div dir (evtChange)="$event.bla">"#,
            );
            c.inputs = vec![("evt", TestInput::new("ModelSignal<string>", true))];
            c.outputs = vec![("evtChange", TestOutput::new("ModelSignal<string>"))];
            c.expected = vec![ExpectedDiagnostic::Exact(
                "TestComponent.html(1, 30): Property 'bla' does not exist on type 'string'.",
            )];
            c
        },
        {
            let mut c = TestCase::new(
                "one-way output to a model with a void type",
                r#"<div dir (evtChange)="$event.x">"#,
            );
            c.inputs = vec![("evt", TestInput::new("ModelSignal<string>", true))];
            c.outputs = vec![("evtChange", TestOutput::new("ModelSignal<void>"))];
            c.expected = vec![ExpectedDiagnostic::Exact(
                "TestComponent.html(1, 30): Property 'x' does not exist on type 'void'.",
            )];
            c
        },
        {
            let mut c = TestCase::new(
                "two-way binding to primitive, invalid",
                r#"<div dir [(value)]="bla">"#,
            );
            c.inputs = vec![("value", TestInput::new("ModelSignal<string>", true))];
            c.outputs = vec![("valueChange", TestOutput::new("ModelSignal<string>"))];
            c.component = Some("bla = true;");
            c.expected = vec![ExpectedDiagnostic::Exact(
                "TestComponent.html(1, 12): Type 'boolean' is not assignable to type 'string'.",
            )];
            c
        },
        {
            let mut c = TestCase::new(
                "two-way binding to primitive, valid",
                r#"<div dir [(value)]="bla">"#,
            );
            c.inputs = vec![("value", TestInput::new("ModelSignal<string>", true))];
            c.outputs = vec![("valueChange", TestOutput::new("ModelSignal<string>"))];
            c.component = Some("bla: string = ''");
            c
        },
        {
            let mut c = TestCase::new(
                "mixing decorator-based and model-based event bindings",
                r#"<div dir (evt1Change)="x1 = $event" (evt2)="x2 = $event">"#,
            );
            c.inputs = vec![("evt1", TestInput::new("ModelSignal<string>", true))];
            c.outputs = vec![
                ("evt1Change", TestOutput::new("ModelSignal<string>")),
                ("evt2", TestOutput::new("EventEmitter<string>")),
            ];
            c.component = Some("x1: never = null!;\nx2: never = null!;");
            c.expected = vec![
                ExpectedDiagnostic::Exact(
                    "TestComponent.html(1, 24): Type 'string' is not assignable to type 'never'.",
                ),
                ExpectedDiagnostic::Exact(
                    "TestComponent.html(1, 45): Type 'string' is not assignable to type 'never'.",
                ),
            ];
            c
        },
        {
            let mut c =
                TestCase::new("allows access to protected output", r#"<div dir (evtChange)="true">"#);
            c.inputs = vec![(
                "evt",
                TestInput::restricted("ModelSignal<string>", true, "protected"),
            )];
            c.outputs = vec![("evt", TestOutput::restricted("ModelSignal<string>", "protected"))];
            c
        },
        {
            let mut c = TestCase::new("WritableSignal binding, valid", r#"<div dir [(value)]="val">"#);
            c.inputs = vec![("value", TestInput::new("ModelSignal<boolean>", true))];
            c.outputs = vec![("valueChange", TestOutput::new("ModelSignal<boolean>"))];
            c.component = Some("val!: WritableSignal<boolean>;");
            c
        },
        {
            let mut c =
                TestCase::new("WritableSignal binding, invalid", r#"<div dir [(value)]="val">"#);
            c.inputs = vec![("value", TestInput::new("ModelSignal<boolean>", true))];
            c.outputs = vec![("valueChange", TestOutput::new("ModelSignal<boolean>"))];
            c.component = Some("val!: WritableSignal<string>;");
            c.expected = vec![ExpectedDiagnostic::Exact(
                "TestComponent.html(1, 12): Type 'string' is not assignable to type 'boolean'.",
            )];
            c
        },
        {
            let mut c =
                TestCase::new("non-writable signal binding", r#"<div dir [(value)]="val">"#);
            c.inputs = vec![("value", TestInput::new("ModelSignal<boolean>", true))];
            c.outputs = vec![("valueChange", TestOutput::new("ModelSignal<boolean>"))];
            c.component = Some("val!: InputSignal<boolean>;");
            c.expected = vec![ExpectedDiagnostic::Exact(
                "TestComponent.html(1, 10): Type 'InputSignal<boolean>' is not assignable to type 'boolean'.",
            )];
            c
        },
        {
            let mut c =
                TestCase::new("getter function binding, valid", r#"<div dir [(value)]="val">"#);
            c.inputs = vec![(
                "value",
                TestInput::new("ModelSignal<(v: string) => number>", true),
            )];
            c.outputs = vec![(
                "valueChange",
                TestOutput::new("ModelSignal<(v: string) => number>"),
            )];
            c.component = Some("val!: (v: string) => number;");
            c
        },
        {
            let mut c =
                TestCase::new("getter function binding, invalid", r#"<div dir [(value)]="val">"#);
            c.inputs = vec![(
                "value",
                TestInput::new("ModelSignal<(v: number) => number>", true),
            )];
            c.outputs = vec![(
                "valueChange",
                TestOutput::new("ModelSignal<(v: number) => number>"),
            )];
            c.component = Some("val!: (v: string) => number;");
            c.expected = vec![ExpectedDiagnostic::Contains(
                "TestComponent.html(1, 12): Type '(v: string) => number' is not assignable to type '(v: number) => number",
            )];
            c
        },
    ]
}

macro_rules! model_signal_test {
    ($mode:ident, $fn_name:ident, $strict_fn_name:ident, $idx:expr) => {
        model_signal_test!(@emit $mode, $fn_name, $strict_fn_name, $idx);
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

macro_rules! register_model_signal_tests {
    ($mode:ident) => {
        model_signal_test!($mode, case_00_static_binding, strict_case_00_static_binding, 0);
        model_signal_test!($mode, case_01_one_way_property_binding, strict_case_01_one_way_property_binding, 1);
        model_signal_test!($mode, case_02_complex_object_one_way, strict_case_02_complex_object_one_way, 2);
        model_signal_test!($mode, case_03_complex_object_extra_fields, strict_case_03_complex_object_extra_fields, 3);
        model_signal_test!($mode, case_04_complex_object_missing_fields, strict_case_04_complex_object_missing_fields, 4);
        model_signal_test!($mode, case_05_mixing_valid, strict_case_05_mixing_valid, 5);
        model_signal_test!($mode, case_06_mixing_invalid_zone, strict_case_06_mixing_invalid_zone, 6);
        model_signal_test!($mode, case_07_mixing_invalid_signal, strict_case_07_mixing_invalid_signal, 7);
        model_signal_test!($mode, case_08_mixing_both_invalid, strict_case_08_mixing_both_invalid, 8);
        model_signal_test!($mode, case_09_disallows_protected, strict_case_09_disallows_protected, 9);
        model_signal_test!($mode, case_10_allows_readonly, strict_case_10_allows_readonly, 10);
        model_signal_test!($mode, case_11_ignore_protected, strict_case_11_ignore_protected, 11);
        model_signal_test!($mode, case_12_ignore_readonly, strict_case_12_ignore_readonly, 12);
        model_signal_test!($mode, case_13_coercion_not_respected, strict_case_13_coercion_not_respected, 13);
        model_signal_test!($mode, case_14_generic_one_way_all_model, strict_case_14_generic_one_way_all_model, 14);
        model_signal_test!($mode, case_15_generic_one_way_mix, strict_case_15_generic_one_way_mix, 15);
        model_signal_test!($mode, case_16_generic_one_way_extends_bool_all, strict_case_16_generic_one_way_extends_bool_all, 16);
        model_signal_test!($mode, case_17_generic_one_way_extends_bool_mix, strict_case_17_generic_one_way_extends_bool_mix, 17);
        model_signal_test!($mode, case_18_generic_multi_one_way_all, strict_case_18_generic_multi_one_way_all, 18);
        model_signal_test!($mode, case_19_generic_multi_one_way_mix, strict_case_19_generic_multi_one_way_mix, 19);
        model_signal_test!($mode, case_20_generic_multi_one_way_complex, strict_case_20_generic_multi_one_way_complex, 20);
        model_signal_test!($mode, case_21_inline_ctor_one_way, strict_case_21_inline_ctor_one_way, 21);
        model_signal_test!($mode, case_22_generic_two_way_all_model, strict_case_22_generic_two_way_all_model, 22);
        model_signal_test!($mode, case_23_generic_two_way_mix, strict_case_23_generic_two_way_mix, 23);
        model_signal_test!($mode, case_24_generic_two_way_extends_bool_all, strict_case_24_generic_two_way_extends_bool_all, 24);
        model_signal_test!($mode, case_25_generic_two_way_extends_bool_mix, strict_case_25_generic_two_way_extends_bool_mix, 25);
        model_signal_test!($mode, case_26_generic_multi_two_way_all, strict_case_26_generic_multi_two_way_all, 26);
        model_signal_test!($mode, case_27_generic_multi_two_way_mix, strict_case_27_generic_multi_two_way_mix, 27);
        model_signal_test!($mode, case_28_generic_multi_two_way_complex, strict_case_28_generic_multi_two_way_complex, 28);
        model_signal_test!($mode, case_29_inline_ctor_two_way, strict_case_29_inline_ctor_two_way, 29);
        model_signal_test!($mode, case_30_one_way_output_model, strict_case_30_one_way_output_model, 30);
        model_signal_test!($mode, case_31_one_way_output_void, strict_case_31_one_way_output_void, 31);
        model_signal_test!($mode, case_32_two_way_primitive_invalid, strict_case_32_two_way_primitive_invalid, 32);
        model_signal_test!($mode, case_33_two_way_primitive_valid, strict_case_33_two_way_primitive_valid, 33);
        model_signal_test!($mode, case_34_mixing_event_bindings, strict_case_34_mixing_event_bindings, 34);
        model_signal_test!($mode, case_35_allows_protected_output, strict_case_35_allows_protected_output, 35);
        model_signal_test!($mode, case_36_writable_signal_valid, strict_case_36_writable_signal_valid, 36);
        model_signal_test!($mode, case_37_writable_signal_invalid, strict_case_37_writable_signal_invalid, 37);
        model_signal_test!($mode, case_38_non_writable_signal, strict_case_38_non_writable_signal, 38);
        model_signal_test!($mode, case_39_getter_fn_valid, strict_case_39_getter_fn_valid, 39);
        model_signal_test!($mode, case_40_getter_fn_invalid, strict_case_40_getter_fn_invalid, 40);
    };
}

register_model_signal_tests!(basic);
register_model_signal_tests!(strict);
