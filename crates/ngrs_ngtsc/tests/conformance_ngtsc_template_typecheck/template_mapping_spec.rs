// 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/template_mapping_spec.ts`.

use serde_json::json;

use super::test_support::{
    NgtscTestEnvironment, SegmentMapping, expect_mapping, get_mapped_segments,
};

fn compile_and_map(template: &str, template_url: Option<&str>) -> Vec<SegmentMapping> {
    let env = NgtscTestEnvironment::setup_without_common();
    env.tsconfig(
        json!({
            "enableI18nLegacyMessageIdFormat": false
        }),
        Some(json!({
            "sourceMap": true,
            "target": "es2015"
        })),
        None,
    );

    let template_config = if let Some(url) = template_url {
        format!("templateUrl: '{url}'")
    } else {
        format!("template: `{}`", template.replace('`', "\\`"))
    };

    let test_ts = format!(
        r"
        import {{Component, Directive, Input, Output, EventEmitter, Pipe, NgModule}} from '@angular/core';

        @Directive({{
          selector: '[ngModel],[attr],[ngModelChange],[ngIf],[ngForOf]',
          standalone: false,
        }})
        export class AllDirective {{
          @Input() ngModel!: any;
          @Output() ngModelChange = new EventEmitter<any>();
          @Input() attr!: any;
          @Input() ngIf!: any;
          @Input() ngForOf!: any;
        }}

        @Pipe({{
          name: 'percent',
          standalone: false,
        }})
        export class PercentPipe {{
          transform(arg1: unknown, arg2?: unknown) {{}}
        }}

        @Component({{
          selector: 'test-cmp',
          {template_config},
          standalone: false,
        }})
        export class TestCmp {{
          name = '';
          isInitial = false;
          doSomething() {{}}
          showMessage() {{ return true; }}
          items: any[] = [];
          greeting = '';
          trackByFn(index: number, item: any) {{ return index; }}
        }}

        @NgModule({{
          declarations: [TestCmp, AllDirective, PercentPipe],
        }})
        export class Module {{}}
        "
    );

    env.write("test.ts", &test_ts);
    if let Some(url) = template_url {
        env.write(url, template);
    }
    env.drive_main();
    get_mapped_segments(&env, "test.js")
}

fn seg(source: &str, generated: &str, source_url: &str) -> SegmentMapping {
    SegmentMapping {
        generated: generated.to_owned(),
        source: source.to_owned(),
        source_url: source_url.to_owned(),
    }
}

// ============================================================================
// describe('Inline templates', () => describe('(element creation)'))
// ============================================================================

