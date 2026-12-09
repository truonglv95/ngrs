//! 1:1 conformance specs for `_submodules/angular/packages/compiler/test/typecheck/type_check_block_spec.ts`.

use ngrs_compiler::typecheck::{TemplateGuardMeta, TemplateGuardType, TypeCheckingConfig};

use crate::util::{
    TestDeclaration, TestDirective, TestHostDirective, TestInput, TestInputSpec, TestOptions,
    TestPipe, all_enabled_config, default_config, input, output, tcb, tcb_full, tcb_with_config,
};

fn assert_contains(haystack: &str, needle: &str) {
    assert!(
        haystack.contains(needle),
        "expected TCB output to contain:\n  {needle}\nactual:\n  {haystack}"
    );
}

fn assert_not_contains(haystack: &str, needle: &str) {
    assert!(
        !haystack.contains(needle),
        "expected TCB output NOT to contain:\n  {needle}\nactual:\n  {haystack}"
    );
}

#[test]
fn should_generate_a_basic_block_for_a_binding() {
    assert_contains(
        &tcb("{{hello}} {{world}}", &[]),
        r#""" + (((this).hello)) + (((this).world));"#,
    );
}

#[test]
fn should_generate_an_animation_leave_function_call() {
    let template = r#"<p (animate.leave)="animateFn($event)"></p>"#;
    let results = tcb(template, &[]);
    assert_contains(
        &results,
        "($event: i1.AnimationCallbackEvent): any => { (this).animateFn($event); };",
    );
}

#[test]
fn should_generate_literal_map_expressions() {
    let template = "{{ method({foo: a, bar: b}) }}";
    assert_contains(
        &tcb(template, &[]),
        r#"(this).method(({ "foo": ((this).a), "bar": ((this).b) }))"#,
    );
}

#[test]
fn should_generate_literal_array_expressions() {
    let template = "{{ method([a, b]) }}";
    assert_contains(
        &tcb(template, &[]),
        "(this).method([((this).a), ((this).b)])",
    );
}

#[test]
fn should_parenthesize_literal_maps_bound_to_dom_properties() {
    let template = r#"<div [class]="{foo: true, bar: false}"></div>"#;
    assert_contains(
        &tcb(template, &[]),
        r#"if (true) { ({ "foo": true, "bar": false }); }"#,
    );
}

#[test]
fn should_handle_non_null_assertions() {
    let template = "{{a!}}";
    assert_contains(&tcb(template, &[]), "((((this).a))!)");
}

#[test]
fn should_handle_unary_minus_operator() {
    let template = "{{-1}}";
    assert_contains(&tcb(template, &[]), "(-1)");
}

#[test]
fn should_assert_the_type_for_dom_events_bound_on_void_elements() {
    let result = tcb(r#"<input (input)="handleInput($event.target.value)">"#, &[]);
    assert_contains(&result, "i1.ɵassertType<typeof _t1>($event.target);");
    assert_contains(&result, "(this).handleInput((((($event).target)).value));");
}

#[test]
fn should_handle_keyed_property_access() {
    let template = "{{a[b]}}";
    assert_contains(&tcb(template, &[]), "(((this).a))[((this).b)]");
}

#[test]
fn should_handle_nested_ternary_expressions() {
    let template = "{{a ? b : c ? d : e}}";
    assert_contains(
        &tcb(template, &[]),
        "(((this).a) ? ((this).b) : ((((this).c) ? ((this).d) : (((this).e)))))",
    );
}

#[test]
fn should_handle_nullish_coalescing_operator() {
    assert_contains(
        &tcb("{{ a ?? b }}", &[]),
        "((((this).a)) ?? (((this).b)))",
    );
    assert_contains(
        &tcb("{{ a ?? b ?? c }}", &[]),
        "((((((this).a)) ?? (((this).b)))) ?? (((this).c)))",
    );
    assert_contains(
        &tcb("{{ (a ?? b) + (c ?? e) }}", &[]),
        "(((((((this).a)) ?? (((this).b))))) + ((((((this).c)) ?? (((this).e))))))",
    );
}

#[test]
fn should_handle_typeof_expressions() {
    assert_contains(&tcb("{{typeof a}}", &[]), "typeof (((this).a))");
    assert_contains(&tcb("{{!(typeof a)}}", &[]), "!((typeof (((this).a))))");
    assert_contains(
        &tcb(r#"{{!(typeof a === "object")}}"#, &[]),
        r#"!(((typeof (((this).a))) === ("object")))"#,
    );
}

#[test]
fn should_handle_void_expressions() {
    assert_contains(&tcb("{{void a}}", &[]), "void (((this).a))");
    assert_contains(&tcb("{{!(void a)}}", &[]), "!((void (((this).a))))");
    assert_contains(
        &tcb(r#"{{!(void a === "object")}}"#, &[]),
        r#"!(((void (((this).a))) === ("object")))"#,
    );
}

#[test]
fn should_handle_assignment_expressions() {
    assert_contains(
        &tcb(r#"<b (click)="a = b"></b>"#, &[]),
        "(((this).a)) = (((this).b));",
    );
    assert_contains(
        &tcb(r#"<b (click)="a += b"></b>"#, &[]),
        "(((this).a)) += (((this).b));",
    );
    assert_contains(
        &tcb(r#"<b (click)="a -= b"></b>"#, &[]),
        "(((this).a)) -= (((this).b));",
    );
    assert_contains(
        &tcb(r#"<b (click)="a *= b"></b>"#, &[]),
        "(((this).a)) *= (((this).b));",
    );
    assert_contains(
        &tcb(r#"<b (click)="a /= b"></b>"#, &[]),
        "(((this).a)) /= (((this).b));",
    );
    assert_contains(
        &tcb(r#"<b (click)="a %= b"></b>"#, &[]),
        "(((this).a)) %= (((this).b));",
    );
    assert_contains(
        &tcb(r#"<b (click)="a **= b"></b>"#, &[]),
        "(((this).a)) **= (((this).b));",
    );
    assert_contains(
        &tcb(r#"<b (click)="a &&= b"></b>"#, &[]),
        "(((this).a)) &&= (((this).b));",
    );
    assert_contains(
        &tcb(r#"<b (click)="a ||= b"></b>"#, &[]),
        "(((this).a)) ||= (((this).b));",
    );
    assert_contains(
        &tcb(r#"<b (click)="a ??= b"></b>"#, &[]),
        "(((this).a)) ??= (((this).b));",
    );
    assert_contains(&tcb(r#"<b (click)="a++"></b>"#, &[]), "(((this).a)++)");
    assert_contains(&tcb(r#"<b (click)="a--"></b>"#, &[]), "(((this).a)--)");
    assert_contains(&tcb(r#"<b (click)="++a"></b>"#, &[]), "(++((this).a))");
    assert_contains(&tcb(r#"<b (click)="--a"></b>"#, &[]), "(--((this).a))");
}

#[test]
fn should_handle_exponentiation_expressions() {
    assert_contains(
        &tcb("{{a * b ** c + d}}", &[]),
        "(((((this).a)) * (((((this).b)) ** (((this).c))))) + (((this).d)))",
    );
    assert_contains(
        &tcb("{{a ** b ** c}}", &[]),
        "((((this).a)) ** (((((this).b)) ** (((this).c)))))",
    );
}

#[test]
fn should_handle_update_expressions_as_operands_of_an_exponentiation_expression() {
    assert_contains(
        &tcb(r#"<b (click)="a++ ** 2"></b>"#, &[]),
        "(((((this).a)++)) ** (2));",
    );
    assert_contains(
        &tcb(r#"<b (click)="++a ** 2"></b>"#, &[]),
        "(((++((this).a))) ** (2));",
    );
    assert_contains(
        &tcb(r#"<b (click)="2 ** a--"></b>"#, &[]),
        "((2) ** ((((this).a)--)));",
    );
}

#[test]
fn should_handle_in_expressions() {
    assert_contains(
        &tcb("{{'bar' in {bar: 'bar'} }}", &[]),
        r#"(("bar") in (({ "bar": "bar" })))"#,
    );
    assert_contains(
        &tcb("{{!('bar' in {bar: 'bar'}) }}", &[]),
        r#"!((("bar") in (({ "bar": "bar" }))))"#,
    );
}

#[test]
fn should_handle_instanceof_expressions() {
    assert_contains(
        &tcb("{{obj instanceof MyClass}}", &[]),
        "((((this).obj)) instanceof (((this).MyClass)))",
    );
    assert_contains(
        &tcb("{{!(obj instanceof MyClass)}}", &[]),
        "!(((((this).obj)) instanceof (((this).MyClass)))))",
    );
}

#[test]
fn should_handle_attribute_values_for_directive_inputs() {
    let template = r#"<div dir inputA="value"></div>"#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "DirA".to_owned(),
        selector: Some("[dir]".to_owned()),
        inputs: vec![input("inputA", "inputA")],
        ..TestDirective::default()
    })];
    assert_contains(
        &tcb(template, &directives),
        r#"_t1 = null! as i0.DirA; _t1.inputA = ("value");"#,
    );
}

#[test]
fn should_handle_multiple_bindings_to_the_same_property() {
    let template = r#"<div dir-a [inputA]="1" [inputA]="2"></div>"#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "DirA".to_owned(),
        selector: Some("[dir-a]".to_owned()),
        inputs: vec![input("inputA", "inputA")],
        ..TestDirective::default()
    })];
    let block = tcb(template, &directives);
    assert_contains(&block, "_t1.inputA = (1);");
    assert_contains(&block, "_t1.inputA = (2);");
}

#[test]
fn should_handle_empty_bindings() {
    let template = r#"<div dir-a [inputA]=""></div>"#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "DirA".to_owned(),
        selector: Some("[dir-a]".to_owned()),
        inputs: vec![input("inputA", "inputA")],
        ..TestDirective::default()
    })];
    assert_contains(&tcb(template, &directives), "_t1.inputA = (undefined);");
}

#[test]
fn should_handle_bindings_without_value() {
    let template = "<div dir-a [inputA]></div>";
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "DirA".to_owned(),
        selector: Some("[dir-a]".to_owned()),
        inputs: vec![input("inputA", "inputA")],
        ..TestDirective::default()
    })];
    assert_contains(&tcb(template, &directives), "_t1.inputA = (undefined);");
}

#[test]
fn should_handle_implicit_vars_on_ng_template() {
    let template = "<ng-template let-a></ng-template>";
    assert_contains(&tcb(template, &[]), "var _t2 = _t1.$implicit;");
}

#[test]
fn should_handle_method_calls_of_template_variables() {
    let template = "<ng-template let-a>{{a(1)}}</ng-template>";
    let actual = tcb(template, &[]);
    assert_contains(&actual, "var _t2 = _t1.$implicit;");
    assert_contains(&actual, "_t2(1)");
}

#[test]
fn should_handle_implicit_vars_when_using_microsyntax() {
    let template = r#"<div *ngFor="let user of users"></div>"#;
    assert_contains(&tcb(template, &[]), "var _t2 = _t1.$implicit;");
}

#[test]
fn should_handle_direct_calls_of_an_implicit_template_variable() {
    let template = r#"<div *ngFor="let a of letters">{{a(1)}}</div>"#;
    let actual = tcb(template, &[]);
    assert_contains(&actual, "var _t2 = _t1.$implicit;");
    assert_contains(&actual, "_t2(1)");
}

#[test]
fn should_handle_template_literals() {
    assert_contains(
        &tcb("{{ `hello world` }}", &[]),
        r#""" + (`hello world`);"#,
    );
    assert_contains(
        &tcb("{{ `hello ${name}!!!` }}", &[]),
        r#""" + (`hello ${((this).name)}!!!`);"#,
    );
    assert_contains(
        &tcb("{{ `${a} - ${b} - ${c}` }}", &[]),
        r#""" + (`${((this).a)} - ${((this).b)} - ${((this).c)}`);"#,
    );
    assert_contains(
        &tcb("{{ `a${`hello ${name}`}b` }}", &[]),
        "(`a${`hello ${((this).name)}`}b`)",
    );
}

#[test]
fn should_handle_tagged_template_literals() {
    assert_contains(
        &tcb("{{ tag`hello world` }}", &[]),
        r#""" + (((this).tag)`hello world`);"#,
    );
    assert_contains(
        &tcb("{{ tag`hello ${name}!!!` }}", &[]),
        r#""" + (((this).tag)`hello ${((this).name)}!!!`);"#,
    );
    assert_contains(
        &tcb("{{ tag`${a} - ${b} - ${c}` }}", &[]),
        r#""" + (((this).tag)`${((this).a)} - ${((this).b)} - ${((this).c)}`);"#,
    );
}

#[test]
fn should_escape_characters_in_template_literals() {
    assert_contains(&tcb(r"{{ `a\`b` }}", &[]), r"(`a\`b`)");
    assert_contains(&tcb(r"{{ `a\${b}` }}", &[]), r"(`a$\{b}`)");
    assert_contains(&tcb(r"{{ `a\\b` }}", &[]), r"(`a\\b`)");
    assert_contains(
        &tcb(r"{{ `a\`${middle}\`b` }}", &[]),
        r"(`a\`${((this).middle)}\`b`)",
    );
}

#[test]
fn should_generate_regular_expressions() {
    let template = r#"{{ /\d+/g.test("123") }}"#;
    assert_contains(&tcb(template, &[]), r#"(((/\d+/g)).test("123"))"#);
}

// ============================================================================
// type constructors
// ============================================================================

#[test]
fn type_constructors_should_handle_missing_property_bindings() {
    let template = r#"<div dir [inputA]="foo"></div>"#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "Dir".to_owned(),
        selector: Some("[dir]".to_owned()),
        inputs: vec![input("fieldA", "inputA"), input("fieldB", "inputB")],
        is_generic: true,
        ..TestDirective::default()
    })];
    let actual = tcb(template, &directives);
    assert_contains(
        &actual,
        r#"const _ctor1: <T extends string = any>(init: Pick<i0.Dir<T>, "fieldA" | "fieldB">) => i0.Dir<T> = null!;"#,
    );
    assert_contains(
        &actual,
        r#"var _t1 = _ctor1({ "fieldA": (((this).foo)), "fieldB": 0 as any });"#,
    );
}

#[test]
fn type_constructors_should_handle_multiple_bindings_to_the_same_property() {
    let template = r#"<div dir [inputA]="1" [inputA]="2"></div>"#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "Dir".to_owned(),
        selector: Some("[dir]".to_owned()),
        inputs: vec![input("fieldA", "inputA")],
        is_generic: true,
        ..TestDirective::default()
    })];
    let block = tcb(template, &directives);
    assert_contains(&block, r#""fieldA": (1)"#);
    assert_not_contains(&block, r#""fieldA": (2)"#);
}

#[test]
fn type_constructors_should_only_apply_property_bindings_to_directives() {
    let template = r#"
      <div dir [style.color]="'blue'" [class.strong]="false" [attr.enabled]="true"></div>
    "#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "Dir".to_owned(),
        selector: Some("[dir]".to_owned()),
        inputs: vec![
            input("color", "color"),
            input("strong", "strong"),
            input("enabled", "enabled"),
        ],
        is_generic: true,
        ..TestDirective::default()
    })];
    let block = tcb(template, &directives);
    assert_not_contains(&block, "Dir.ngTypeCtor");
    assert_contains(&block, r#""blue"; false; true;"#);
}

#[test]
fn type_constructors_should_generate_a_circular_directive_reference_correctly() {
    let template = r#"
      <div dir #d="dir" [input]="d"></div>
    "#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "Dir".to_owned(),
        selector: Some("[dir]".to_owned()),
        export_as: Some(vec!["dir".to_owned()]),
        inputs: vec![input("input", "input")],
        is_generic: true,
        ..TestDirective::default()
    })];

    let actual = tcb(template, &directives);
    assert_contains(
        &actual,
        r#"const _ctor1: <T extends string = any>(init: Pick<i0.Dir<T>, "input">) => i0.Dir<T> = null!;"#,
    );
    assert_contains(
        &actual,
        r#"var _t2 = _ctor1({ "input": (null!) }); var _t1 = _t2; _t2.input = (_t1);"#,
    );
}

#[test]
fn type_constructors_should_generate_circular_references_between_two_generic_directives_correctly()
{
    let template = r#"
    <div #a="dirA" dir-a [inputA]="b">A</div>
    <div #b="dirB" dir-b [inputB]="a">B</div>
"#;
    let directives = [
        TestDeclaration::Directive(TestDirective {
            name: "DirA".to_owned(),
            selector: Some("[dir-a]".to_owned()),
            export_as: Some(vec!["dirA".to_owned()]),
            inputs: vec![input("inputA", "inputA")],
            is_generic: true,
            ..TestDirective::default()
        }),
        TestDeclaration::Directive(TestDirective {
            name: "DirB".to_owned(),
            selector: Some("[dir-b]".to_owned()),
            export_as: Some(vec!["dirB".to_owned()]),
            inputs: vec![input("inputB", "inputB")],
            is_generic: true,
            ..TestDirective::default()
        }),
    ];
    let actual = tcb(template, &directives);
    assert_contains(
        &actual,
        r#"const _ctor1: <T extends string = any>(init: Pick<i0.DirA<T>, "inputA">) => i0.DirA<T> = null!; const _ctor2: <T extends string = any>(init: Pick<i0.DirB<T>, "inputB">) => i0.DirB<T> = null!;"#,
    );
    assert_contains(
        &actual,
        r#"var _t4 = _ctor1({ "inputA": (null!) }); var _t3 = _t4; var _t2 = _ctor2({ "inputB": (_t3) }); var _t1 = _t2; _t4.inputA = (_t1); _t2.inputB = ((_t3));"#,
    );
}

#[test]
fn type_constructors_should_handle_empty_bindings() {
    let template = r#"<div dir-a [inputA]=""></div>"#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "DirA".to_owned(),
        selector: Some("[dir-a]".to_owned()),
        inputs: vec![input("inputA", "inputA")],
        is_generic: true,
        ..TestDirective::default()
    })];
    assert_contains(&tcb(template, &directives), r#""inputA": (undefined)"#);
}

#[test]
fn type_constructors_should_handle_bindings_without_value() {
    let template = "<div dir-a [inputA]></div>";
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "DirA".to_owned(),
        selector: Some("[dir-a]".to_owned()),
        inputs: vec![input("inputA", "inputA")],
        is_generic: true,
        ..TestDirective::default()
    })];
    assert_contains(&tcb(template, &directives), r#""inputA": (undefined)"#);
}

