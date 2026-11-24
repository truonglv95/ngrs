// 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/template_typecheck_spec.ts`
// (lines 4914-5726).

use serde_json::json;

use super::test_support::{
    NgtscTestEnvironment, flatten_diagnostic_message_text, get_source_code_for_diagnostic,
    get_source_code_for_related, top_level_message,
};

// ---- describe('strictNgTemplateTypes') (part 2) ----

#[test]
fn strict_ng_template_types_should_report_unknown_properties_on_ng_template_even_when_custom_elements_schema_is_present()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictNgTemplateTypes": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component, CUSTOM_ELEMENTS_SCHEMA} from '@angular/core';
        @Component({
          selector: 'blah',
          schemas: [CUSTOM_ELEMENTS_SCHEMA],
          template: '<ng-template [foo]="1"></ng-template>',
        })
        export class FooCmp {}
      "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        flatten_diagnostic_message_text(&diags[0])
            .contains("Can't bind to 'foo' since it isn't a known property of 'ng-template'")
    );
}

#[test]
fn strict_ng_template_types_should_check_nested_ng_template_schema_in_template_bodies_with_deep_schema_checks()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({
            "strictTemplates": false,
            "annotateForClosureCompiler": true,
            "strictNgTemplateTypes": true
        }),
        None,
        None,
    );
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';
        @Component({
          selector: 'blah',
          template: '<ng-template><ng-template [foo]="1"></ng-template></ng-template>',
        })
        export class FooCmp {}
      "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        flatten_diagnostic_message_text(&diags[0])
            .contains("Can't bind to 'foo' since it isn't a known property of 'ng-template'")
    );
}

#[test]
fn strict_ng_template_types_should_check_unclaimed_inputs_on_nested_ng_template_matching_a_directive_with_deep_schema_checks()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({
            "strictTemplates": false,
            "annotateForClosureCompiler": true,
            "strictNgTemplateTypes": true
        }),
        None,
        None,
    );
    env.write(
        "test.ts",
        r#"
        import {Component, Directive} from '@angular/core';
        @Directive({selector: '[myDir]'})
        export class MyDir {}
        @Component({
          selector: 'blah',
          imports: [MyDir],
          template: '<ng-template><ng-template myDir [foo]="1"></ng-template></ng-template>',
        })
        export class FooCmp {}
      "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        flatten_diagnostic_message_text(&diags[0])
            .contains("Can't bind to 'foo' since it isn't a known property of 'ng-template'")
    );
}

#[test]
fn strict_ng_template_types_should_not_report_an_ng_template_inside_an_xhtml_element() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictNgTemplateTypes": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component, Directive} from '@angular/core';
        @Directive({selector: '[ngIf]'})
        export class NgIf {}
        @Component({
          selector: 'blah',
          imports: [NgIf],
          template: '<xhtml:div xmlns:xhtml="http://www.w3.org/1999/xhtml"><ng-template [ngIf]="true"></ng-template></xhtml:div>',
        })
        export class FooCmp {}
      "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn strict_ng_template_types_should_not_report_an_ng_template_error_for_unknown_structural_directives()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictNgTemplateTypes": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';
        @Component({
          selector: 'blah',
          template: '<div *unknown="1"></div>',
        })
        export class FooCmp {}
      "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        flatten_diagnostic_message_text(&diags[0])
            .contains("A structural directive `unknown` was used in the template")
    );
}

#[test]
fn strict_ng_template_types_should_report_unclaimed_properties_on_an_ng_template_that_matches_a_directive()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictNgTemplateTypes": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component, Directive, Input} from '@angular/core';
        @Directive({selector: '[foo]'})
        export class FooDir {
          @Input() foo: number = 0;
        }
        @Component({
          selector: 'blah',
          imports: [FooDir],
          template: '<ng-template [foo]="1" [bar]="2"></ng-template>',
        })
        export class FooCmp {}
      "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Can't bind to 'bar' since it isn't a known property of 'ng-template'.\n1. If 'bar' is an Angular directive, then add 'CommonModule' to the '@Component.imports' of this component.\n2. To allow any property add 'NO_ERRORS_SCHEMA' to the '@Component.schemas' of this component. Find more at https://next.angular.dev/errors/NG8002"
    );
}