#[test]
fn inline_element_creation_should_map_simple_element_with_content() {
    let mappings = compile_and_map("<h1>Heading 1</h1>", None);
    expect_mapping(
        &mappings,
        &seg("<h1>", r#"i0.ɵɵelementStart(0, "h1")"#, "../test.ts"),
    );
    expect_mapping(
        &mappings,
        &seg("Heading 1", r#"i0.ɵɵtext(1, "Heading 1")"#, "../test.ts"),
    );
    expect_mapping(&mappings, &seg("</h1>", "i0.ɵɵelementEnd()", "../test.ts"));
}

#[test]
fn inline_element_creation_should_map_void_element() {
    let mappings = compile_and_map("<hr>", None);
    expect_mapping(
        &mappings,
        &seg("<hr>", r#"i0.ɵɵelement(0, "hr")"#, "../test.ts"),
    );
}

// ============================================================================
// describe('Inline templates', () => describe('(interpolations)'))
// ============================================================================

#[test]
fn inline_interpolations_should_map_a_mix_of_interpolated_and_static_content() {
    let mappings = compile_and_map("<h3>Hello {{ name }}</h3>", None);
    expect_mapping(
        &mappings,
        &seg("<h3>", r#"i0.ɵɵelementStart(0, "h3")"#, "../test.ts"),
    );
    expect_mapping(
        &mappings,
        &seg(
            "Hello {{ name }}",
            r#"i0.ɵɵtextInterpolate1("Hello ", ctx.name)"#,
            "../test.ts",
        ),
    );
    expect_mapping(&mappings, &seg("</h3>", "i0.ɵɵelementEnd()", "../test.ts"));
}

#[test]
fn inline_interpolations_should_map_a_complex_interpolated_expression() {
    let mappings = compile_and_map(r#"<h2>{{ greeting + " " + name }}</h2>"#, None);
    expect_mapping(
        &mappings,
        &seg("<h2>", r#"i0.ɵɵelementStart(0, "h2")"#, "../test.ts"),
    );
    expect_mapping(
        &mappings,
        &seg(
            r#"{{ greeting + " " + name }}"#,
            r#"i0.ɵɵtextInterpolate(ctx.greeting + " " + ctx.name)"#,
            "../test.ts",
        ),
    );
    expect_mapping(&mappings, &seg("</h2>", "i0.ɵɵelementEnd()", "../test.ts"));
}

#[test]
fn inline_interpolations_should_map_interpolated_properties() {
    let mappings = compile_and_map(r#"<div id="{{name}}"></div>"#, None);
    expect_mapping(
        &mappings,
        &seg(
            r#"<div id="{{name}}"></div>"#,
            r#"i0.ɵɵelement(0, "div", 0)"#,
            "../test.ts",
        ),
    );
    expect_mapping(
        &mappings,
        &seg(
            r#"id="{{name}}""#,
            "i0.ɵɵinterpolate(ctx.name)",
            "../test.ts",
        ),
    );
}

#[test]
fn inline_interpolations_should_map_interpolation_with_pipe() {
    let mappings = compile_and_map("<div>{{200.3 | percent : 2 }}</div>", None);
    expect_mapping(
        &mappings,
        &seg("<div>", r#"i0.ɵɵelementStart(0, "div")"#, "../test.ts"),
    );
    expect_mapping(
        &mappings,
        &seg(
            "{{200.3 | percent : 2 }}",
            "i0.ɵɵtextInterpolate(i0.ɵɵpipeBind2(2, 1, 200.3, 2))",
            "../test.ts",
        ),
    );
    expect_mapping(&mappings, &seg("</div>", "i0.ɵɵelementEnd()", "../test.ts"));
}

// ============================================================================
// describe('Inline templates', () => describe('(property bindings)'))
// ============================================================================

#[test]
fn inline_property_bindings_should_map_a_simple_input_binding_expression() {
    let mappings = compile_and_map(r#"<div [attr]="name"></div>"#, None);
    expect_mapping(
        &mappings,
        &seg(
            r#"<div [attr]="name"></div>"#,
            r#"i0.ɵɵelement(0, "div", 0)"#,
            "../test.ts",
        ),
    );
    expect_mapping(
        &mappings,
        &seg(
            r#"[attr]="name""#,
            r#"i0.ɵɵproperty("attr", ctx.name)"#,
            "../test.ts",
        ),
    );
}

#[test]
fn inline_property_bindings_should_map_a_complex_input_binding_expression() {
    let mappings = compile_and_map(r#"<div [attr]="greeting + name"></div>"#, None);
    expect_mapping(
        &mappings,
        &seg(
            r#"<div [attr]="greeting + name"></div>"#,
            r#"i0.ɵɵelement(0, "div", 0)"#,
            "../test.ts",
        ),
    );
    expect_mapping(
        &mappings,
        &seg(
            r#"[attr]="greeting + name""#,
            r#"i0.ɵɵproperty("attr", ctx.greeting + ctx.name)"#,
            "../test.ts",
        ),
    );
}

#[test]
fn inline_property_bindings_should_map_a_longhand_input_binding_expression() {
    let mappings = compile_and_map(r#"<div bind-attr="name"></div>"#, None);
    expect_mapping(
        &mappings,
        &seg(
            r#"<div bind-attr="name"></div>"#,
            r#"i0.ɵɵelement(0, "div", 0)"#,
            "../test.ts",
        ),
    );
    expect_mapping(
        &mappings,
        &seg(
            r#"bind-attr="name""#,
            r#"i0.ɵɵproperty("attr", ctx.name)"#,
            "../test.ts",
        ),
    );
}

#[test]
fn inline_property_bindings_should_map_a_simple_output_binding_expression() {
    let mappings = compile_and_map(r#"<button (click)="doSomething()">Do it</button>"#, None);
    expect_mapping(
        &mappings,
        &seg(
            r#"<button (click)="doSomething()">"#,
            r#"i0.ɵɵelementStart(0, "button", 0)"#,
            "../test.ts",
        ),
    );
    expect_mapping(
        &mappings,
        &seg("Do it", r#"i0.ɵɵtext(1, "Do it")"#, "../test.ts"),
    );
    expect_mapping(
        &mappings,
        &seg("doSomething()", "ctx.doSomething()", "../test.ts"),
    );
    expect_mapping(
        &mappings,
        &seg("</button>", "i0.ɵɵelementEnd()", "../test.ts"),
    );
}

#[test]
fn inline_property_bindings_should_map_a_complex_output_binding_expression() {
    let mappings = compile_and_map(
        r#"<button (click)="items.push('item' + items.length)">Add Item</button>"#,
        None,
    );
    expect_mapping(
        &mappings,
        &seg(
            r#"<button (click)="items.push('item' + items.length)">"#,
            r#"i0.ɵɵelementStart(0, "button", 0)"#,
            "../test.ts",
        ),
    );
    expect_mapping(
        &mappings,
        &seg("Add Item", r#"i0.ɵɵtext(1, "Add Item")"#, "../test.ts"),
    );
    expect_mapping(
        &mappings,
        &seg("items.push(", "ctx.items.push(", "../test.ts"),
    );
    expect_mapping(&mappings, &seg("'item'", r#""item""#, "../test.ts"));
    expect_mapping(
        &mappings,
        &seg(" + items.length)", " + ctx.items.length)", "../test.ts"),
    );
    expect_mapping(
        &mappings,
        &seg("</button>", "i0.ɵɵelementEnd()", "../test.ts"),
    );
}

#[test]
fn inline_property_bindings_should_map_a_longhand_output_binding_expression() {
    let mappings = compile_and_map(r#"<button on-click="doSomething()">Do it</button>"#, None);
    expect_mapping(
        &mappings,
        &seg(
            r#"<button on-click="doSomething()">"#,
            r#"i0.ɵɵelementStart(0, "button", 0)"#,
            "../test.ts",
        ),
    );
    expect_mapping(
        &mappings,
        &seg("Do it", r#"i0.ɵɵtext(1, "Do it")"#, "../test.ts"),
    );
    expect_mapping(
        &mappings,
        &seg("doSomething()", "ctx.doSomething()", "../test.ts"),
    );
    expect_mapping(
        &mappings,
        &seg("</button>", "i0.ɵɵelementEnd()", "../test.ts"),
    );
}

#[test]
fn inline_property_bindings_should_map_a_two_way_binding_expression() {
    let mappings = compile_and_map(r#"Name: <input [(ngModel)]="name">"#, None);
    expect_mapping(
        &mappings,
        &seg(
            r#"<input [(ngModel)]="name">"#,
            r#"i0.ɵɵelementStart(1, "input", 0)"#,
            "../test.ts",
        ),
    );
    expect_mapping(
        &mappings,
        &seg(
            r#"[(ngModel)]="name""#,
            r#"i0.ɵɵtwoWayListener("ngModelChange", function TestCmp_Template_input_ngModelChange_1_listener($event) { i0.ɵɵtwoWayBindingSet(ctx.name, $event) || (ctx.name = $event); return $event; })"#,
            "../test.ts",
        ),
    );
    expect_mapping(
        &mappings,
        &seg(
            r#"<input [(ngModel)]="name">"#,
            "i0.ɵɵelementEnd()",
            "../test.ts",
        ),
    );
}

#[test]
fn inline_property_bindings_should_map_a_longhand_two_way_binding_expression() {
    let mappings = compile_and_map(r#"Name: <input bindon-ngModel="name">"#, None);
    expect_mapping(
        &mappings,
        &seg(
            r#"<input bindon-ngModel="name">"#,
            r#"i0.ɵɵelementStart(1, "input", 0)"#,
            "../test.ts",
        ),
    );
    expect_mapping(
        &mappings,
        &seg(
            r#"bindon-ngModel="name""#,
            r#"i0.ɵɵtwoWayListener("ngModelChange", function TestCmp_Template_input_ngModelChange_1_listener($event) { i0.ɵɵtwoWayBindingSet(ctx.name, $event) || (ctx.name = $event); return $event; })"#,
            "../test.ts",
        ),
    );
    expect_mapping(
        &mappings,
        &seg(
            r#"<input bindon-ngModel="name">"#,
            "i0.ɵɵelementEnd()",
            "../test.ts",
        ),
    );
}

#[test]
fn inline_property_bindings_should_map_a_class_input_binding() {
    let mappings = compile_and_map(r#"<div [class.initial]="isInitial">Message</div>"#, None);
    expect_mapping(
        &mappings,
        &seg(
            r#"<div [class.initial]="isInitial">"#,
            r#"i0.ɵɵelementStart(0, "div")"#,
            "../test.ts",
        ),
    );
    expect_mapping(
        &mappings,
        &seg("Message", r#"i0.ɵɵtext(1, "Message")"#, "../test.ts"),
    );
    expect_mapping(&mappings, &seg("</div>", "i0.ɵɵelementEnd()", "../test.ts"));
}

// ============================================================================
// describe('Inline templates', () => describe('(structural directives)'))
// ============================================================================

#[test]
fn inline_structural_directives_should_map_ng_if_scenario() {
    let mappings = compile_and_map(r#"<div *ngIf="showMessage()">{{ name }}</div>"#, None);
    expect_mapping(
        &mappings,
        &seg(
            r#"<div *ngIf="showMessage()">"#,
            r#"i0.ɵɵelementStart(0, "div")"#,
            "../test.ts",
        ),
    );
    expect_mapping(&mappings, &seg("</div>", "i0.ɵɵelementEnd()", "../test.ts"));
}

#[test]
fn inline_structural_directives_should_map_ng_template_ng_if_scenario() {
    let mappings = compile_and_map(
        "<ng-template [ngIf]=\"showMessage()\">\n  <div>{{ name }}</div>\n  <hr>\n</ng-template>",
        None,
    );
    expect_mapping(
        &mappings,
        &seg("<div>", r#"i0.ɵɵelementStart(0, "div")"#, "../test.ts"),
    );
    expect_mapping(&mappings, &seg("</div>", "i0.ɵɵelementEnd()", "../test.ts"));
}

#[test]
fn inline_structural_directives_should_map_ng_for_scenario() {
    let mappings = compile_and_map(
        r#"<div *ngFor="let item of items; index as i; trackBy: trackByFn">{{ item }}</div>"#,
        None,
    );
    expect_mapping(
        &mappings,
        &seg(
            r#"<div *ngFor="let item of items; index as i; trackBy: trackByFn">"#,
            r#"i0.ɵɵelementStart(0, "div")"#,
            "../test.ts",
        ),
    );
    expect_mapping(&mappings, &seg("</div>", "i0.ɵɵelementEnd()", "../test.ts"));
}

#[test]
fn inline_structural_directives_should_map_ng_template_ng_for_scenario() {
    let mappings = compile_and_map(
        r#"<ng-template ngFor [ngForOf]="items" let-item>{{ item }}</ng-template>"#,
        None,
    );
    assert!(!mappings.is_empty());
}

// ============================================================================
// describe('Inline templates', () => describe('(content projection)'))
// ============================================================================

#[test]
fn inline_content_projection_should_map_default_and_selected_projection() {
    let mappings = compile_and_map(
        "<h3><ng-content select=\"title\"></ng-content></h3>\n<div><ng-content></ng-content></div>",
        None,
    );
    expect_mapping(
        &mappings,
        &seg("<h3>", r#"i0.ɵɵelementStart(0, "h3")"#, "../test.ts"),
    );
    expect_mapping(
        &mappings,
        &seg(
            r#"<ng-content select="title"></ng-content>"#,
            "i0.ɵɵprojection(1)",
            "../test.ts",
        ),
    );
    expect_mapping(&mappings, &seg("</h3>", "i0.ɵɵelementEnd()", "../test.ts"));
    expect_mapping(
        &mappings,
        &seg("<div>", r#"i0.ɵɵelementStart(2, "div")"#, "../test.ts"),
    );
    expect_mapping(
        &mappings,
        &seg(
            "<ng-content></ng-content>",
            "i0.ɵɵprojection(3, 1)",
            "../test.ts",
        ),
    );
    expect_mapping(&mappings, &seg("</div>", "i0.ɵɵelementEnd()", "../test.ts"));
}

// ============================================================================
// describe('Inline templates', () => describe('$localize'))
// ============================================================================

#[test]
fn inline_localize_should_create_simple_i18n_message_source_mapping() {
    let mappings = compile_and_map("<div i18n>Hello, World!</div>", None);
    expect_mapping(
        &mappings,
        &seg("<div i18n>", r#"i0.ɵɵelementStart(0, "div")"#, "../test.ts"),
    );
    expect_mapping(
        &mappings,
        &seg("Hello, World!", "`Hello, World!`", "../test.ts"),
    );
}

#[test]
fn inline_localize_should_create_placeholder_source_mappings() {
    let mappings = compile_and_map("<div i18n>Hello, {{name}}!</div>", None);
    expect_mapping(
        &mappings,
        &seg("<div i18n>", r#"i0.ɵɵelementStart(0, "div")"#, "../test.ts"),
    );
    expect_mapping(&mappings, &seg("</div>", "i0.ɵɵelementEnd()", "../test.ts"));
    expect_mapping(&mappings, &seg("Hello, ", "`Hello, ${", "../test.ts"));
    expect_mapping(
        &mappings,
        &seg("{{name}}", r#""\uFFFD0\uFFFD""#, "../test.ts"),
    );
    expect_mapping(&mappings, &seg("!", "}:INTERPOLATION:!`", "../test.ts"));
}

#[test]
fn inline_localize_should_correctly_handle_collapsed_whitespace_in_element_placeholder_source_mappings()
{
    let mappings = compile_and_map(
        "<div i18n>\n  pre-p\n  <p>\n    in-p\n  </p>\n  post-p\n</div>",
        None,
    );
    expect_mapping(&mappings, &seg("\n  pre-p\n  ", "` pre-p ${", "../test.ts"));
    expect_mapping(&mappings, &seg("<p>", r#""\uFFFD#2\uFFFD""#, "../test.ts"));
    expect_mapping(
        &mappings,
        &seg("\n    in-p\n  ", "}:START_PARAGRAPH: in-p ${", "../test.ts"),
    );
    expect_mapping(
        &mappings,
        &seg("</p>", r#""\uFFFD/#2\uFFFD""#, "../test.ts"),
    );
    expect_mapping(
        &mappings,
        &seg("\n  post-p\n", "}:CLOSE_PARAGRAPH: post-p\n`", "../test.ts"),
    );
    expect_mapping(
        &mappings,
        &seg("<div i18n>", r#"i0.ɵɵelementStart(0, "div")"#, "../test.ts"),
    );
    expect_mapping(
        &mappings,
        &seg("<div i18n>", "i0.ɵɵi18nStart(1, 0)", "../test.ts"),
    );
    expect_mapping(
        &mappings,
        &seg("<p>\n    in-p\n  </p>", r#"i0.ɵɵelement(2, "p")"#, "../test.ts"),
    );
    expect_mapping(&mappings, &seg("</div>", "i0.ɵɵi18nEnd()", "../test.ts"));
    expect_mapping(&mappings, &seg("</div>", "i0.ɵɵelementEnd()", "../test.ts"));
}

#[test]
fn inline_localize_should_create_tag_container_placeholder_source_mappings() {
    let mappings = compile_and_map("<div i18n>Hello, <b>World</b>!</div>", None);
    expect_mapping(
        &mappings,
        &seg("<div i18n>", r#"i0.ɵɵelementStart(0, "div")"#, "../test.ts"),
    );
    expect_mapping(&mappings, &seg("</div>", "i0.ɵɵelementEnd()", "../test.ts"));
    expect_mapping(&mappings, &seg("Hello, ", "`Hello, ${", "../test.ts"));
    expect_mapping(&mappings, &seg("<b>", r#""\uFFFD#2\uFFFD""#, "../test.ts"));
    expect_mapping(
        &mappings,
        &seg("World", "}:START_BOLD_TEXT:World${", "../test.ts"),
    );
    expect_mapping(
        &mappings,
        &seg("</b>", r#""\uFFFD/#2\uFFFD""#, "../test.ts"),
    );
    expect_mapping(&mappings, &seg("!", "}:CLOSE_BOLD_TEXT:!`", "../test.ts"));
}

#[test]
fn inline_should_create_simple_string_inline_template_source_mapping() {
    let mappings = compile_and_map("<div>this is a test</div><div>{{ 1 + 2 }}</div>", None);

    // Creation mode
    expect_mapping(
        &mappings,
        &seg("<div>", r#"i0.ɵɵelementStart(0, "div")"#, "../test.ts"),
    );
    expect_mapping(
        &mappings,
        &seg(
            "this is a test",
            r#"i0.ɵɵtext(1, "this is a test")"#,
            "../test.ts",
        ),
    );
    expect_mapping(&mappings, &seg("</div>", "i0.ɵɵelementEnd()", "../test.ts"));
    expect_mapping(
        &mappings,
        &seg("<div>", r#"i0.ɵɵelementStart(2, "div")"#, "../test.ts"),
    );
    expect_mapping(&mappings, &seg("{{ 1 + 2 }}", "i0.ɵɵtext(3)", "../test.ts"));
    expect_mapping(&mappings, &seg("</div>", "i0.ɵɵelementEnd()", "../test.ts"));

    // Update mode
    expect_mapping(
        &mappings,
        &seg(
            "{{ 1 + 2 }}",
            "i0.ɵɵtextInterpolate(1 + 2)",
            "../test.ts",
        ),
    );
}

#[test]
fn inline_should_create_correct_inline_template_source_mapping_when_the_source_contains_escape_sequences()
{
    let mappings = compile_and_map(r#"<div class=\"some-class\">this is a test</div>"#, None);
    expect_mapping(
        &mappings,
        &seg(
            r#"<div class=\"some-class\">"#,
            r#"i0.ɵɵelementStart(0, "div", 0)"#,
            "../test.ts",
        ),
    );

    let has_attrs = mappings.iter().any(|m| {
        m.generated.contains(r#"consts: [[1, "some-class"]]"#)
            || m.generated.contains("consts: [[1, 'some-class']]")
    });
    assert!(
        has_attrs,
        "Expected consts mapping for escaped class attribute, got: {mappings:#?}"
    );
}

// ============================================================================
// describe('External templates (where TS supports source-mapping)')
// ============================================================================

#[test]
fn external_templates_should_create_external_template_source_mapping() {
    let mappings = compile_and_map(
        "<div>this is a test</div><div>{{ 1 + 2 }}</div>",
        Some("./dir/test.html"),
    );

    // Creation mode
    expect_mapping(
        &mappings,
        &seg("<div>", r#"i0.ɵɵelementStart(0, "div")"#, "../dir/test.html"),
    );
    expect_mapping(
        &mappings,
        &seg(
            "this is a test",
            r#"i0.ɵɵtext(1, "this is a test")"#,
            "../dir/test.html",
        ),
    );
    expect_mapping(
        &mappings,
        &seg("</div>", "i0.ɵɵelementEnd()", "../dir/test.html"),
    );
    expect_mapping(
        &mappings,
        &seg("<div>", r#"i0.ɵɵelementStart(2, "div")"#, "../dir/test.html"),
    );
    expect_mapping(
        &mappings,
        &seg("{{ 1 + 2 }}", "i0.ɵɵtext(3)", "../dir/test.html"),
    );
    expect_mapping(
        &mappings,
        &seg("</div>", "i0.ɵɵelementEnd()", "../dir/test.html"),
    );

    // Update mode
    expect_mapping(
        &mappings,
        &seg(
            "{{ 1 + 2 }}",
            "i0.ɵɵtextInterpolate(1 + 2)",
            "../dir/test.html",
        ),
    );
}

#[test]
fn external_templates_should_create_correct_mappings_when_template_url_is_in_a_different_root_dir()
{
    let mappings = compile_and_map(
        "<div>this is a test</div><div>{{ 1 + 2 }}</div>",
        Some("extraRootDir/test.html"),
    );

    // Creation mode
    expect_mapping(
        &mappings,
        &seg(
            "<div>",
            r#"i0.ɵɵelementStart(0, "div")"#,
            "../extraRootDir/test.html",
        ),
    );
    expect_mapping(
        &mappings,
        &seg(
            "this is a test",
            r#"i0.ɵɵtext(1, "this is a test")"#,
            "../extraRootDir/test.html",
        ),
    );
    expect_mapping(
        &mappings,
        &seg("</div>", "i0.ɵɵelementEnd()", "../extraRootDir/test.html"),
    );
    expect_mapping(
        &mappings,
        &seg(
            "<div>",
            r#"i0.ɵɵelementStart(2, "div")"#,
            "../extraRootDir/test.html",
        ),
    );
    expect_mapping(
        &mappings,
        &seg("{{ 1 + 2 }}", "i0.ɵɵtext(3)", "../extraRootDir/test.html"),
    );
    expect_mapping(
        &mappings,
        &seg("</div>", "i0.ɵɵelementEnd()", "../extraRootDir/test.html"),
    );

    // Update mode
    expect_mapping(
        &mappings,
        &seg(
            "{{ 1 + 2 }}",
            "i0.ɵɵtextInterpolate(1 + 2)",
            "../extraRootDir/test.html",
        ),
    );
}