#[test]
fn type_constructors_should_use_coercion_types_if_declared() {
    let template = r#"<div dir [inputA]="foo"></div>"#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "Dir".to_owned(),
        selector: Some("[dir]".to_owned()),
        inputs: vec![input("fieldA", "inputA")],
        is_generic: true,
        coerced_input_fields: vec!["fieldA".to_owned()],
        ..TestDirective::default()
    })];
    assert_contains(
        &tcb(template, &directives),
        "var _t1 = null! as typeof i0.Dir.ngAcceptInputType_fieldA; _t1 = (((this).foo));",
    );
}

#[test]
fn type_constructors_should_handle_coercion_type_that_needs_to_be_quoted_on_a_generic_directive() {
    let template = r#"<div dir [inputA]="foo"></div>"#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "Dir".to_owned(),
        selector: Some("[dir]".to_owned()),
        inputs: vec![input("fieldA", "inputA"), input("aria-label", "aria-label")],
        coerced_input_fields: vec!["aria-label".to_owned()],
        is_generic: true,
        ..TestDirective::default()
    })];
    let block = tcb(template, &directives);

    assert_contains(
        &block,
        r#"const _ctor1: <T extends string = any>(init: Pick<i0.Dir<T>, "fieldA"> & { "aria-label": typeof i0.Dir["ngAcceptInputType_aria-label"]; }) => i0.Dir<T> = null!;"#,
    );
    assert_contains(
        &block,
        r#"var _t1 = _ctor1({ "fieldA": (((this).foo)), "aria-label": 0 as any });"#,
    );
}

#[test]
fn should_only_generate_code_for_dom_elements_that_are_actually_referenced() {
    let template = r#"
      <div></div>
      <button #me (click)="handle(me)"></button>
    "#;
    let block = tcb(template, &[]);
    assert_not_contains(&block, r#""div""#);
    assert_contains(
        &block,
        r#"var _t1 = document.createElement("button"); var _t2 = _t1; _t1.addEventListener"#,
    );
}

#[test]
fn should_generate_code_for_event_targeting_window() {
    let block = tcb(r#"<button (window:scroll)="handle()"></button>"#, &[]);
    assert_contains(
        &block,
        r#"window.addEventListener("scroll", ($event): any => { (this).handle(); });"#,
    );
}

#[test]
fn should_generate_code_for_event_targeting_document() {
    let block = tcb(r#"<button (document:click)="handle()"></button>"#, &[]);
    assert_contains(
        &block,
        r#"document.addEventListener("click", ($event): any => { (this).handle(); });"#,
    );
}

#[test]
fn should_only_generate_directive_declarations_that_have_bindings_or_are_referenced() {
    let template = r#"
      <div
        hasInput [input]="value"
        hasOutput (output)="handle()"
        hasReference #ref="ref"
        noReference
        noBindings>{{ref.a}}</div>
    "#;
    let directives = [
        TestDeclaration::Directive(TestDirective {
            name: "HasInput".to_owned(),
            selector: Some("[hasInput]".to_owned()),
            inputs: vec![input("input", "input")],
            ..TestDirective::default()
        }),
        TestDeclaration::Directive(TestDirective {
            name: "HasOutput".to_owned(),
            selector: Some("[hasOutput]".to_owned()),
            outputs: vec![output("output", "output")],
            ..TestDirective::default()
        }),
        TestDeclaration::Directive(TestDirective {
            name: "HasReference".to_owned(),
            selector: Some("[hasReference]".to_owned()),
            export_as: Some(vec!["ref".to_owned()]),
            ..TestDirective::default()
        }),
        TestDeclaration::Directive(TestDirective {
            name: "NoReference".to_owned(),
            selector: Some("[noReference]".to_owned()),
            export_as: Some(vec!["no-ref".to_owned()]),
            ..TestDirective::default()
        }),
        TestDeclaration::Directive(TestDirective {
            name: "NoBindings".to_owned(),
            selector: Some("[noBindings]".to_owned()),
            inputs: vec![input("unset", "unset")],
            ..TestDirective::default()
        }),
    ];
    let block = tcb(template, &directives);
    assert_contains(&block, "var _t1 = null! as i0.HasInput");
    assert_contains(&block, "_t1.input = (((this).value));");
    assert_contains(&block, "var _t2 = null! as i0.HasOutput");
    assert_contains(&block, r#"_t2["output"]"#);
    assert_contains(&block, "var _t4 = null! as i0.HasReference");
    assert_contains(&block, "var _t3 = _t4;");
    assert_contains(&block, "(_t3).a");
    assert_not_contains(&block, "NoBindings");
    assert_not_contains(&block, "NoReference");
}

#[test]
fn should_not_bind_inputs_outside_of_microsyntax_to_a_structural_directive() {
    let template = r#"
      <my-dir *ngFor="let foo of foos" [ngForTrackBy]="foo"></my-dir>
    "#;
    let directives = [
        TestDeclaration::Directive(TestDirective {
            name: "NgFor".to_owned(),
            selector: Some("[ngFor][ngForOf]".to_owned()),
            inputs: vec![
                input("ngForOf", "ngForOf"),
                input("ngForTrackBy", "ngForTrackBy"),
            ],
            ..TestDirective::default()
        }),
        TestDeclaration::Directive(TestDirective {
            name: "MyDir".to_owned(),
            selector: Some("my-dir".to_owned()),
            inputs: vec![input("ngForTrackBy", "ngForTrackBy")],
            ..TestDirective::default()
        }),
    ];
    let block = tcb(template, &directives);
    assert_contains(&block, "var _t1 = null! as i0.NgFor");
    assert_contains(&block, "_t1.ngForOf = (((this).foos))");
    assert_not_contains(&block, "_t1.ngForTrackBy");
    assert_contains(&block, "var _t4 = null! as i0.MyDir");
    assert_contains(&block, "_t4.ngForTrackBy =");
}

#[test]
fn should_bind_inputs_to_a_structural_directive_when_used_on_ng_template() {
    let template = r#"
      <ng-template ngFor [ngForOf]="foos" let-foo [ngForTrackBy]="foo"></ng-template>
    "#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "NgFor".to_owned(),
        selector: Some("[ngFor][ngForOf]".to_owned()),
        inputs: vec![
            input("ngForOf", "ngForOf"),
            input("ngForTrackBy", "ngForTrackBy"),
        ],
        ..TestDirective::default()
    })];
    let block = tcb(template, &directives);
    assert_contains(&block, "var _t1 = null! as i0.NgFor");
    assert_contains(&block, "_t1.ngForOf = (((this).foos))");
    assert_contains(&block, "_t1.ngForTrackBy = (((this).foo))");
}

#[test]
fn should_generate_a_forward_element_reference_correctly() {
    let template = r"
      {{ i.value }}
      <input #i>
    ";
    assert_contains(
        &tcb(template, &[]),
        r#"var _t2 = document.createElement("input"); var _t1 = _t2; "" + (((_t1).value));"#,
    );
}

#[test]
fn should_generate_a_forward_directive_reference_correctly() {
    let template = r#"
      {{d.value}}
      <div dir #d="dir"></div>
    "#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "Dir".to_owned(),
        selector: Some("[dir]".to_owned()),
        export_as: Some(vec!["dir".to_owned()]),
        ..TestDirective::default()
    })];
    assert_contains(
        &tcb(template, &directives),
        r#"var _t2 = null! as i0.Dir; var _t1 = _t2; "" + (((_t1).value));"#,
    );
}

#[test]
fn should_handle_style_and_class_bindings_specially() {
    let template = r#"
      <div [style]="a" [class]="b"></div>
    "#;
    let block = tcb(template, &[]);
    assert_contains(&block, "((this).a); ((this).b);");
    assert_not_contains(&block, ".class = ");
    assert_not_contains(&block, ".style = ");
}