#[test]
fn strict_ng_template_types_should_not_report_properties_on_an_ng_template_inside_an_explicitly_namespaced_element()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictNgTemplateTypes": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';
        import {CommonModule} from '@angular/common';
        @Component({
          selector: 'blah',
          imports: [CommonModule],
          template: `
            <ng-template>
              <xhtml:div xmlns:xhtml="http://www.w3.org/1999/xhtml">
                <ng-template [ngIf]="true"> </ng-template>
              </xhtml:div>
            </ng-template>
          `,
        })
        export class FooCmp {}
      "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn strict_ng_template_types_should_not_report_properties_on_an_ng_template_inside_an_svg_element_with_common_module()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictNgTemplateTypes": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';
        import {CommonModule} from '@angular/common';
        @Component({
          selector: 'blah',
          imports: [CommonModule],
          template: `
            <ng-template #foo>foo</ng-template>
            <svg>
              <ng-template [ngTemplateOutlet]="foo"></ng-template>
            </svg>
          `,
        })
        export class FooCmp {}
      "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn legacy_dom_schema_should_convert_property_names_when_binding_special_properties() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": false }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component, NgModule} from '@angular/core';
        @Component({
          selector: 'blah',
          template: '<label [for]="test">',
          standalone: false,
        })
        export class FooCmp {
          test: string = 'test';
        }
        @NgModule({
          declarations: [FooCmp],
        })
        export class FooModule {}
      "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn legacy_dom_schema_should_produce_diagnostics_for_custom_elements_when_not_using_custom_elements_schema()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": false }), None, None);
    env.write(
        "test.ts",
        r#"
          import {Component, NgModule} from '@angular/core';
          @Component({
            selector: 'blah',
            template: '<custom-element [foo]="1">test</custom-element>',
            standalone: false,
          })
          export class FooCmp {}
          @NgModule({
            declarations: [FooCmp],
          })
          export class FooModule {}
      "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2);
    assert!(
        top_level_message(&diags[0]).starts_with(
            "'custom-element' is not a known element:\n1. If 'custom-element' is an Angular component, then verify that it is part of this module.\n2. If 'custom-element' is a Web Component then add 'CUSTOM_ELEMENTS_SCHEMA' to the '@NgModule.schemas' of this component to suppress this message. Find more at "
        )
    );
    assert!(
        top_level_message(&diags[1]).starts_with(
            "Can't bind to 'foo' since it isn't a known property of 'custom-element'.\n1. If 'custom-element' is an Angular component and it has 'foo' input, then verify that it is part of this module.\n2. If 'custom-element' is a Web Component then add 'CUSTOM_ELEMENTS_SCHEMA' to the '@NgModule.schemas' of this component to suppress this message.\n3. To allow any property add 'NO_ERRORS_SCHEMA' to the '@NgModule.schemas' of this component. Find more at "
        )
    );
}

#[test]
fn legacy_dom_schema_should_not_produce_diagnostics_for_custom_elements_when_using_custom_elements_schema()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": false }), None, None);
    env.write(
        "test.ts",
        r#"
            import {Component, NgModule, CUSTOM_ELEMENTS_SCHEMA} from '@angular/core';

            @Component({
              selector: 'blah',
              template: '<custom-element [foo]="1">test</custom-element>',
              standalone: false,
            })
            export class FooCmp {}

            @NgModule({
              declarations: [FooCmp],
              schemas: [CUSTOM_ELEMENTS_SCHEMA],
            })
            export class FooModule {}
          "#,
    );
    let diags = env.drive_diagnostics();
    assert!(diags.is_empty());
}