#[test]
fn should_only_apply_property_bindings_to_directives() {
    let template = r#"
      <div dir [style.color]="'blue'" [class.strong]="false" [attr.enabled]="true"></div>
    "#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "Dir".to_owned(),
        selector: Some("[dir]".to_owned()),
        inputs: vec![
            input("color", "color"),
            input("strong", "strong"),
            input("enabled", "enabled"),
        ],
        ..TestDirective::default()
    })];
    let block = tcb(template, &directives);
    assert_not_contains(&block, "var _t1 = null! as Dir;");
    assert_not_contains(&block, r#""color""#);
    assert_not_contains(&block, r#""strong""#);
    assert_not_contains(&block, r#""enabled""#);
    assert_contains(&block, r#""blue"; false; true;"#);
}

#[test]
fn should_generate_a_circular_directive_reference_correctly() {
    let template = r#"
      <div dir #d="dir" [input]="d"></div>
    "#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "Dir".to_owned(),
        selector: Some("[dir]".to_owned()),
        export_as: Some(vec!["dir".to_owned()]),
        inputs: vec![input("input", "input")],
        ..TestDirective::default()
    })];
    assert_contains(
        &tcb(template, &directives),
        "var _t2 = null! as i0.Dir; var _t1 = _t2; _t2.input = (_t1);",
    );
}

#[test]
fn should_generate_circular_references_between_two_directives_correctly() {
    let template = r#"
    <div #a="dirA" dir-a [inputA]="b">A</div>
    <div #b="dirB" dir-b [inputB]="a">B</div>
"#;
    let directives = [
        TestDeclaration::Directive(TestDirective {
            name: "DirA".to_owned(),
            selector: Some("[dir-a]".to_owned()),
            export_as: Some(vec!["dirA".to_owned()]),
            inputs: vec![input("inputA", "inputA")],
            ..TestDirective::default()
        }),
        TestDeclaration::Directive(TestDirective {
            name: "DirB".to_owned(),
            selector: Some("[dir-b]".to_owned()),
            export_as: Some(vec!["dirB".to_owned()]),
            inputs: vec![input("inputA", "inputB")],
            ..TestDirective::default()
        }),
    ];
    assert_contains(
        &tcb(template, &directives),
        "var _t2 = null! as i0.DirB; var _t1 = _t2; var _t3 = null! as i0.DirA; _t3.inputA = (_t1); var _t4 = _t3; _t2.inputA = (_t4);",
    );
}

#[test]
fn should_handle_undeclared_properties() {
    let template = r#"<div dir [inputA]="foo"></div>"#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "Dir".to_owned(),
        selector: Some("[dir]".to_owned()),
        inputs: vec![input("fieldA", "inputA")],
        undeclared_input_fields: vec!["fieldA".to_owned()],
        ..TestDirective::default()
    })];
    let block = tcb(template, &directives);
    assert_not_contains(&block, "var _t1 = null! as Dir;");
    assert_contains(&block, "(((this).foo)); ");
}

#[test]
fn should_assign_restricted_properties_to_temp_variables_by_default() {
    let template = r#"<div dir [inputA]="foo"></div>"#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "Dir".to_owned(),
        selector: Some("[dir]".to_owned()),
        inputs: vec![input("fieldA", "inputA")],
        restricted_input_fields: vec!["fieldA".to_owned()],
        ..TestDirective::default()
    })];
    assert_contains(
        &tcb(template, &directives),
        r#"var _t1 = null! as i0.Dir; var _t2 = null! as (typeof _t1)["fieldA"]; null! as typeof _t1.fieldA; _t2 = (((this).foo)); "#,
    );
}

#[test]
fn should_assign_properties_via_element_access_for_field_names_that_are_not_js_identifiers() {
    let template = r#"<div dir [inputA]="foo"></div>"#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "Dir".to_owned(),
        selector: Some("[dir]".to_owned()),
        inputs: vec![input("some-input.xs", "inputA")],
        string_literal_input_fields: vec!["some-input.xs".to_owned()],
        ..TestDirective::default()
    })];
    let block = tcb(template, &directives);
    assert_contains(
        &block,
        r#"var _t1 = null! as i0.Dir; _t1["some-input.xs"] = (((this).foo)); "#,
    );
}

#[test]
fn should_handle_a_single_property_bound_to_multiple_fields() {
    let template = r#"<div dir [inputA]="foo"></div>"#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "Dir".to_owned(),
        selector: Some("[dir]".to_owned()),
        inputs: vec![input("field1", "inputA"), input("field2", "inputA")],
        ..TestDirective::default()
    })];
    assert_contains(
        &tcb(template, &directives),
        "var _t1 = null! as i0.Dir; _t1.field2 = _t1.field1 = (((this).foo));",
    );
}

#[test]
fn should_handle_a_single_property_bound_to_multiple_fields_where_one_of_them_is_coerced() {
    let template = r#"<div dir [inputA]="foo"></div>"#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "Dir".to_owned(),
        selector: Some("[dir]".to_owned()),
        inputs: vec![input("field1", "inputA"), input("field2", "inputA")],
        coerced_input_fields: vec!["field1".to_owned()],
        ..TestDirective::default()
    })];
    assert_contains(
        &tcb(template, &directives),
        "var _t1 = null! as typeof i0.Dir.ngAcceptInputType_field1; var _t2 = null! as i0.Dir; _t2.field2 = _t1 = (((this).foo));",
    );
}

#[test]
fn should_handle_a_single_property_bound_to_multiple_fields_where_one_of_them_is_undeclared() {
    let template = r#"<div dir [inputA]="foo"></div>"#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "Dir".to_owned(),
        selector: Some("[dir]".to_owned()),
        inputs: vec![input("field1", "inputA"), input("field2", "inputA")],
        undeclared_input_fields: vec!["field1".to_owned()],
        ..TestDirective::default()
    })];
    assert_contains(
        &tcb(template, &directives),
        "var _t1 = null! as i0.Dir; _t1.field2 = (((this).foo));",
    );
}

#[test]
fn should_use_coercion_types_if_declared() {
    let template = r#"<div dir [inputA]="foo"></div>"#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "Dir".to_owned(),
        selector: Some("[dir]".to_owned()),
        inputs: vec![input("fieldA", "inputA")],
        coerced_input_fields: vec!["fieldA".to_owned()],
        ..TestDirective::default()
    })];
    let block = tcb(template, &directives);
    assert_not_contains(&block, "var _t1 = null! as Dir;");
    assert_contains(
        &block,
        "var _t1 = null! as typeof i0.Dir.ngAcceptInputType_fieldA; _t1 = (((this).foo));",
    );
}

#[test]
fn should_use_coercion_types_if_declared_even_when_backing_field_is_not_declared() {
    let template = r#"<div dir [inputA]="foo"></div>"#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "Dir".to_owned(),
        selector: Some("[dir]".to_owned()),
        inputs: vec![input("fieldA", "inputA")],
        coerced_input_fields: vec!["fieldA".to_owned()],
        undeclared_input_fields: vec!["fieldA".to_owned()],
        ..TestDirective::default()
    })];
    let block = tcb(template, &directives);
    assert_not_contains(&block, "var _t1 = null! as Dir;");
    assert_contains(
        &block,
        "var _t1 = null! as typeof i0.Dir.ngAcceptInputType_fieldA; _t1 = (((this).foo));",
    );
}

#[test]
fn should_use_transform_type_if_an_input_has_one() {
    let template = r#"<div dir [fieldA]="expr"></div>"#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "Dir".to_owned(),
        selector: Some("[dir]".to_owned()),
        inputs: vec![(
            "fieldA".to_owned(),
            TestInputSpec::Full(TestInput {
                binding_property_name: "fieldA".to_owned(),
                class_property_name: "fieldA".to_owned(),
                required: false,
                is_signal: false,
                transform_type: Some("boolean | string".to_owned()),
            }),
        )],
        coerced_input_fields: vec!["fieldA".to_owned()],
        ..TestDirective::default()
    })];

    let block = tcb(template, &directives);
    assert_contains(
        &block,
        "var _t1 = null! as boolean | string; _t1 = (((this).expr));",
    );
}

#[test]
fn should_handle_any_casts() {
    let template = "{{$any(a)}}";
    let block = tcb(template, &[]);
    assert_contains(&block, "(((this).a) as any)");
}

#[test]
fn should_handle_any_accessed_through_this() {
    let template = "{{this.$any(a)}}";
    let block = tcb(template, &[]);
    assert_contains(&block, "((this).$any(((this).a)))");
}

#[test]
fn should_handle_any_accessed_through_a_property_read() {
    let template = "{{foo.$any(a)}}";
    let block = tcb(template, &[]);
    assert_contains(&block, "((((this).foo)).$any(((this).a)))");
}

#[test]
fn should_handle_a_two_way_binding_to_an_input_output_pair() {
    let template = r#"<div twoWay [(input)]="value"></div>"#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "TwoWay".to_owned(),
        selector: Some("[twoWay]".to_owned()),
        inputs: vec![input("input", "input")],
        outputs: vec![output("inputChange", "inputChange")],
        ..TestDirective::default()
    })];
    let block = tcb(template, &directives);
    assert_contains(&block, "var _t1 = null! as i0.TwoWay;");
    assert_contains(&block, "_t1.input = i1.ɵunwrapWritableSignal((((this).value)));");
}

#[test]
fn should_handle_a_two_way_binding_to_an_input_output_pair_of_a_generic_directive() {
    let template = r#"<div twoWay [(input)]="value"></div>"#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "TwoWay".to_owned(),
        selector: Some("[twoWay]".to_owned()),
        inputs: vec![input("input", "input")],
        outputs: vec![output("inputChange", "inputChange")],
        is_generic: true,
        ..TestDirective::default()
    })];
    let block = tcb(template, &directives);
    assert_contains(
        &block,
        r#"const _ctor1: <T extends string = any>(init: Pick<i0.TwoWay<T>, "input">) => i0.TwoWay<T> = null!"#,
    );
    assert_contains(
        &block,
        r#"var _t1 = _ctor1({ "input": (i1.ɵunwrapWritableSignal(((this).value))) });"#,
    );
    assert_contains(&block, "_t1.input = i1.ɵunwrapWritableSignal((((this).value)));");
}

#[test]
fn should_handle_a_two_way_binding_to_a_model() {
    let template = r#"<div twoWay [(input)]="value"></div>"#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "TwoWay".to_owned(),
        selector: Some("[twoWay]".to_owned()),
        inputs: vec![(
            "input".to_owned(),
            TestInputSpec::Full(TestInput {
                class_property_name: "input".to_owned(),
                binding_property_name: "input".to_owned(),
                required: false,
                is_signal: true,
                transform_type: None,
            }),
        )],
        outputs: vec![output("inputChange", "inputChange")],
        ..TestDirective::default()
    })];
    let block = tcb(template, &directives);
    assert_contains(&block, "var _t1 = null! as i0.TwoWay;");
    assert_contains(
        &block,
        "_t1.input[i1.ɵINPUT_SIGNAL_BRAND_WRITE_TYPE] = i1.ɵunwrapWritableSignal((((this).value)));",
    );
}

#[test]
fn should_handle_a_two_way_binding_to_an_input_with_a_transform() {
    let template = r#"<div twoWay [(input)]="value"></div>"#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "TwoWay".to_owned(),
        selector: Some("[twoWay]".to_owned()),
        inputs: vec![(
            "input".to_owned(),
            TestInputSpec::Full(TestInput {
                class_property_name: "input".to_owned(),
                binding_property_name: "input".to_owned(),
                required: false,
                is_signal: false,
                transform_type: Some("boolean | string".to_owned()),
            }),
        )],
        outputs: vec![output("inputChange", "inputChange")],
        coerced_input_fields: vec!["input".to_owned()],
        ..TestDirective::default()
    })];
    let block = tcb(template, &directives);
    assert_contains(&block, "var _t1 = null! as boolean | string;");
    assert_contains(&block, "_t1 = i1.ɵunwrapWritableSignal((((this).value)));");
}

#[test]
fn should_handle_an_input_binding_to_a_coerced_field_that_needs_to_be_quoted() {
    let template = r#"<div dir [aria-label]="foo"></div>"#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "Dir".to_owned(),
        selector: Some("[dir]".to_owned()),
        inputs: vec![input("aria-label", "aria-label")],
        coerced_input_fields: vec!["aria-label".to_owned()],
        ..TestDirective::default()
    })];

    let block = tcb(template, &directives);
    assert_contains(
        &block,
        r#"var _t1 = null! as typeof i0.Dir["ngAcceptInputType_aria-label"];"#,
    );
    assert_contains(&block, "_t1 = (((this).foo));");
}

// ============================================================================
// experimental DOM checking via lib.dom.d.ts
// ============================================================================

#[test]
fn experimental_dom_checking_should_translate_unclaimed_bindings_to_their_property_equivalent() {
    let template = r#"<label [for]="'test'"></label>"#;
    let config = TypeCheckingConfig {
        check_type_of_dom_bindings: true,
        ..all_enabled_config()
    };
    assert_contains(
        &tcb_with_config(template, &[], config),
        r#"_t1["htmlFor"] = ("test");"#,
    );
}

// ============================================================================
// template guards
// ============================================================================

#[test]
fn template_guards_should_emit_invocation_guards() {
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "NgIf".to_owned(),
        selector: Some("[ngIf]".to_owned()),
        inputs: vec![input("ngIf", "ngIf")],
        ng_template_guards: vec![TemplateGuardMeta {
            input_name: "ngIf".to_owned(),
            r#type: TemplateGuardType::Invocation,
        }],
        ..TestDirective::default()
    })];
    let template = r#"<div *ngIf="person">{{person.name}}</div>"#;
    let block = tcb(template, &directives);
    assert_contains(&block, "if (i0.NgIf.ngTemplateGuard_ngIf(_t1, ((this).person)))");
}

#[test]
fn template_guards_should_emit_binding_guards() {
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "NgIf".to_owned(),
        selector: Some("[ngIf]".to_owned()),
        inputs: vec![input("ngIf", "ngIf")],
        ng_template_guards: vec![TemplateGuardMeta {
            input_name: "ngIf".to_owned(),
            r#type: TemplateGuardType::Binding,
        }],
        ..TestDirective::default()
    })];
    let template = r#"<div *ngIf="person !== null">{{person.name}}</div>"#;
    let block = tcb(template, &directives);
    assert_contains(&block, "if ((((this).person)) !== (null))");
}

#[test]
fn template_guards_should_not_emit_guards_when_the_child_scope_is_empty() {
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "NgIf".to_owned(),
        selector: Some("[ngIf]".to_owned()),
        inputs: vec![input("ngIf", "ngIf")],
        ng_template_guards: vec![TemplateGuardMeta {
            input_name: "ngIf".to_owned(),
            r#type: TemplateGuardType::Invocation,
        }],
        ..TestDirective::default()
    })];
    let template = r#"<div *ngIf="person">static</div>"#;
    let block = tcb(template, &directives);
    assert_not_contains(&block, "NgIf.ngTemplateGuard_ngIf");
}

// ============================================================================
// outputs
// ============================================================================

#[test]
fn outputs_should_emit_subscribe_calls_for_directive_outputs() {
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "Dir".to_owned(),
        selector: Some("[dir]".to_owned()),
        outputs: vec![output("outputField", "dirOutput")],
        ..TestDirective::default()
    })];
    let template = r#"<div dir (dirOutput)="foo($event)"></div>"#;
    let block = tcb(template, &directives);
    assert_contains(
        &block,
        r#"_t1["outputField"].subscribe(($event): any => { (this).foo($event); });"#,
    );
}

#[test]
fn outputs_should_emit_a_listener_function_with_animation_event_for_animation_events() {
    let template = r#"<div (@animation.done)="foo($event)"></div>"#;
    let block = tcb(template, &[]);
    assert_contains(
        &block,
        "($event: i1.AnimationEvent): any => { (this).foo($event); }",
    );
}

#[test]
fn outputs_should_emit_add_event_listener_calls_for_unclaimed_outputs() {
    let template = r#"<div (event)="foo($event)"></div>"#;
    let block = tcb(template, &[]);
    assert_contains(
        &block,
        r#"_t1.addEventListener("event", ($event): any => { (this).foo($event); });"#,
    );
}

#[test]
fn outputs_should_allow_to_cast_event_using_any() {
    let template = r#"<div (event)="foo($any($event))"></div>"#;
    let block = tcb(template, &[]);
    assert_contains(
        &block,
        r#"_t1.addEventListener("event", ($event): any => { (this).foo(($event as any)); });"#,
    );
}

#[test]
fn outputs_should_handle_any_cast_in_a_two_way_binding() {
    let template = r#"<div twoWay [(input)]="$any(value)"></div>"#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "TwoWay".to_owned(),
        selector: Some("[twoWay]".to_owned()),
        inputs: vec![input("input", "input")],
        outputs: vec![output("inputChange", "inputChange")],
        ..TestDirective::default()
    })];
    let block = tcb(template, &directives);
    assert_contains(&block, "var _t1 = null! as i0.TwoWay;");
    assert_contains(
        &block,
        "_t1.input = i1.ɵunwrapWritableSignal(((((this).value) as any)));",
    );
}

#[test]
fn outputs_should_detect_writes_to_template_variables() {
    let template = r#"<ng-template let-v><div (event)="v = 3"></div></ng-template>"#;
    let block = tcb(template, &[]);
    assert_contains(
        &block,
        r#"_t3.addEventListener("event", ($event): any => { (_t2 = 3); });"#,
    );
}

#[test]
fn outputs_should_ignore_accesses_to_event_through_this() {
    let template = r#"<div (event)="foo(this.$event)"></div>"#;
    let block = tcb(template, &[]);
    assert_contains(
        &block,
        r#"_t1.addEventListener("event", ($event): any => { (this).foo(((this).$event)); });"#,
    );
}

fn config_directives() -> Vec<TestDeclaration> {
    vec![TestDeclaration::Directive(TestDirective {
        name: "Dir".to_owned(),
        selector: Some("[dir]".to_owned()),
        export_as: Some(vec!["dir".to_owned()]),
        inputs: vec![input("dirInput", "dirInput")],
        outputs: vec![output("outputField", "dirOutput")],
        has_ng_template_context_guard: true,
        ..TestDirective::default()
    })]
}

fn base_config() -> TypeCheckingConfig {
    default_config()
}

// ============================================================================
// config.applyTemplateContextGuards
// ============================================================================

#[test]
fn config_apply_template_context_guards_should_apply_when_enabled() {
    let template = "<div *dir>{{ value }}</div>";
    let block = tcb(template, &config_directives());
    assert_contains(&block, "if (i0.Dir.ngTemplateContextGuard(");
}

#[test]
fn config_apply_template_context_guards_should_not_apply_when_disabled() {
    let template = "<div *dir>{{ value }}</div>";
    let disabled = TypeCheckingConfig {
        apply_template_context_guards: false,
        ..base_config()
    };
    let block = tcb_with_config(template, &config_directives(), disabled);
    assert_not_contains(&block, "if (i0.Dir.ngTemplateContextGuard(");
}

// ============================================================================
// config.checkTemplateBodies
// ============================================================================

#[test]
fn config_check_template_bodies_should_descend_into_template_bodies_when_enabled() {
    let template = "<ng-template #ref>{{a}}</ng-template>{{ref}}";
    let block = tcb(template, &config_directives());
    assert_contains(&block, "((this).a)");
}

#[test]
fn config_check_template_bodies_should_not_descend_into_template_bodies_when_disabled() {
    let template = "<ng-template #ref>{{a}}</ng-template>{{ref}}";
    let disabled = TypeCheckingConfig {
        check_template_bodies: false,
        ..base_config()
    };
    let block = tcb_with_config(template, &config_directives(), disabled);
    assert_not_contains(&block, "((this).a)");
}

#[test]
fn config_check_template_bodies_generates_a_references_var_when_enabled() {
    let template = "<ng-template #ref>{{a}}</ng-template>{{ref}}";
    let block = tcb(template, &config_directives());
    assert_contains(&block, "var _t1 = (_t2 as any as i1.TemplateRef<any>);");
}

#[test]
fn config_check_template_bodies_generates_a_reference_var_when_disabled() {
    let template = "<ng-template #ref>{{a}}</ng-template>{{ref}}";
    let disabled = TypeCheckingConfig {
        check_template_bodies: false,
        ..base_config()
    };
    let block = tcb_with_config(template, &config_directives(), disabled);
    assert_contains(&block, "var _t1 = (_t2 as any as i1.TemplateRef<any>);");
}

// ============================================================================
// config.strictNullInputBindings
// ============================================================================

#[test]
fn config_strict_null_input_bindings_should_include_null_and_undefined_when_enabled() {
    let template = r#"<div dir [dirInput]="a" [nonDirInput]="b"></div>"#;
    let block = tcb(template, &config_directives());
    assert_contains(&block, "_t1.dirInput = (((this).a));");
    assert_contains(&block, "((this).b);");
}

#[test]
fn config_strict_null_input_bindings_should_use_non_null_assertion_when_disabled() {
    let template = r#"<div dir [dirInput]="a" [nonDirInput]="b"></div>"#;
    let disabled = TypeCheckingConfig {
        strict_null_input_bindings: false,
        ..base_config()
    };
    let block = tcb_with_config(template, &config_directives(), disabled);
    assert_contains(&block, "_t1.dirInput = ((((this).a))!);");
    assert_contains(&block, "(((this).b))!;");
}

// ============================================================================
// config.checkTypeOfBindings
// ============================================================================

#[test]
fn config_check_type_of_bindings_should_check_types_of_bindings_when_enabled() {
    let template = r#"<div dir [dirInput]="a" [nonDirInput]="b"></div>"#;
    let block = tcb(template, &config_directives());
    assert_contains(&block, "_t1.dirInput = (((this).a));");
    assert_contains(&block, "((this).b);");
}

#[test]
fn config_check_type_of_bindings_should_not_check_types_of_bindings_when_disabled() {
    let template = r#"<div dir [dirInput]="a" [nonDirInput]="b"></div>"#;
    let disabled = TypeCheckingConfig {
        check_type_of_input_bindings: false,
        ..base_config()
    };
    let block = tcb_with_config(template, &config_directives(), disabled);
    assert_contains(&block, "_t1.dirInput = (((((this).a)) as any));");
    assert_contains(&block, "((((this).b)) as any);");
}

#[test]
fn config_check_type_of_bindings_should_wrap_cast_to_any_in_parentheses_when_required() {
    let template = r#"<div dir [dirInput]="a === b"></div>"#;
    let disabled = TypeCheckingConfig {
        check_type_of_input_bindings: false,
        ..base_config()
    };
    let block = tcb_with_config(template, &config_directives(), disabled);
    assert_contains(&block, "_t1.dirInput = ((((((this).a)) === (((this).b))) as any));");
}

// ============================================================================
// config.checkTypeOfOutputEvents
// ============================================================================

#[test]
fn config_check_type_of_output_events_should_check_types_of_directive_outputs_when_enabled() {
    let template = r#"<div dir (dirOutput)="foo($event)" (nonDirOutput)="foo($event)"></div>"#;
    let block = tcb(template, &config_directives());
    assert_contains(
        &block,
        r#"_t1["outputField"].subscribe(($event): any => { (this).foo($event); });"#,
    );
    assert_contains(
        &block,
        r#"_t2.addEventListener("nonDirOutput", ($event): any => { (this).foo($event); });"#,
    );
}

#[test]
fn config_check_type_of_output_events_should_not_check_types_of_directive_outputs_when_disabled() {
    let template = r#"<div dir (dirOutput)="foo($event)" (nonDirOutput)="foo($event)"></div>"#;
    let disabled = TypeCheckingConfig {
        check_type_of_output_events: false,
        ..base_config()
    };
    let block = tcb_with_config(template, &config_directives(), disabled);
    assert_contains(&block, "($event: any): any => { (this).foo($event); }");
    assert_contains(
        &block,
        r#"addEventListener("nonDirOutput", ($event): any => { (this).foo($event); });"#,
    );
}

// ============================================================================
// config.checkTypeOfAnimationEvents
// ============================================================================

#[test]
fn config_check_type_of_animation_events_should_check_when_enabled() {
    let template = r#"<div (@animation.done)="foo($event)"></div>"#;
    let block = tcb(template, &config_directives());
    assert_contains(
        &block,
        "($event: i1.AnimationEvent): any => { (this).foo($event); }",
    );
}

#[test]
fn config_check_type_of_animation_events_should_not_check_when_disabled() {
    let template = r#"<div (@animation.done)="foo($event)"></div>"#;
    let disabled = TypeCheckingConfig {
        check_type_of_animation_events: false,
        ..base_config()
    };
    let block = tcb_with_config(template, &config_directives(), disabled);
    assert_contains(&block, "($event: any): any => { (this).foo($event); }");
}

// ============================================================================
// config.checkTypeOfDomEvents
// ============================================================================

#[test]
fn config_check_type_of_dom_events_should_check_when_enabled() {
    let template = r#"<div dir (dirOutput)="foo($event)" (nonDirOutput)="foo($event)"></div>"#;
    let block = tcb(template, &config_directives());
    assert_contains(
        &block,
        r#"_t1["outputField"].subscribe(($event): any => { (this).foo($event); });"#,
    );
    assert_contains(
        &block,
        r#"_t2.addEventListener("nonDirOutput", ($event): any => { (this).foo($event); });"#,
    );
}

#[test]
fn config_check_type_of_dom_events_should_not_check_when_disabled() {
    let template = r#"<div dir (dirOutput)="foo($event)" (nonDirOutput)="foo($event)"></div>"#;
    let disabled = TypeCheckingConfig {
        check_type_of_dom_events: false,
        ..base_config()
    };
    let block = tcb_with_config(template, &config_directives(), disabled);
    assert_contains(
        &block,
        r#"_t1["outputField"].subscribe(($event): any => { (this).foo($event); });"#,
    );
    assert_contains(&block, "($event: any): any => { (this).foo($event); }");
}

// ============================================================================
// config.checkTypeOfDomReferences
// ============================================================================

#[test]
fn config_check_type_of_dom_references_should_trace_references_when_enabled() {
    let template = "<input #ref>{{ref.value}}";
    let block = tcb(template, &[]);
    assert_contains(&block, "(_t1).value");
}