#[test]
fn should_report_unknown_element_error_when_matched_only_by_an_attribute_directive() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictUnknownElements": true }),
        None,
        None,
    );
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, Input} from '@angular/core';

          @Directive({
            selector: '[formControl]',
          })
          export class FormControlDir {
            @Input() formControl!: any;
          }

          @Component({
            selector: 'test-cmp',
            imports: [FormControlDir],
            template: '<tn-uploader [formControl]="ctrl"></tn-uploader>',
          })
          export class TestCmp {
            ctrl = {};
          }
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        top_level_message(&diags[0]).starts_with(
            "'tn-uploader' is not a known element:\n1. If 'tn-uploader' is an Angular component, then verify that it is included in the '@Component.imports' of this component.\n2. If 'tn-uploader' is a Web Component then add 'CUSTOM_ELEMENTS_SCHEMA' to the '@Component.schemas' of this component to suppress this message. Find more at "
        )
    );
}

#[test]
fn should_not_report_unknown_element_error_when_matched_by_a_directive_targeting_the_tag_name() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictUnknownElements": true }),
        None,
        None,
    );
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, Input} from '@angular/core';

          @Directive({
            selector: 'router-outlet',
          })
          export class RouterOutletDir {
            @Input() name: string = '';
          }

          @Component({
            selector: 'test-cmp',
            imports: [RouterOutletDir],
            template: '<router-outlet [name]="outletName"></router-outlet>',
          })
          export class TestCmp {
            outletName = 'main';
          }
        "#,
    );
    let diags = env.drive_diagnostics();
    assert!(diags.is_empty());
}

#[test]
fn should_not_report_unknown_element_error_when_matched_by_attribute_directive_with_custom_elements_schema()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictUnknownElements": true }),
        None,
        None,
    );
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, Input, CUSTOM_ELEMENTS_SCHEMA} from '@angular/core';

          @Directive({
            selector: '[formControl]',
          })
          export class FormControlDir {
            @Input() formControl!: any;
          }

          @Component({
            selector: 'test-cmp',
            imports: [FormControlDir],
            schemas: [CUSTOM_ELEMENTS_SCHEMA],
            template: '<tn-uploader [formControl]="ctrl"></tn-uploader>',
          })
          export class TestCmp {
            ctrl = {};
          }
        "#,
    );
    let diags = env.drive_diagnostics();
    assert!(diags.is_empty());
}

#[test]
fn should_not_report_unknown_element_error_for_standard_html_element_with_attribute_directive() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictUnknownElements": true }),
        None,
        None,
    );
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, Input} from '@angular/core';

          @Directive({
            selector: '[matButton]',
          })
          export class MatButtonDir {
            @Input() color: string = '';
          }

          @Component({
            selector: 'test-cmp',
            imports: [MatButtonDir],
            template: '<button matButton [color]="btnColor">Click</button>',
          })
          export class TestCmp {
            btnColor = 'primary';
          }
        "#,
    );
    let diags = env.drive_diagnostics();
    assert!(diags.is_empty());
}

#[test]
fn legacy_dom_schema_should_not_produce_diagnostics_when_using_no_errors_schema() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": false }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component, NgModule, NO_ERRORS_SCHEMA} from '@angular/core';

        @Component({
          selector: 'blah',
          template: '<foo [bar]="1"></foo>',
          standalone: false,
        })
        export class FooCmp {}

        @NgModule({
          declarations: [FooCmp],
          schemas: [NO_ERRORS_SCHEMA],
        })
        export class FooModule {}
      "#,
    );
    let diags = env.drive_diagnostics();
    assert!(diags.is_empty());
}