#[test]
fn config_check_type_of_dom_references_should_use_any_for_reference_types_when_disabled() {
    let template = "<input #ref>{{ref.value}}";
    let disabled = TypeCheckingConfig {
        check_type_of_dom_references: false,
        ..base_config()
    };
    let block = tcb_with_config(template, &[], disabled);
    assert_contains(&block, r#"var _t1 = _t2 as any; "" + (((_t1).value));"#);
}

// ============================================================================
// config.checkTypeOfNonDomReferences
// ============================================================================

#[test]
fn config_check_type_of_non_dom_references_should_trace_references_to_a_directive_when_enabled() {
    let template = r#"<div dir #ref="dir">{{ref.value}}</div><ng-template #ref2></ng-template>{{ref2.value2}}"#;
    let block = tcb(template, &config_directives());
    assert_contains(&block, "(_t1).value");
}

#[test]
fn config_check_type_of_non_dom_references_should_trace_references_to_an_ng_template_when_enabled()
{
    let template = r#"<div dir #ref="dir">{{ref.value}}</div><ng-template #ref2></ng-template>{{ref2.value2}}"#;
    let block = tcb(template, &config_directives());
    assert_contains(
        &block,
        r#"var _t3 = (_t4 as any as i1.TemplateRef<any>); "" + (((_t3).value2));"#,
    );
}

#[test]
fn config_check_type_of_non_dom_references_should_use_any_for_reference_types_when_disabled() {
    let template = r#"<div dir #ref="dir">{{ref.value}}</div><ng-template #ref2></ng-template>{{ref2.value2}}"#;
    let disabled = TypeCheckingConfig {
        check_type_of_non_dom_references: false,
        ..base_config()
    };
    let block = tcb_with_config(template, &config_directives(), disabled);
    assert_contains(&block, r#"var _t1 = _t2 as any; "" + (((_t1).value));"#);
}

// ============================================================================
// config.checkTypeOfAttributes
// ============================================================================

#[test]
fn config_check_type_of_attributes_should_assign_string_value_to_the_input_when_enabled() {
    let template = r#"<textarea dir disabled cols="3" [rows]="2">{{ref.value}}</textarea>"#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "Dir".to_owned(),
        selector: Some("[dir]".to_owned()),
        inputs: vec![
            input("disabled", "disabled"),
            input("cols", "cols"),
            input("rows", "rows"),
        ],
        ..TestDirective::default()
    })];
    let block = tcb(template, &directives);
    assert_contains(&block, r#"_t1.disabled = ("");"#);
    assert_contains(&block, r#"_t1.cols = ("3");"#);
    assert_contains(&block, "_t1.rows = (2);");
}

#[test]
fn config_check_type_of_attributes_should_use_any_for_attributes_but_still_check_bound_attributes_when_disabled()
 {
    let template = r#"<textarea dir disabled cols="3" [rows]="2">{{ref.value}}</textarea>"#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "Dir".to_owned(),
        selector: Some("[dir]".to_owned()),
        inputs: vec![
            input("disabled", "disabled"),
            input("cols", "cols"),
            input("rows", "rows"),
        ],
        ..TestDirective::default()
    })];
    let disabled = TypeCheckingConfig {
        check_type_of_attributes: false,
        ..base_config()
    };
    let block = tcb_with_config(template, &directives, disabled);
    assert_not_contains(&block, r#""disabled""#);
    assert_not_contains(&block, r#""cols""#);
    assert_contains(&block, "_t1.rows = (2);");
}

// ============================================================================
// config.checkTypeOfPipes
// ============================================================================

#[test]
fn config_check_type_of_pipes_should_check_types_of_pipes_when_enabled() {
    let template = "{{a | test:b:c}}";
    let pipes = [TestDeclaration::Pipe(TestPipe::new("TestPipe", "test"))];
    let block = tcb(template, &pipes);
    assert_contains(&block, "var _pipe1 = null! as i0.TestPipe;");
    assert_contains(&block, "(_pipe1.transform(((this).a), ((this).b), ((this).c)));");
}

#[test]
fn config_check_type_of_pipes_should_not_check_types_of_pipes_when_disabled() {
    let template = "{{a | test:b:c}}";
    let pipes = [TestDeclaration::Pipe(TestPipe::new("TestPipe", "test"))];
    let disabled = TypeCheckingConfig {
        check_type_of_pipes: false,
        ..base_config()
    };
    let block = tcb_with_config(template, &pipes, disabled);
    assert_contains(&block, "var _pipe1 = null! as i0.TestPipe;");
    assert_contains(
        &block,
        "((_pipe1.transform as any)(((this).a), ((this).b), ((this).c))",
    );
}

#[test]
fn config_check_type_of_pipes_should_preserve_type_inference_without_explicitly_filling_generic_arguments()
 {
    let generic_pipes = [TestDeclaration::Pipe(TestPipe {
        name: "GenericPipe".to_owned(),
        pipe_name: "generic".to_owned(),
        is_standalone: false,
        is_generic: true,
    })];
    let block = tcb("{{a | generic}}", &generic_pipes);
    assert_contains(&block, "var _pipe1 = null! as i0.GenericPipe;");
    assert_not_contains(&block, "var _pipe1 = null! as i0.GenericPipe<any>;");
}

// ============================================================================
// config.strictSafeNavigationTypes
// ============================================================================

#[test]
fn config_strict_safe_navigation_types_should_use_undefined_when_enabled() {
    let template = "{{a?.b}} {{a?.method()}} {{a?.[0]}} {{a.optionalMethod?.()}}";
    let block = tcb(template, &config_directives());
    assert_contains(&block, "(((this).a))?.method?.())");
    assert_contains(&block, "((((this).a))?.b)");
    assert_contains(&block, "((((this).a))?.[0])");
    assert_contains(&block, "(((((this).a)).optionalMethod))?.())");
}

#[test]
fn config_strict_safe_navigation_types_should_use_undefined_when_using_safe_navigation_migration() {
    let template = "{{$safeNavigationMigration(a?.b)}} {{$safeNavigationMigration(a?.method())}} {{$safeNavigationMigration(a?.[0])}} {{$safeNavigationMigration(a.optionalMethod?.())}}";
    let block = tcb(template, &config_directives());
    assert_contains(&block, "((((this).a))?.method?.())");
    assert_contains(&block, "((((this).a))?.b)");
    assert_contains(&block, "((((this).a))?.[0])");
    assert_contains(&block, "((((((this).a)).optionalMethod))?.())");
}

#[test]
fn config_strict_safe_navigation_types_should_use_any_when_disabled() {
    let template = "{{a?.b}} {{a?.method()}} {{a?.[0]}} {{a.optionalMethod?.()}}";
    let disabled = TypeCheckingConfig {
        strict_safe_navigation_types: false,
        ..base_config()
    };
    let block = tcb_with_config(template, &config_directives(), disabled);
    assert_contains(&block, "((((((this).a))!.method as any) as any)())");
    assert_contains(&block, "((((this).a))!.b as any)");
    assert_contains(&block, "(((((this).a))![0] as any)");
    assert_contains(&block, "((((((this).a)).optionalMethod))!() as any)");
}

#[test]
fn config_strict_safe_navigation_types_should_produce_correct_ts_expression_without_extra_parentheses_for_chains()
 {
    let dirs = config_directives();
    assert_contains(&tcb("{{ a?.b.c }}", &dirs), "((((this).a))?.b.c)");
    assert_contains(&tcb("{{ a?.b.c.d }}", &dirs), "((((this).a))?.b.c.d)");
    assert_contains(&tcb("{{ a?.b?.c }}", &dirs), "(((((this).a))?.b)?.c)");
    assert_contains(
        &tcb("{{ a?.b['c'].d }}", &dirs),
        r#"((((this).a))?.b["c"].d)"#,
    );
    assert_contains(&tcb("{{ a?.b().c }}", &dirs), "((((this).a))?.b?.().c)");
    assert_contains(
        &tcb("{{ a?.b?.().c }}", &dirs),
        "(((((this).a))?.b)?.().c)",
    );
}

// ============================================================================
// config.strictSafeNavigationTypes (View Engine bug emulation)
// ============================================================================

#[test]
fn config_strict_safe_navigation_ve_emulation_should_check_presence_on_receiver_when_enabled() {
    let template =
        "{{a.method()?.b}} {{a()?.method()}} {{a.method()?.[0]}} {{a.method()?.otherMethod?.()}}";
    let block = tcb(template, &config_directives());
    assert_contains(&block, "(((((this).a)).method())?.b)");
    assert_contains(&block, "(((this).a())?.method?.())");
    assert_contains(&block, "(((((this).a)).method())?.[0])");
    assert_contains(&block, "((((((this).a)).method())?.otherMethod)?.())");
}

#[test]
fn config_strict_safe_navigation_ve_emulation_should_not_check_presence_on_receiver_when_disabled()
{
    let template =
        "{{a.method()?.b}} {{a()?.method()}} {{a.method()?.[0]}} {{a.method()?.otherMethod?.()}}";
    let disabled = TypeCheckingConfig {
        strict_safe_navigation_types: false,
        ..base_config()
    };
    let block = tcb_with_config(template, &config_directives(), disabled);
    assert_contains(&block, "(((((this).a)).method()) as any).b");
    assert_contains(&block, "(((((this).a()) as any).method as any)())");
    assert_contains(&block, "(((((this).a)).method()) as any)[0]");
    assert_contains(
        &block,
        "(((((((this).a)).method()) as any).otherMethod)!() as any)",
    );
}

// ============================================================================
// config.strictContextGenerics
// ============================================================================

#[test]
fn config_strict_context_generics_should_use_generic_type_of_context_when_enabled() {
    let block = tcb("Test", &[]);
    assert_contains(&block, "function _tcb1<T extends string>(this: i0.Test<T>)");
}

#[test]
fn config_strict_context_generics_should_use_any_for_context_generic_type_when_disabled() {
    let disabled = TypeCheckingConfig {
        use_context_generic_type: false,
        ..base_config()
    };
    let block = tcb_with_config("Test", &[], disabled);
    assert_contains(&block, "function _tcb1(this: i0.Test<any>)");
}

// ============================================================================
// config.checkAccessModifiersForInputBindings
// ============================================================================

#[test]
fn config_access_modifiers_should_assign_restricted_properties_via_element_access_for_non_js_identifiers()
 {
    let template = r#"<div dir [inputA]="foo"></div>"#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "Dir".to_owned(),
        selector: Some("[dir]".to_owned()),
        inputs: vec![input("some-input.xs", "inputA")],
        restricted_input_fields: vec!["some-input.xs".to_owned()],
        string_literal_input_fields: vec!["some-input.xs".to_owned()],
        ..TestDirective::default()
    })];
    let enable_checks = TypeCheckingConfig {
        honor_access_modifiers_for_input_bindings: true,
        ..base_config()
    };
    let block = tcb_with_config(template, &directives, enable_checks);
    assert_contains(
        &block,
        r#"var _t1 = null! as i0.Dir; _t1["some-input.xs"] = (((this).foo)); "#,
    );
}

#[test]
fn config_access_modifiers_should_assign_restricted_properties_via_property_access() {
    let template = r#"<div dir [inputA]="foo"></div>"#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "Dir".to_owned(),
        selector: Some("[dir]".to_owned()),
        inputs: vec![input("fieldA", "inputA")],
        restricted_input_fields: vec!["fieldA".to_owned()],
        ..TestDirective::default()
    })];
    let enable_checks = TypeCheckingConfig {
        honor_access_modifiers_for_input_bindings: true,
        ..base_config()
    };
    let block = tcb_with_config(template, &directives, enable_checks);
    assert_contains(
        &block,
        "var _t1 = null! as i0.Dir; _t1.fieldA = (((this).foo)); ",
    );
}

#[test]
fn config_should_not_assert_type_for_dom_events_bound_on_void_elements_when_disabled() {
    let result = tcb_with_config(
        r#"<input (input)="handleInput($event.target.value)">"#,
        &[],
        TypeCheckingConfig {
            allow_dom_event_assertion: false,
            ..base_config()
        },
    );
    assert_not_contains(&result, "ɵassertType");
}

// ============================================================================
// config.allowSignalsInTwoWayBindings
// ============================================================================

#[test]
fn config_allow_signals_in_two_way_bindings_should_not_unwrap_signals() {
    let template = r#"<div twoWay [(input)]="value"></div>"#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "TwoWay".to_owned(),
        selector: Some("[twoWay]".to_owned()),
        inputs: vec![input("input", "input")],
        outputs: vec![output("inputChange", "inputChange")],
        ..TestDirective::default()
    })];
    let block = tcb_with_config(
        template,
        &directives,
        TypeCheckingConfig {
            allow_signals_in_two_way_bindings: false,
            ..base_config()
        },
    );
    assert_not_contains(&block, "ɵunwrapWritableSignal");
}

#[test]
fn config_allow_signals_in_two_way_bindings_should_not_unwrap_signals_in_generic_directives() {
    let template = r#"<div twoWay [(input)]="value"></div>"#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "TwoWay".to_owned(),
        selector: Some("[twoWay]".to_owned()),
        inputs: vec![input("input", "input")],
        outputs: vec![output("inputChange", "inputChange")],
        is_generic: true,
        ..TestDirective::default()
    })];
    let block = tcb_with_config(
        template,
        &directives,
        TypeCheckingConfig {
            allow_signals_in_two_way_bindings: false,
            ..base_config()
        },
    );
    assert_not_contains(&block, "ɵunwrapWritableSignal");
}

#[test]
fn should_use_any_type_for_type_constructors_with_bound_generic_params_when_use_inline_type_constructors_is_false()
 {
    let template = r"
    <div dir
      [inputA]='foo'
      [inputB]='bar'
      ></div>
    ";
    let declarations = [TestDeclaration::Directive(TestDirective {
        type_parameters: Some(vec![
            "T extends PrivateInterface".to_owned(),
            "U extends string".to_owned(),
        ]),
        requires_inline_type_ctor: true,
        name: "Dir".to_owned(),
        selector: Some("[dir]".to_owned()),
        inputs: vec![input("inputA", "inputA"), input("inputB", "inputB")],
        is_generic: true,
        ..TestDirective::default()
    })];

    let rendered_tcb = tcb_with_config(
        template,
        &declarations,
        TypeCheckingConfig {
            use_inline_type_constructors: false,
            ..default_config()
        },
    );

    assert_contains(&rendered_tcb, "var _t1 = null! as i0.Dir<any, any>;");
    assert_contains(&rendered_tcb, "_t1.inputA = (((this).foo));");
    assert_contains(&rendered_tcb, "_t1.inputB = (((this).bar));");
}

// ============================================================================
// host directives
// ============================================================================

#[test]
fn host_directives_should_generate_bindings_to_host_directive_inputs_outputs() {
    let template = r#"<div dir-a [hostInput]="1" (hostOutput)="handle($event)"></div>"#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "DirA".to_owned(),
        selector: Some("[dir-a]".to_owned()),
        host_directives: vec![TestHostDirective {
            directive: TestDirective {
                name: "HostDir".to_owned(),
                selector: Some(String::new()),
                inputs: vec![input("hostInput", "hostInput")],
                outputs: vec![output("hostOutput", "hostOutput")],
                is_standalone: true,
                ..TestDirective::default()
            },
            inputs: vec!["hostInput".to_owned()],
            outputs: vec!["hostOutput".to_owned()],
        }],
        ..TestDirective::default()
    })];
    let block = tcb(template, &directives);
    assert_contains(&block, "var _t1 = null! as i0.HostDir");
    assert_contains(&block, "_t1.hostInput = (1)");
    assert_contains(&block, r#"_t1["hostOutput"].subscribe"#);
}

#[test]
fn host_directives_should_generate_bindings_to_aliased_host_directive_inputs_outputs() {
    let template = r#"<div dir-a [inputAlias]="1" (outputAlias)="handle($event)"></div>"#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "DirA".to_owned(),
        selector: Some("[dir-a]".to_owned()),
        host_directives: vec![TestHostDirective {
            directive: TestDirective {
                name: "HostDir".to_owned(),
                selector: Some(String::new()),
                inputs: vec![input("hostInput", "hostInput")],
                outputs: vec![output("hostOutput", "hostOutput")],
                is_standalone: true,
                ..TestDirective::default()
            },
            inputs: vec!["hostInput: inputAlias".to_owned()],
            outputs: vec!["hostOutput: outputAlias".to_owned()],
        }],
        ..TestDirective::default()
    })];
    let block = tcb(template, &directives);
    assert_contains(&block, "var _t1 = null! as i0.HostDir");
    assert_contains(&block, "_t1.hostInput = (1)");
    assert_contains(&block, r#"_t1["hostOutput"].subscribe"#);
}

#[test]
fn host_directives_should_generate_bindings_to_an_input_from_a_multi_level_host_directive() {
    let template = r#"<div dir-a [multiLevelHostInput]="1"></div>"#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "DirA".to_owned(),
        selector: Some("[dir-a]".to_owned()),
        host_directives: vec![TestHostDirective {
            directive: TestDirective {
                name: "HostDir".to_owned(),
                selector: Some(String::new()),
                is_standalone: true,
                host_directives: vec![TestHostDirective {
                    directive: TestDirective {
                        name: "MultiLevelHostDir".to_owned(),
                        selector: Some(String::new()),
                        is_standalone: true,
                        inputs: vec![input("multiLevelHostInput", "multiLevelHostInput")],
                        ..TestDirective::default()
                    },
                    inputs: vec!["multiLevelHostInput".to_owned()],
                    outputs: Vec::new(),
                }],
                ..TestDirective::default()
            },
            inputs: Vec::new(),
            outputs: Vec::new(),
        }],
        ..TestDirective::default()
    })];
    let block = tcb(template, &directives);
    assert_contains(&block, "var _t1 = null! as i0.MultiLevelHostDir;");
    assert_contains(&block, "_t1.multiLevelHostInput = (1)");
}

#[test]
fn host_directives_should_generate_references_to_host_directives() {
    let template = r#"<div dir-a #a="hostA" #b="hostB">{{a.propA}} {{b.propB}}</div>"#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "DirA".to_owned(),
        selector: Some("[dir-a]".to_owned()),
        host_directives: vec![
            TestHostDirective {
                directive: TestDirective {
                    name: "HostA".to_owned(),
                    selector: Some(String::new()),
                    is_standalone: true,
                    export_as: Some(vec!["hostA".to_owned()]),
                    ..TestDirective::default()
                },
                inputs: Vec::new(),
                outputs: Vec::new(),
            },
            TestHostDirective {
                directive: TestDirective {
                    name: "HostB".to_owned(),
                    selector: Some(String::new()),
                    is_standalone: true,
                    export_as: Some(vec!["hostB".to_owned()]),
                    ..TestDirective::default()
                },
                inputs: Vec::new(),
                outputs: Vec::new(),
            },
        ],
        ..TestDirective::default()
    })];
    let block = tcb(template, &directives);
    assert_contains(&block, "var _t2 = null! as i0.HostA;");
    assert_contains(&block, "var _t4 = null! as i0.HostB;");
    assert_contains(&block, "(((_t1).propA)) + (((_t3).propB))");
}

#[test]
fn host_directives_should_generate_bindings_to_the_same_input_both_from_host_and_host_input() {
    let template = r#"<div dir-a [input]="1"></div>"#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "DirA".to_owned(),
        selector: Some("[dir-a]".to_owned()),
        inputs: vec![input("input", "input")],
        host_directives: vec![TestHostDirective {
            directive: TestDirective {
                name: "HostDir".to_owned(),
                selector: Some(String::new()),
                inputs: vec![input("input", "input")],
                is_standalone: true,
                ..TestDirective::default()
            },
            inputs: vec!["input".to_owned()],
            outputs: Vec::new(),
        }],
        ..TestDirective::default()
    })];
    let block = tcb(template, &directives);
    assert_contains(&block, "var _t1 = null! as i0.HostDir");
    assert_contains(&block, "var _t2 = null! as i0.DirA;");
    assert_contains(&block, "_t1.input = (1)");
    assert_contains(&block, "_t2.input = (1)");
}

#[test]
fn host_directives_should_not_generate_bindings_to_unexposed_inputs_outputs() {
    let template = r#"<div dir-a [hostInput]="1" (hostOutput)="handle($event)"></div>"#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "DirA".to_owned(),
        selector: Some("[dir-a]".to_owned()),
        host_directives: vec![TestHostDirective {
            directive: TestDirective {
                name: "HostDir".to_owned(),
                selector: Some(String::new()),
                inputs: vec![input("hostInput", "hostInput")],
                outputs: vec![output("hostOutput", "hostOutput")],
                is_standalone: true,
                ..TestDirective::default()
            },
            inputs: Vec::new(),
            outputs: Vec::new(),
        }],
        ..TestDirective::default()
    })];
    let block = tcb(template, &directives);
    assert_not_contains(&block, "var _t1 = null! i0.HostDir");
    assert_not_contains(&block, "_t1.hostInput = (1)");
    assert_not_contains(&block, r#"_t1["hostOutput"].subscribe"#);
    assert_contains(&block, r#"_t1.addEventListener("hostOutput""#);
}

#[test]
fn host_directives_should_generate_bindings_to_aliased_host_directive_inputs_outputs_on_a_host_with_its_own_aliases()
 {
    let template = r#"<div dir-a [inputAlias]="1" (outputAlias)="handle($event)"></div>"#;
    let directives = [TestDeclaration::Directive(TestDirective {
        name: "DirA".to_owned(),
        selector: Some("[dir-a]".to_owned()),
        host_directives: vec![TestHostDirective {
            directive: TestDirective {
                name: "HostDir".to_owned(),
                selector: Some(String::new()),
                inputs: vec![input("hostInput", "hostInputAlias")],
                outputs: vec![output("hostOutput", "hostOutputAlias")],
                is_standalone: true,
                ..TestDirective::default()
            },
            inputs: vec!["hostInputAlias: inputAlias".to_owned()],
            outputs: vec!["hostOutputAlias: outputAlias".to_owned()],
        }],
        ..TestDirective::default()
    })];
    let block = tcb(template, &directives);
    assert_contains(&block, "var _t1 = null! as i0.HostDir");
    assert_contains(&block, "_t1.hostInput = (1)");
    assert_contains(&block, r#"_t1["hostOutput"].subscribe"#);
}

// ============================================================================
// deferred blocks
// ============================================================================

#[test]
fn deferred_blocks_should_generate_bindings_inside_deferred_blocks() {
    let template = r"
        @defer {
          {{main()}}
        } @placeholder {
          {{placeholder()}}
        } @loading {
          {{loading()}}
        } @error {
          {{error()}}
        }
      ";

    assert_contains(
        &tcb(template, &[]),
        r#""" + ((this).main()); "" + ((this).placeholder()); "" + ((this).loading()); "" + ((this).error());"#,
    );
}

#[test]
fn deferred_blocks_should_generate_when_trigger() {
    let template = r"
        @defer (when shouldShow() && isVisible) {
          {{main()}}
        }
      ";

    assert_contains(
        &tcb(template, &[]),
        "if (((this).shouldShow()) && (((this).isVisible))) {}",
    );
}

#[test]
fn deferred_blocks_should_generate_prefetch_when_trigger() {
    let template = r"
        @defer (prefetch when shouldShow() && isVisible) {
          {{main()}}
        }
      ";

    assert_contains(
        &tcb(template, &[]),
        "if (((this).shouldShow()) && (((this).isVisible))) {}",
    );
}

#[test]
fn deferred_blocks_should_generate_hydrate_when_trigger() {
    let template = r"
        @defer (hydrate when shouldShow() && isVisible) {
          {{main()}}
        }
      ";

    assert_contains(
        &tcb(template, &[]),
        "if (((this).shouldShow()) && (((this).isVisible))) {}",
    );
}

#[test]
fn deferred_blocks_should_generate_options_for_viewport_trigger() {
    let template = r"
        @defer (on viewport({rootMargin: '123px', scrollMargin: '456px'})) {
          {{main()}}
        } @placeholder {
          <div>{{placeholder()}}</div>
        }
      ";

    assert_contains(
        &tcb(template, &[]),
        r#"new IntersectionObserver(null!, ({ "rootMargin": "123px", "scrollMargin": "456px" })); "" + ((this).main()); "" + ((this).placeholder());"#,
    );
}

// ============================================================================
// conditional blocks (@if / @switch)
// ============================================================================

#[test]
fn conditional_blocks_should_generate_an_if_block() {
    let template = r"
        @if (expr === 0) {
          {{main()}}
        } @else if (expr1 === 1) {
          {{one()}}
        } @else if (expr2 === 2) {
          {{two()}}
        } @else {
          {{other()}}
        }
      ";

    assert_contains(
        &tcb(template, &[]),
        r#"if ((((this).expr)) === (0)) { "" + ((this).main()); } else if ((((this).expr1)) === (1)) { "" + ((this).one()); } else if ((((this).expr2)) === (2)) { "" + ((this).two()); } else { "" + ((this).other()); }"#,
    );
}

#[test]
fn conditional_blocks_should_generate_a_guard_expression_for_listener_inside_conditional() {
    let template = r#"
        @if (expr === 0) {
          <button (click)="zero()"></button>
        } @else if (expr === 1) {
          <button (click)="one()"></button>
        } @else if (expr === 2) {
          <button (click)="two()"></button>
        } @else {
          <button (click)="otherwise()"></button>
        }
      "#;

    let result = tcb(template, &[]);
    assert_contains(&result, "if ((((this).expr)) === (0)) { (this).zero(); }");
    assert_contains(
        &result,
        "if ((!((((this).expr)) === (0))) && ((((this).expr)) === (1))) { (this).one(); }",
    );
    assert_contains(
        &result,
        "if (((!((((this).expr)) === (0))) && (!((((this).expr)) === (1)))) && ((((this).expr)) === (2))) { (this).two(); }",
    );
    assert_contains(
        &result,
        "if (((!((((this).expr)) === (0))) && (!((((this).expr)) === (1)))) && (!((((this).expr)) === (2)))) { (this).otherwise(); }",
    );
}

#[test]
fn conditional_blocks_should_generate_an_if_block_with_an_as_expression() {
    let template = r"@if (expr === 1; as alias) {
        {{alias}}
      }";

    assert_contains(
        &tcb(template, &[]),
        r#"var _t1 = ((((this).expr)) === (1)); if (((((this).expr)) === (1)) && _t1) { "" + (_t1); }; } }"#,
    );
}

#[test]
fn conditional_blocks_should_generate_an_else_if_block_with_an_as_expression() {
    let template = r"@if (expr === 1) {
        {{expr}}
      } @else if (expr === 2; as alias) {
        {{alias}}
      }";

    assert_contains(
        &tcb(template, &[]),
        r#"var _t1 = ((((this).expr)) === (2)); if ((((this).expr)) === (1)) { "" + (((this).expr)); } else if (((((this).expr)) === (2)) && _t1) { "" + (_t1); }"#,
    );
}

#[test]
fn conditional_blocks_should_generate_block_where_if_and_else_if_have_the_same_alias_name() {
    let template = r"@if (expr === 1; as alias) {
        {{alias}}
      } @else if (expr === 2; as alias) {
        {{alias}}
      }";

    assert_contains(
        &tcb(template, &[]),
        r#"var _t1 = ((((this).expr)) === (1)); var _t2 = ((((this).expr)) === (2)); if (((((this).expr)) === (1)) && _t1) { "" + (_t1); } else if (((((this).expr)) === (2)) && _t2) { "" + (_t2); }"#,
    );
}