#[test]
fn legacy_dom_schema_should_allow_html_elements_inside_svg_foreign_object() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": false }), None, None);
    env.write(
        "test.ts",
        r"
        import {Component, NgModule} from '@angular/core';
        @Component({
          selector: 'blah',
          template: `
            <svg>
              <svg:foreignObject>
                <xhtml:div>Hello</xhtml:div>
              </svg:foreignObject>
            </svg>
          `,
          standalone: false,
        })
        export class FooCmp {}
        @NgModule({
          declarations: [FooCmp],
        })
        export class FooModule {}
      ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn legacy_dom_schema_should_allow_html_elements_without_explicit_namespace_inside_svg_foreign_object()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": false }), None, None);
    env.write(
        "test.ts",
        r"
        import {Component, NgModule} from '@angular/core';
        @Component({
          template: `
            <svg>
              <foreignObject>
                <div>Hello</div>
              </foreignObject>
            </svg>
          `,
          standalone: false,
        })
        export class FooCmp {}
        @NgModule({
          declarations: [FooCmp],
        })
        export class FooModule {}
      ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn legacy_dom_schema_should_check_for_unknown_elements_inside_an_svg_foreign_object() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": false }), None, None);
    env.write(
        "test.ts",
        r"
        import {Component, NgModule} from '@angular/core';
        @Component({
          selector: 'blah',
          template: `
            <svg>
              <svg:foreignObject>
                <xhtml:foo>Hello</xhtml:foo>
              </svg:foreignObject>
            </svg>
          `,
          standalone: false,
        })
        export class FooCmp {}
        @NgModule({
          declarations: [FooCmp],
        })
        export class FooModule {}
      ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        top_level_message(&diags[0]).starts_with(
            "'foo' is not a known element:\n1. If 'foo' is an Angular component, then verify that it is part of this module.\n2. To allow any element add 'NO_ERRORS_SCHEMA' to the '@NgModule.schemas' of this component. Find more at "
        )
    );
}

#[test]
fn legacy_dom_schema_should_check_for_unknown_elements_without_explicit_namespace_inside_an_svg_foreign_object()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": false }), None, None);
    env.write(
        "test.ts",
        r"
        import {Component, NgModule} from '@angular/core';
        @Component({
          selector: 'blah',
          template: `
            <svg>
              <foreignObject>
                <foo>Hello</foo>
              </foreignObject>
            </svg>
          `,
          standalone: false,
        })
        export class FooCmp {}
        @NgModule({
          declarations: [FooCmp],
        })
        export class FooModule {}
      ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        top_level_message(&diags[0]).starts_with(
            "'foo' is not a known element:\n1. If 'foo' is an Angular component, then verify that it is part of this module.\n2. To allow any element add 'NO_ERRORS_SCHEMA' to the '@NgModule.schemas' of this component. Find more at "
        )
    );
}

#[test]
fn legacy_dom_schema_should_allow_math_elements() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": false }), None, None);
    env.write(
        "test.ts",
        r"
            import {Component} from '@angular/core';
            @Component({
              template: `
                <math>
                  <mfrac>
                    <mn>1</mn>
                    <msqrt>
                      <mn>2</mn>
                    </msqrt>
                  </mfrac>
                </math>
              `,
            })
            export class MathCmp {}
          ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

// ---- ['sync', 'async'].forEach((mode) => describe(`error locations [${mode}]`)) ----

fn run_error_locations_direct(is_async: bool) {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    if is_async {
        env.enable_preloading();
    }
    env.write(
        "test.ts",
        r"
          import {Component, NgModule} from '@angular/core';

          @Component({
            selector: 'test',
            template: `<p>
              {{user.does_not_exist}}
            </p>`,
            standalone: false,
          })
          export class TestCmp {
            user: {name: string}[];
          }",
    );

    let diags = if is_async {
        env.drive_diagnostics_async()
    } else {
        env.drive_diagnostics()
    };
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].file.expect("file").file_name(), "/test.ts");
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "does_not_exist");
}

fn run_error_locations_indirect(is_async: bool) {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    if is_async {
        env.enable_preloading();
    }
    env.write(
        "test.ts",
        r"
          import {Component, NgModule} from '@angular/core';

          const TEMPLATE = `<p>
            {{user.does_not_exist}}
          </p>`;

          @Component({
            selector: 'test',
            template: TEMPLATE,
            standalone: false,
          })
          export class TestCmp {
            user: {name: string}[];
          }",
    );

    let diags = if is_async {
        env.drive_diagnostics_async()
    } else {
        env.drive_diagnostics()
    };
    assert_eq!(diags.len(), 1);
    assert_eq!(
        diags[0].file.expect("file").file_name(),
        "/test.ts (TestCmp template)"
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "does_not_exist");
    assert_eq!(
        get_source_code_for_related(&diags[0].related_information[0]),
        "TEMPLATE"
    );
}