#[test]
fn conditional_blocks_should_not_generate_body_of_if_blocks_when_check_control_flow_bodies_is_disabled()
 {
    let template = r"
          @if (expr === 0) {
            {{main()}}
          } @else if (expr1 === 1) {
            {{one()}}
          } @else if (expr2 === 2) {
            {{two()}}
          } @else {
            {{other()}}
          }
        ";

    assert_contains(
        &tcb_with_config(
            template,
            &[],
            TypeCheckingConfig {
                check_control_flow_bodies: false,
                ..default_config()
            },
        ),
        "if ((((this).expr)) === (0)) { } else if ((((this).expr1)) === (1)) { } else if ((((this).expr2)) === (2)) { } else { }",
    );
}

#[test]
fn conditional_blocks_should_generate_a_switch_block() {
    let template = r"
        @switch (expr) {
          @case (1) {
            {{one()}}
          }
          @case (2) {
            {{two()}}
          }
          @default {
            {{default()}}
          }
        }
      ";

    assert_contains(
        &tcb(template, &[]),
        r#"switch (((this).expr)) { case 1: "" + ((this).one()); break; case 2: "" + ((this).two()); break; default: "" + ((this).default()); break; }"#,
    );
}

#[test]
fn conditional_blocks_should_generate_a_switch_block_with_a_fallthrough_for_consecutive_cases() {
    let template = r"
        @switch (expr) {
          @case ('one')
          @case ('two') {
            {{oneOrTwo()}}
          }
          @case ('three') {
            {{three()}}
          }
        }
      ";

    assert_contains(
        &tcb(template, &[]),
        r#"switch (((this).expr)) { case "one": case "two": "" + ((this).oneOrTwo()); break; case "three": "" + ((this).three()); break; }"#,
    );
}

#[test]
fn conditional_blocks_should_generate_a_switch_block_with_a_fallthrough_to_default_case() {
    let template = r"
        @switch (expr) {
          @case (1)
          @case (2) {
            {{oneOrTwo()}}
          }
          @case (3)
          @default {
            {{default()}}
          }
        }
      ";

    assert_contains(
        &tcb(template, &[]),
        r#"switch (((this).expr)) { case 1: case 2: "" + ((this).oneOrTwo()); break; case 3: default: "" + ((this).default()); break; }"#,
    );
}

#[test]
fn conditional_blocks_should_generate_a_switch_block_that_only_has_a_default_case() {
    let template = r"
        @switch (expr) {
          @default {
            {{default()}}
          }
        }
      ";

    assert_contains(
        &tcb(template, &[]),
        r#"switch (((this).expr)) { default: "" + ((this).default()); break; }"#,
    );
}

#[test]
fn conditional_blocks_should_generate_a_guard_expression_for_a_listener_inside_a_switch_case() {
    let template = r#"
        @switch (expr) {
          @case (1) {
            <button (click)="one()"></button>
          }
          @case (2) {
            <button (click)="two()"></button>
          }
          @default {
            <button (click)="default()"></button>
          }
        }
      "#;

    let result = tcb(template, &[]);
    assert_contains(&result, "if (((this).expr) === 1) { (this).one(); }");
    assert_contains(&result, "if (((this).expr) === 2) { (this).two(); }");
    assert_contains(
        &result,
        "if ((((this).expr) !== 1) && (((this).expr) !== 2)) { (this).default(); }",
    );
}

#[test]
fn conditional_blocks_should_generate_a_switch_block_inside_a_template() {
    let template = r#"
        <ng-template let-expr="exp">
          @switch (expr()) {
            @case ('one') {
              {{one()}}
            }
            @case ('two') {
              {{two()}}
            }
            @default {
              {{default()}}
            }
          }
        </ng-template>
      "#;

    assert_contains(
        &tcb(template, &[]),
        r#"var _t1 = null! as any; { var _t2 = (_t1.exp); switch (_t2()) { case "one": "" + ((this).one()); break; case "two": "" + ((this).two()); break; default: "" + ((this).default()); break; }; }"#,
    );
}

#[test]
fn conditional_blocks_should_handle_an_empty_switch_block() {
    assert_contains(
        &tcb("@switch (expr) {}", &[]),
        "if (true) { switch (((this).expr)) { }; }",
    );
}

#[test]
fn conditional_blocks_should_not_generate_body_of_switch_block_if_check_control_flow_bodies_is_disabled()
 {
    let template = r"
          @switch (expr) {
            @case (1) {
              {{one()}}
            }
            @case (2) {
              {{two()}}
            }
            @default {
              {{default()}}
            }
          }
        ";

    assert_contains(
        &tcb_with_config(
            template,
            &[],
            TypeCheckingConfig {
                check_control_flow_bodies: false,
                ..default_config()
            },
        ),
        "switch (((this).expr)) { case 1: break; case 2: break; default: break; }",
    );
}

#[test]
fn conditional_blocks_should_generate_a_switch_block_with_exhaustiveness_checking() {
    let template = r"
        @switch (expr) {
          @case (1) {
            {{one()}}
          }
          @case (2) {
            {{two()}}
          }
          @default never;
        }
      ";

    assert_contains(
        &tcb(template, &[]),
        r#"switch (((this).expr)) { case 1: "" + ((this).one()); break; case 2: "" + ((this).two()); break; default: const tcbExhaustive_t1: never = ((this).expr);"#,
    );
}

#[test]
fn conditional_blocks_should_generate_a_switch_block_with_exhaustiveness_checking_with_param() {
    let template = r"
        @switch (expr) {
          @case (1) {
            {{one()}}
          }
          @case (2) {
            {{two()}}
          }
          @default never(expr.prop);
        }
      ";

    assert_contains(
        &tcb(template, &[]),
        r#"switch (((this).expr)) { case 1: "" + ((this).one()); break; case 2: "" + ((this).two()); break; default: const tcbExhaustive_t1: never = ((((this).expr)).prop);"#,
    );
}

#[test]
fn conditional_blocks_should_not_generate_exhaustiveness_checking_when_there_is_a_consecutive_default_case()
 {
    let template = r"
        @switch (expr) {
          @case (1) {
            {{one()}}
          }
          @case (2)
          @default {
            {{default()}}
          }
        }
      ";

    assert_contains(
        &tcb(template, &[]),
        r#"switch (((this).expr)) { case 1: "" + ((this).one()); break; case 2: default: "" + ((this).default()); break; }"#,
    );
}

#[test]
fn conditional_blocks_should_generate_the_right_tcb_if_default_is_not_the_last_case() {
    let template = r"
        @switch (expr) {
          @case (1) {
            {{one()}}
          }
          @default
          @case (3) {
            {{default()}}
          }
          @case (2) {
            {{two()}}
          }
        }
      ";

    assert_contains(
        &tcb(template, &[]),
        r#"switch (((this).expr)) { case 1: "" + ((this).one()); break; default: case 3: "" + ((this).default()); break; case 2: "" + ((this).two()); break; }"#,
    );
}

// ============================================================================
// for loop blocks
// ============================================================================

#[test]
fn for_loop_blocks_should_generate_a_for_block() {
    let template = r"
        @for (item of items; track item) {
          {{main(item)}}
        } @empty {
          {{empty()}}
        }
      ";

    let result = tcb(template, &[]);
    assert_contains(&result, "for (const _t1 of (((this).items))!) {");
    assert_contains(&result, r#""" + ((this).main(_t1))"#);
    assert_contains(&result, r#""" + ((this).empty())"#);
}

#[test]
fn for_loop_blocks_should_generate_a_for_block_with_implicit_variables() {
    let template = r"
        @for (item of items; track item) {
          {{$index}} {{$first}} {{$last}} {{$even}} {{$odd}} {{$count}}
        }
      ";

    let result = tcb(template, &[]);
    assert_contains(&result, "for (const _t1 of (((this).items))!) {");
    assert_contains(&result, "var _t2 = null! as number;");
    assert_contains(&result, "var _t3 = null! as boolean;");
    assert_contains(&result, "var _t4 = null! as boolean;");
    assert_contains(&result, "var _t5 = null! as boolean;");
    assert_contains(&result, "var _t6 = null! as boolean;");
    assert_contains(&result, "var _t7 = null! as number;");
    assert_contains(
        &result,
        r#""" + (_t2) + (_t3) + (_t4) + (_t5) + (_t6) + (_t7)"#,
    );
}

#[test]
fn for_loop_blocks_should_generate_a_for_block_with_aliased_variables() {
    let template = r"
        @for (item of items; track item; let i = $index, f = $first, l = $last, e = $even, o = $odd, c = $count) {
          {{i}} {{f}} {{l}} {{e}} {{o}} {{c}}
        }
      ";

    let result = tcb(template, &[]);
    assert_contains(&result, "for (const _t1 of (((this).items))!) {");
    assert_contains(&result, "var _t2 = null! as number;");
    assert_contains(&result, "var _t3 = null! as boolean;");
    assert_contains(&result, "var _t4 = null! as boolean;");
    assert_contains(&result, "var _t5 = null! as boolean;");
    assert_contains(&result, "var _t6 = null! as boolean;");
    assert_contains(&result, "var _t7 = null! as number;");
    assert_contains(
        &result,
        r#""" + (_t2) + (_t3) + (_t4) + (_t5) + (_t6) + (_t7)"#,
    );
}

#[test]
fn for_loop_blocks_should_read_both_implicit_variables_and_their_alias_at_the_same_time() {
    let template = r"
        @for (item of items; track item; let i = $index) { {{$index}} {{i}} }
      ";

    let result = tcb(template, &[]);
    assert_contains(&result, "for (const _t1 of (((this).items))!) {");
    assert_contains(&result, "var _t2 = null! as number;");
    assert_contains(&result, "var _t3 = null! as number;");
    assert_contains(&result, r#""" + (_t2) + (_t3)"#);
}

#[test]
fn for_loop_blocks_should_read_variable_from_a_parent_for_loop() {
    let template = r"
        @for (item of items; track item; let indexAlias = $index) {
          {{item}} {{indexAlias}}

          @for (inner of item.items; track inner) {
            {{item}} {{indexAlias}} {{inner}} {{$index}}
          }
        }
      ";

    let result = tcb(template, &[]);
    assert_contains(
        &result,
        "for (const _t1 of (((this).items))!) { var _t2 = null! as number;",
    );
    assert_contains(&result, r#""" + (_t1) + (_t2)"#);
    assert_contains(
        &result,
        "for (const _t3 of (((_t1).items))!) { var _t4 = null! as number;",
    );
    assert_contains(&result, r#""" + (_t1) + ((_t2)) + (_t3) + (_t4)"#);
}

#[test]
fn for_loop_blocks_should_generate_the_tracking_expression_of_a_for_loop() {
    let result = tcb(
        "@for (item of items; track trackingFn($index, item, prop)) {}",
        &[],
    );
    assert_contains(
        &result,
        "for (const _t1 of (((this).items))!) { var _t2 = null! as number;",
    );
    assert_contains(&result, "(this).trackingFn(_t2, _t1, ((this).prop));");
}

#[test]
fn for_loop_blocks_should_not_generate_body_when_check_control_flow_bodies_is_disabled() {
    let template = r"
            @for (item of items; track item) {
              {{main(item)}}
            } @empty {
              {{empty()}}
            }
          ";

    let result = tcb_with_config(
        template,
        &[],
        TypeCheckingConfig {
            check_control_flow_bodies: false,
            ..default_config()
        },
    );
    assert_contains(&result, "for (const _t1 of (((this).items))!) {");
    assert_not_contains(&result, ".main");
    assert_not_contains(&result, ".empty");
}

#[test]
fn for_loop_blocks_should_wrap_compound_expressions_in_parentheses_before_appending_non_null_assertion()
 {
    let template = r"
        @for (item of items && items.slice(0, 10); track item) {
          {{item}}
        }
      ";

    let result = tcb(template, &[]);
    assert_contains(
        &result,
        "for (const _t1 of ((((this).items)) && ((((this).items)).slice(0, 10)))!) {",
    );
}

// ============================================================================
// let declarations
// ============================================================================

#[test]
fn let_declarations_should_generate_let_declarations_as_constants() {
    let result = tcb(
        r"
        @let one = 1;
        @let two = 2;
        @let sum = one + two;
        {{sum}}
      ",
        &[],
    );

    assert_contains(&result, "const _t1 = (1);");
    assert_contains(&result, "const _t2 = (2);");
    assert_contains(&result, "const _t3 = ((_t1) + (_t2));");
    assert_contains(&result, r#""" + (_t3);"#);
}

#[test]
fn let_declarations_should_rewrite_references_to_let_declarations_inside_event_listeners() {
    let result = tcb(
        r#"
        @let value = 1;
        <button (click)="doStuff(value)"></button>
      "#,
        &[],
    );

    assert_contains(&result, "const _t1 = (1);");
    assert_contains(&result, r#"var _t2 = document.createElement("button");"#);
    assert_contains(
        &result,
        r#"_t2.addEventListener("click", ($event): any => { (this).doStuff(_t1); });"#,
    );
}

#[test]
fn let_declarations_should_rewrite_writes_to_let_declarations_with_update_operators() {
    let result = tcb(
        r#"
        @let value = 1;
        <button (click)="value++"></button>
      "#,
        &[],
    );

    assert_contains(&result, "const _t1 = (1);");
    assert_contains(&result, "(_t1++)");
}

// ============================================================================
// arrow functions
// ============================================================================

#[test]
fn arrow_functions_should_generate_an_arrow_function_that_uses_only_local_parameters() {
    let template = r#"<button (click)="withCallback((a, b) => a + b)"></button>"#;
    assert_contains(
        &tcb(template, &[]),
        "(this).withCallback((a, b) => (a) + (b));",
    );
}

#[test]
fn arrow_functions_should_generate_an_arrow_function_that_references_class_members() {
    let template =
        r#"<button (click)="withCallback((a) => componentFn(a + componentProp))"></button>"#;
    assert_contains(
        &tcb(template, &[]),
        "(this).withCallback(a => (this).componentFn((a) + (((this).componentProp))));",
    );
}

#[test]
fn arrow_functions_should_generate_an_arrow_function_that_accesses_higher_level_parameters() {
    assert_contains(
        &tcb("{{() => () => (a) => () => () => a + 1}}", &[]),
        "(() => () => a => () => () => (a) + (1)",
    );
}

#[test]
fn arrow_functions_should_access_class_member_with_same_name_as_parameter_through_this() {
    let template = r#"<button (click)="withCallback((a) => a + this.a)"></button>"#;
    assert_contains(
        &tcb(template, &[]),
        "(this).withCallback(a => (a) + (((this).a)));",
    );
}

#[test]
fn arrow_functions_should_access_class_member_with_same_name_as_higher_level_parameter_through_this()
 {
    let template = r#"<button (click)="withCallback(a => b => () => a + b + this.a + this.b + someOtherProp)"></button>"#;
    assert_contains(
        &tcb(template, &[]),
        "(this).withCallback(a => b => () => ((((a) + (b)) + (((this).a))) + (((this).b))) + (((this).someOtherProp)));",
    );
}

#[test]
fn arrow_functions_should_generate_an_arrow_function_that_references_local_symbols() {
    let template = r#"
        @let one = 1;
        <input #someInput/>
        <button (click)="withCallback(() => one + someInput.value)"></button>
      "#;

    let result = tcb(template, &[]);
    assert_contains(&result, "const _t1 = (1);");
    assert_contains(&result, "var _t3 = _t4;");
    assert_contains(&result, r#"var _t4 = document.createElement("input");"#);
    assert_contains(&result, "(this).withCallback(() => (_t1) + (((_t3).value)));");
}

#[test]
fn arrow_functions_should_add_span_info_to_arrow_function_parameters() {
    let result = tcb_full(
        "{{(a, b) => a + b}}",
        &[],
        None,
        Some(TestOptions { emit_spans: true }),
        None,
        &[],
    );
    assert_contains(&result, "((a /*3,4*/, b /*6,7*/) =>");
}

// ============================================================================
// signal forms
// ============================================================================

fn field_mock() -> TestDeclaration {
    TestDeclaration::Directive(TestDirective {
        name: "FormField".to_owned(),
        selector: Some("[formField]".to_owned()),
        has_ng_field_directive: true,
        inputs: vec![input("field", "formField")],
        ..TestDirective::default()
    })
}

fn signal_input(name: &str) -> (String, TestInputSpec) {
    (
        name.to_owned(),
        TestInputSpec::Full(TestInput {
            class_property_name: name.to_owned(),
            binding_property_name: name.to_owned(),
            required: false,
            is_signal: true,
            transform_type: None,
        }),
    )
}

#[test]
fn signal_forms_should_generate_a_string_field_for_an_input_without_a_type() {
    let block = tcb(r#"<input [formField]="f"/>"#, &[field_mock()]);
    assert_contains(
        &block,
        "var _t1 = null! as { (): string; set: (v: string) => void; } | { (): number | null; set: (v: number | null) => void; };",
    );
    assert_contains(&block, "_t1 = ((this).f)().value;");
    assert_contains(&block, "var _t2 = null! as i0.FormField;");
    assert_contains(&block, "_t2.field = (((this).f));");
}

#[test]
fn signal_forms_should_generate_all_possible_type_for_input_with_a_dynamic_type() {
    let block = tcb(r#"<input [type]="expr" [formField]="f"/>"#, &[field_mock()]);
    assert_contains(
        &block,
        "var _t1 = null! as string | number | boolean | Date | null;",
    );
    assert_contains(&block, "_t1 = ((this).f)().value();");
    assert_contains(&block, "var _t2 = null! as i0.FormField;");
    assert_contains(&block, "_t2.field = (((this).f));");
}

#[test]
fn signal_forms_should_generate_all_possible_type_for_input_with_a_dynamic_attribute_type_binding()
{
    let block = tcb(
        r#"<input [attr.type]="expr" [formField]="f"/>"#,
        &[field_mock()],
    );
    assert_contains(
        &block,
        "var _t1 = null! as string | number | boolean | Date | null;",
    );
    assert_contains(&block, "_t1 = ((this).f)().value();");
    assert_contains(&block, "var _t2 = null! as i0.FormField;");
    assert_contains(&block, "_t2.field = (((this).f));");
}

fn check_signal_form_input_type(input_type: &str, expected_type: &str) {
    let template = format!(r#"<input type="{input_type}" [formField]="f"/>"#);
    let block = tcb(&template, &[field_mock()]);
    assert_contains(&block, &format!("var _t1 = null! as {expected_type};"));
    assert_contains(&block, "_t1 = ((this).f)().value();");
    assert_contains(&block, "var _t2 = null! as i0.FormField;");
    assert_contains(&block, "_t2.field = (((this).f));");
}

#[test]
fn signal_forms_should_generate_string_field_for_radio_input() {
    check_signal_form_input_type("radio", "string");
}

#[test]
fn signal_forms_should_generate_boolean_field_for_checkbox_input() {
    check_signal_form_input_type("checkbox", "boolean");
}

#[test]
fn signal_forms_should_generate_number_field_for_number_input() {
    check_signal_form_input_type("number", "string | number | null");
}

#[test]
fn signal_forms_should_generate_number_field_for_range_input() {
    check_signal_form_input_type("range", "string | number | null");
}

#[test]
fn signal_forms_should_generate_number_field_for_datetime_local_input() {
    check_signal_form_input_type("datetime-local", "string | number | null");
}

#[test]
fn signal_forms_should_generate_date_field_for_date_input() {
    check_signal_form_input_type("date", "string | number | Date | null");
}

#[test]
fn signal_forms_should_generate_date_field_for_month_input() {
    check_signal_form_input_type("month", "string | number | Date | null");
}

#[test]
fn signal_forms_should_generate_date_field_for_time_input() {
    check_signal_form_input_type("time", "string | number | Date | null");
}

#[test]
fn signal_forms_should_generate_date_field_for_week_input() {
    check_signal_form_input_type("week", "string | number | Date | null");
}

#[test]
fn signal_forms_should_generate_string_field_for_unknown_input() {
    check_signal_form_input_type("unknown", "string");
}

#[test]
fn signal_forms_should_generate_structural_union_for_an_input_with_text_type() {
    let block = tcb(r#"<input type="text" [formField]="f"/>"#, &[field_mock()]);
    assert_contains(
        &block,
        "var _t1 = null! as { (): string; set: (v: string) => void; } | { (): number | null; set: (v: number | null) => void; };",
    );
    assert_contains(&block, "_t1 = ((this).f)().value;");
    assert_contains(&block, "var _t2 = null! as i0.FormField;");
    assert_contains(&block, "_t2.field = (((this).f));");
}

#[test]
fn signal_forms_should_generate_expressions_to_check_field_and_value_bindings_of_a_radio_input() {
    let block = tcb(
        r#"<input type="radio" [formField]="f" [value]="expr"/>"#,
        &[field_mock()],
    );
    assert_contains(&block, "var _t1 = null! as string;");
    assert_contains(&block, "_t1 = ((this).f)().value();");
    assert_contains(&block, "var _t2 = null! as string;");
    assert_contains(&block, "_t2 = ((this).expr);");
    assert_contains(&block, "var _t3 = null! as i0.FormField;");
    assert_contains(&block, "_t3.field = (((this).f));");
}

#[test]
fn signal_forms_should_generate_a_string_field_for_a_textarea() {
    let block = tcb(r#"<textarea [formField]="f"></textarea>"#, &[field_mock()]);
    assert_contains(&block, "var _t1 = null! as string;");
    assert_contains(&block, "_t1 = ((this).f)().value();");
    assert_contains(&block, "var _t2 = null! as i0.FormField;");
    assert_contains(&block, "_t2.field = (((this).f));");
}

#[test]
fn signal_forms_should_generate_a_string_field_for_a_select() {
    let block = tcb(r#"<select [formField]="f"></select>"#, &[field_mock()]);
    assert_contains(&block, "var _t1 = null! as (() => string) | (() => number | null);");
    assert_contains(&block, "_t1 = ((this).f)().value;");
    assert_contains(&block, "var _t2 = null! as i0.FormField;");
    assert_contains(&block, "_t2.field = (((this).f));");
}

#[test]
fn signal_forms_should_generate_a_custom_value_control() {
    let block = tcb(
        r#"<custom-control [formField]="f"/>"#,
        &[
            field_mock(),
            TestDeclaration::Directive(TestDirective {
                name: "CustomControl".to_owned(),
                selector: Some("custom-control".to_owned()),
                inputs: vec![signal_input("value")],
                outputs: vec![output("valueChange", "valueChange")],
                ..TestDirective::default()
            }),
        ],
    );

    assert_contains(&block, "var _t1 = null! as i0.CustomControl;");
    assert_contains(
        &block,
        "_t1.value[i1.ɵINPUT_SIGNAL_BRAND_WRITE_TYPE] = i1.ɵunwrapWritableSignal((((((this).f)()).value)));",
    );
    assert_contains(&block, "var _t2 = null! as i0.FormField;");
    assert_contains(&block, "_t2.field = (((this).f));");
}

#[test]
fn signal_forms_should_generate_a_custom_checkbox_control() {
    let block = tcb(
        r#"<custom-control [formField]="f"/>"#,
        &[
            field_mock(),
            TestDeclaration::Directive(TestDirective {
                name: "CustomControl".to_owned(),
                selector: Some("custom-control".to_owned()),
                inputs: vec![signal_input("checked")],
                outputs: vec![output("checkedChange", "checkedChange")],
                ..TestDirective::default()
            }),
        ],
    );

    assert_contains(&block, "var _t1 = null! as i0.CustomControl;");
    assert_contains(
        &block,
        "_t1.checked[i1.ɵINPUT_SIGNAL_BRAND_WRITE_TYPE] = i1.ɵunwrapWritableSignal((((((this).f)()).value)));",
    );
    assert_contains(&block, "var _t2 = null! as i0.FormField;");
    assert_contains(&block, "_t2.field = (((this).f));");
}

#[test]
fn signal_forms_should_add_implicit_bindings_to_other_field_related_inputs_on_a_custom_control() {
    let block = tcb(
        r#"<custom-control [formField]="f"/>"#,
        &[
            field_mock(),
            TestDeclaration::Directive(TestDirective {
                name: "CustomControl".to_owned(),
                selector: Some("custom-control".to_owned()),
                inputs: vec![
                    signal_input("value"),
                    signal_input("required"),
                    signal_input("disabled"),
                    signal_input("name"),
                ],
                outputs: vec![output("valueChange", "valueChange")],
                ..TestDirective::default()
            }),
        ],
    );

    assert_contains(&block, "var _t1 = null! as i0.CustomControl;");
    assert_contains(
        &block,
        "_t1.value[i1.ɵINPUT_SIGNAL_BRAND_WRITE_TYPE] = i1.ɵunwrapWritableSignal((((((this).f)()).value)));",
    );
    assert_contains(
        &block,
        "_t1.required[i1.ɵINPUT_SIGNAL_BRAND_WRITE_TYPE] = ((((this).f)()).required());",
    );
    assert_contains(
        &block,
        "_t1.disabled[i1.ɵINPUT_SIGNAL_BRAND_WRITE_TYPE] = ((((this).f)()).disabled());",
    );
    assert_contains(
        &block,
        "_t1.name[i1.ɵINPUT_SIGNAL_BRAND_WRITE_TYPE] = ((((this).f)()).name());",
    );
    assert_contains(&block, "var _t2 = null! as i0.FormField;");
    assert_contains(&block, "_t2.field = (((this).f));");
}

#[test]
fn signal_forms_should_produce_safe_reads_for_fields_that_are_optional() {
    let block = tcb(
        r#"<custom-control [formField]="f"/>"#,
        &[
            field_mock(),
            TestDeclaration::Directive(TestDirective {
                name: "CustomControl".to_owned(),
                selector: Some("custom-control".to_owned()),
                inputs: vec![signal_input("value"), signal_input("max")],
                outputs: vec![output("valueChange", "valueChange")],
                ..TestDirective::default()
            }),
        ],
    );

    assert_contains(&block, "var _t1 = null! as i0.CustomControl;");
    assert_contains(
        &block,
        "_t1.value[i1.ɵINPUT_SIGNAL_BRAND_WRITE_TYPE] = i1.ɵunwrapWritableSignal((((((this).f)()).value)));",
    );
    assert_contains(
        &block,
        "_t1.max[i1.ɵINPUT_SIGNAL_BRAND_WRITE_TYPE] = ((((((this).f)()).max))?.());",
    );
    assert_contains(&block, "var _t2 = null! as i0.FormField;");
    assert_contains(&block, "_t2.field = (((this).f));");
}