fn run_error_locations_external(is_async: bool) {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    if is_async {
        env.enable_preloading();
    }
    env.write(
        "template.html",
        "<p>\n          {{user.does_not_exist}}\n        </p>",
    );
    env.write(
        "test.ts",
        r"
          import {Component, NgModule} from '@angular/core';


          @Component({
            selector: 'test',
            templateUrl: './template.html',
            standalone: false,
          })
          export class TestCmp {
            user: {name: string}[];
          }",
    );

    let diags = if is_async {
        env.drive_diagnostics_async()
    } else {
        env.drive_diagnostics()
    };
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].file.expect("file").file_name(), "/template.html");
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "does_not_exist");
    assert_eq!(
        get_source_code_for_related(&diags[0].related_information[0]),
        "'./template.html'"
    );
}

#[test]
fn error_locations_sync_should_be_correct_for_direct_templates() {
    run_error_locations_direct(false);
}

#[test]
fn error_locations_sync_should_be_correct_for_indirect_templates() {
    run_error_locations_indirect(false);
}

#[test]
fn error_locations_sync_should_be_correct_for_external_templates() {
    run_error_locations_external(false);
}

#[test]
fn error_locations_async_should_be_correct_for_direct_templates() {
    run_error_locations_direct(true);
}

#[test]
fn error_locations_async_should_be_correct_for_indirect_templates() {
    run_error_locations_indirect(true);
}

#[test]
fn error_locations_async_should_be_correct_for_external_templates() {
    run_error_locations_external(true);
}

// ---- describe('option compatibility verification') ----

#[test]
fn option_compatibility_should_error_if_strict_templates_is_false_when_extended_diagnostics_is_configured()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write("index.ts", "export const a = 1;");
    env.tsconfig(
        json!({ "strictTemplates": false, "extendedDiagnostics": {} }),
        None,
        None,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        flatten_diagnostic_message_text(&diags[0]).contains(
            "Angular compiler option \"extendedDiagnostics\" is configured, however \"strictTemplates\" is disabled."
        )
    );
}

#[test]
fn option_compatibility_should_not_error_if_strict_templates_is_true_when_extended_diagnostics_is_configured()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write("index.ts", "export const a = 1;");
    env.tsconfig(
        json!({ "strictTemplates": true, "extendedDiagnostics": {} }),
        None,
        None,
    );

    let diags = env.drive_diagnostics();
    assert!(diags.is_empty());
}

#[test]
fn option_compatibility_should_not_error_if_strict_templates_is_false_when_extended_diagnostics_is_not_configured()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write("index.ts", "export const a = 1;");
    env.tsconfig(json!({ "strictTemplates": false }), None, None);

    let diags = env.drive_diagnostics();
    assert!(diags.is_empty());
}

#[test]
fn option_compatibility_should_error_if_extended_diagnostics_default_category_is_set_to_an_unknown_value()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write("index.ts", "export const a = 1;");
    env.tsconfig(
        json!({
            "strictTemplates": true,
            "extendedDiagnostics": {
                "defaultCategory": "does-not-exist"
            }
        }),
        None,
        None,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    let msg = flatten_diagnostic_message_text(&diags[0]);
    assert!(
        msg.contains(
            "Angular compiler option \"extendedDiagnostics.defaultCategory\" has an unknown diagnostic category: \"does-not-exist\"."
        )
    );
    assert!(msg.contains("Allowed diagnostic categories are:\nwarning\nerror\nsuppress"));
}

#[test]
fn option_compatibility_should_not_error_if_extended_diagnostics_default_category_is_set_to_a_known_value()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write("index.ts", "export const a = 1;");
    env.tsconfig(
        json!({
            "strictTemplates": true,
            "extendedDiagnostics": {
                "defaultCategory": "error"
            }
        }),
        None,
        None,
    );

    let diags = env.drive_diagnostics();
    assert!(diags.is_empty());
}

#[test]
fn option_compatibility_should_error_if_extended_diagnostics_checks_contains_an_unknown_check() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write("index.ts", "export const a = 1;");
    env.tsconfig(
        json!({
            "strictTemplates": true,
            "extendedDiagnostics": {
                "checks": {
                    "doesNotExist": "error"
                }
            }
        }),
        None,
        None,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        flatten_diagnostic_message_text(&diags[0]).contains(
            "Angular compiler option \"extendedDiagnostics.checks\" has an unknown check: \"doesNotExist\"."
        )
    );
}

#[test]
fn option_compatibility_should_not_error_if_extended_diagnostics_checks_contains_all_known_checks()
{
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write("index.ts", "export const a = 1;");
    env.tsconfig(
        json!({
            "strictTemplates": true,
            "extendedDiagnostics": {
                "checks": {
                    "invalidBananaInBox": "error"
                }
            }
        }),
        None,
        None,
    );

    let diags = env.drive_diagnostics();
    assert!(diags.is_empty());
}

#[test]
fn option_compatibility_should_error_if_extended_diagnostics_checks_contains_an_unknown_diagnostic_category()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write("index.ts", "export const a = 1;");
    env.tsconfig(
        json!({
            "strictTemplates": true,
            "extendedDiagnostics": {
                "checks": {
                    "invalidBananaInBox": "does-not-exist"
                }
            }
        }),
        None,
        None,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    let msg = flatten_diagnostic_message_text(&diags[0]);
    assert!(
        msg.contains(
            "Angular compiler option \"extendedDiagnostics.checks['invalidBananaInBox']\" has an unknown diagnostic category: \"does-not-exist\"."
        )
    );
    assert!(msg.contains("Allowed diagnostic categories are:\nwarning\nerror\nsuppress"));
}

#[test]
fn option_compatibility_should_not_error_if_extended_diagnostics_checks_contains_all_known_diagnostic_categories()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write("index.ts", "export const a = 1;");
    env.tsconfig(
        json!({
            "strictTemplates": true,
            "extendedDiagnostics": {
                "checks": {
                    "invalidBananaInBox": "error"
                }
            }
        }),
        None,
        None,
    );

    let diags = env.drive_diagnostics();
    assert!(diags.is_empty());
}

// ---- describe('stability') ----

fn setup_stability() -> NgtscTestEnvironment {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template: '{{expr}}'
          })
          export class TestCmp {
            expr = 'string';
          }
        ",
    );
    env
}

#[test]
fn stability_should_accept_a_program_with_a_flat_index() {
    let env = setup_stability();
    env.tsconfig(
        json!({ "strictTemplates": true, "flatModuleOutFile": "flat.js" }),
        None,
        None,
    );

    assert!(env.drive_diagnostics().is_empty());
}

#[test]
fn stability_should_not_leave_referenced_files_in_a_tagged_state() {
    let env = setup_stability();
    env.enable_multiple_compilations();

    env.drive_main();
    let sf = env
        .get_ts_program()
        .get_source_file("/test.ts")
        .expect("/test.ts in program");
    assert!(sf.referenced_files().is_empty());
}

#[test]
fn stability_should_allow_for_complete_program_reuse_during_incremental_compilations() {
    let env = setup_stability();
    env.enable_multiple_compilations();

    env.write("other.ts", "export const VERSION = 1;");

    env.drive_main();
    let _first_program = env.get_reuse_ts_program();

    env.write("other.ts", "export const VERSION = 2;");
    env.drive_main();

    let ts_prog = env.get_ts_program();
    let reuse_prog = env.get_reuse_ts_program();
    assert!(ts_prog.get_source_file("/test.ts").is_some());
    assert!(reuse_prog.get_source_file("/test.ts").is_some());
}
