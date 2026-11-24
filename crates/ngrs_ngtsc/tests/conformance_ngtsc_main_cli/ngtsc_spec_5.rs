//! 1:1 port of `@angular/compiler-cli/test/ngtsc/ngtsc_spec.ts` (Part 5: lines 6692-8306).

use ngrs_ngtsc::diagnostics::{ERROR_DETAILS_PAGE_BASE_URL, ErrorCode, ng_error_code};
use serde_json::json;

use crate::env::{NgtscTestEnvironment, get_diagnostic_source_code, trim, Regex};

fn setup_env() -> NgtscTestEnvironment {
    let mut env = NgtscTestEnvironment::setup();
    env.tsconfig_default();
    env
}

fn set_class_metadata_reg_exp(expected_type: &str) -> Regex {
    Regex::new(&format!(r"setClassMetadata\(.*?{expected_type}.*?\)")).unwrap()
}

#[test]
fn namespace_support_should_generate_correct_imports_using_namespace_import() {
    let mut env = setup_env();
    env.write(
        "/node_modules/ns/index.d.ts",
        r#"
              export declare class Zero {}
              export declare namespace one {
                export declare class One {}
              }
              export declare namespace one.two {
                export declare class Two {}
              }
           "#,
    );
    env.write(
        "test.ts",
        r#"
              import {Injectable} from '@angular/core';
              import * as ns from 'ns';

              @Injectable()
              export class MyService {
                constructor(
                  zero: ns.Zero,
                  one: ns.one.One,
                  two: ns.one.two.Two,
                ) {}
              }
           "#,
    );

    env.drive_main();
    let js = trim(&env.get_contents("test.js"));
    assert!(Regex::new(r"i0\.ɵɵinject\((?:i1|ns)\.Zero\)").unwrap().is_match(&js), "{js}");
    assert!(Regex::new(r"i0\.ɵɵinject\((?:i1|ns)\.one\.One\)").unwrap().is_match(&js), "{js}");
    assert!(Regex::new(r"i0\.ɵɵinject\((?:i1|ns)\.one\.two\.Two\)").unwrap().is_match(&js), "{js}");
    assert!(set_class_metadata_reg_exp(r"type: (?:i1|ns)\.Zero").is_match(&js));
    assert!(set_class_metadata_reg_exp(r"type: (?:i1|ns)\.one\.One").is_match(&js));
    assert!(set_class_metadata_reg_exp(r"type: (?:i1|ns)\.one\.two\.Two").is_match(&js));
}

#[test]
fn namespace_support_should_generate_correct_imports_using_named_imports() {
    let mut env = setup_env();
    env.write(
        "/node_modules/ns/index.d.ts",
        r#"
              export namespace ns {
                export declare class Zero {}
                export declare namespace one {
                  export declare class One {}
                }
                export declare namespace one.two {
                  export declare class Two {}
                }
              }
           "#,
    );
    env.write(
        "test.ts",
        r#"
              import {Injectable} from '@angular/core';
              import {ns} from 'ns';
              import {ns as alias} from 'ns';

              @Injectable()
              export class MyService {
                constructor(
                  zero: ns.Zero,
                  one: ns.one.One,
                  two: ns.one.two.Two,
                  aliasedZero: alias.Zero,
                  aliasedOne: alias.one.One,
                  aliasedTwo: alias.one.two.Two,
                ) {}
              }
           "#,
    );

    env.drive_main();
    let js = trim(&env.get_contents("test.js"));
    assert!(
        Regex::new(r"i0\.ɵɵinject\(i1\.ns\.Zero\), i0\.ɵɵinject\(i1\.ns\.one\.One\), i0\.ɵɵinject\(i1\.ns\.one\.two\.Two\), i0\.ɵɵinject\(i1\.ns\.Zero\), i0\.ɵɵinject\(i1\.ns\.one\.One\), i0\.ɵɵinject\(i1\.ns\.one\.two\.Two\)|i0\.ɵɵinject\(ns\.Zero\), i0\.ɵɵinject\(ns\.one\.One\), i0\.ɵɵinject\(ns\.one\.two\.Two\), i0\.ɵɵinject\(alias\.Zero\), i0\.ɵɵinject\(alias\.one\.One\), i0\.ɵɵinject\(alias\.one\.two\.Two\)")
            .unwrap()
            .is_match(&js),
        "{js}"
    );
}

#[test]
fn namespace_support_should_not_error_for_namespace_import_as_parameter_type_when_inject_is_used() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "/node_modules/foo/index.d.ts",
        r#"
          export = Foo;
          declare class Foo {}
          declare namespace Foo {}
        "#,
    );
    env.write(
        "test.ts",
        r#"
          import {Inject, Injectable, InjectionToken} from '@angular/core';
          import * as Foo from 'foo';

          export const TOKEN = new InjectionToken<Foo>('Foo');

          @Injectable()
          export class MyService {
            constructor(@Inject(TOKEN) foo: Foo) {}
          }
       "#,
    );

    env.drive_main();
    let js = trim(&env.get_contents("test.js"));
    assert!(js.contains("i0.ɵɵinject(TOKEN)"));
    assert!(set_class_metadata_reg_exp("type: undefined").is_match(&js));
}

#[test]
fn namespace_support_should_error_for_namespace_import_as_parameter_type_used_for_di() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "/node_modules/foo/index.d.ts",
        r#"
          export = Foo;
          declare class Foo {}
          declare namespace Foo {}
        "#,
    );
    env.write(
        "test.ts",
        r#"
          import {Injectable} from '@angular/core';
          import * as Foo from 'foo';

          @Injectable()
          export class MyService {
            constructor(foo: Foo) {}
          }
       "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "{diags:#?}");
    assert_eq!(diags[0].related_information.len(), 2);
    assert_eq!(
        diags[0].related_information[0].message_text,
        "This type corresponds with a namespace, which cannot be used as injection token."
    );
    assert_eq!(
        diags[0].related_information[1].message_text,
        "The namespace import occurs here."
    );
}

#[test]
fn should_use_undefined_in_set_class_metadata_if_types_cannot_be_represented_as_values() {
    let mut env = setup_env();
    env.write("types.ts", "export type MyType = Map<any, any>;");
    env.write(
        "test.ts",
        r#"
      import {Component, Inject} from '@angular/core';
      import {MyType} from './types';

      @Component({
        selector: 'some-comp',
        template: '...',
      })
      export class SomeComp {
        constructor(@Inject('arg-token') arg: MyType) {}
      }
    "#,
    );
    env.drive_main();
    let js = trim(&env.get_contents("test.js"));
    assert!(!js.contains("import { MyType } from './types';"));
    assert!(set_class_metadata_reg_exp("type: undefined").is_match(&js));
}

#[test]
fn should_use_undefined_in_set_class_metadata_for_const_enums() {
    let mut env = setup_env();
    env.write("keycodes.ts", "export const enum KeyCodes {A, B};");
    env.write(
        "test.ts",
        r#"
        import {Component, Inject} from '@angular/core';
        import {KeyCodes} from './keycodes';

        @Component({
          selector: 'some-comp',
          template: '...',
        })
        export class SomeComp {
          constructor(@Inject('arg-token') arg: KeyCodes) {}
        }
      "#,
    );
    env.drive_main();
    let js = trim(&env.get_contents("test.js"));
    assert!(!js.contains("import { KeyCodes } from './keycodes';"));
    assert!(set_class_metadata_reg_exp("type: undefined").is_match(&js));
}

#[test]
fn should_preserve_types_of_non_const_enums_in_set_class_metadata() {
    let mut env = setup_env();
    env.write("keycodes.ts", "export enum KeyCodes {A, B};");
    env.write(
        "test.ts",
        r#"
        import {Component, Inject} from '@angular/core';
        import {KeyCodes} from './keycodes';

        @Component({
          selector: 'some-comp',
          template: '...',
        })
        export class SomeComp {
          constructor(@Inject('arg-token') arg: KeyCodes) {}
        }
      "#,
    );
    env.drive_main();
    let js = trim(&env.get_contents("test.js"));
    assert!(set_class_metadata_reg_exp(r"type: (?:i1\.KeyCodes|KeyCodes)").is_match(&js));
}

#[test]
fn should_use_undefined_in_set_class_metadata_if_types_originate_from_type_only_imports() {
    let mut env = setup_env();
    env.write(
        "types.ts",
        "export default class {}\nexport class TypeOnlyOne {}\nexport class TypeOnlyTwo {}",
    );
    env.write(
        "test.ts",
        r#"
           import {Component, Inject} from '@angular/core';
           import type DefaultImport from './types';
           import type {TypeOnlyOne} from './types';
           import {type TypeOnlyTwo} from './types';
           import type * as types from './types';

           @Component({
             selector: 'some-comp',
             template: '...',
           })
           export class SomeComp {
             constructor(
               @Inject('token') namedImport: TypeOnlyOne,
               @Inject('token') defaultImport: DefaultImport,
               @Inject('token') namespacedImport: types.TypeOnlyOne,
               @Inject('token') typeOnlySpecifier: TypeOnlyTwo,
             ) {}
           }
        "#,
    );
    env.drive_main();
    let js = trim(&env.get_contents("test.js"));
    assert!(!js.contains("./types"));
    assert!(!js.contains("DefaultImport"));
    assert!(!js.contains("TypeOnlyOne"));
    assert!(!js.contains("TypeOnlyTwo"));
    assert!(set_class_metadata_reg_exp("type: undefined").is_match(&js));
}

#[test]
fn should_not_throw_in_case_whitespaces_and_html_comments_are_present_inside_ng_content() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'cmp-a',
            template: `
              <ng-content>
                <!-- Some comments -->
              </ng-content>
            `,
          })
          class CmpA {}
       "#,
    );
    assert!(env.drive_diagnostics().is_empty());
}

#[test]
fn should_compile_a_template_using_multiple_directives_with_the_same_selector() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
      import {Component, Directive, NgModule} from '@angular/core';

      @Directive({
        selector: '[test]',
        standalone: false,
      })
      class DirA {}

      @Directive({
        selector: '[test]',
        standalone: false,
      })
      class DirB {}

      @Component({
        template: '<div test></div>',
        standalone: false,
      })
      class Cmp {}

      @NgModule({
        declarations: [Cmp, DirA, DirB],
      })
      class Module {}
  "#,
    );
    env.drive_main();
    assert!(Regex::new(r"dependencies: \[DirA,\s+DirB\]")
        .unwrap()
        .is_match(&env.get_contents("test.js")));
}

#[test]
fn cycle_detection_should_detect_simple_cycle_and_use_remote_component_scoping() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component, NgModule} from '@angular/core';
        import {NormalComponent} from './cyclic';

        @Component({
          selector: 'cyclic-component',
          template: 'Importing this causes a cycle',
          standalone: false,
        })
        export class CyclicComponent {}

        @NgModule({
          declarations: [NormalComponent, CyclicComponent],
        })
        export class Module {}
      "#,
    );
    env.write(
        "cyclic.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'normal-component',
          template: '<cyclic-component></cyclic-component>',
          standalone: false,
        })
        export class NormalComponent {}
      "#,
    );

    env.drive_main();
    let js_contents = env.get_contents("test.js");
    assert!(
        Regex::new(r"i\d\.ɵɵsetComponentScope\(NormalComponent,\s+\[CyclicComponent\],\s+\[\]\)")
            .unwrap()
            .is_match(&js_contents),
        "{js_contents}"
    );
    assert!(!js_contents.contains("/*__PURE__*/ i0.ɵɵsetComponentScope"));
}

#[test]
fn cycle_detection_should_detect_cycle_added_entirely_during_compilation() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {NgModule} from '@angular/core';
        import {ACmp} from './a';
        import {BCmp} from './b';

        @NgModule({declarations: [ACmp, BCmp]})
        export class Module {}
      "#,
    );
    env.write(
        "a.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'a-cmp',
          template: '<b-cmp></b-cmp>',
          standalone: false,
        })
        export class ACmp {}
      "#,
    );
    env.write(
        "b.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'b-cmp',
          template: '<a-cmp></a-cmp>',
          standalone: false,
        })
        export class BCmp {}
      "#,
    );
    env.drive_main();
    let a_js = env.get_contents("a.js");
    let b_js = env.get_contents("b.js");
    assert!(Regex::new(r#"import \* as i\d? from "\./b""#).unwrap().is_match(&a_js));
    assert!(!Regex::new(r#"import \* as i\d? from "\./a""#).unwrap().is_match(&b_js));
}

#[test]
fn cycle_detection_should_not_detect_potential_cycle_if_it_does_not_actually_happen() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {NgModule} from '@angular/core';
        import {ACmp} from './a';
        import {BCmp} from './b';

        @NgModule({declarations: [ACmp, BCmp]})
        export class Module {}
      "#,
    );
    env.write(
        "a.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'a-cmp',
          template: '<b-cmp></b-cmp>',
          standalone: false,
        })
        export class ACmp {}
      "#,
    );
    env.write(
        "b.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'b-cmp',
          template: 'does not use a-cmp',
          standalone: false,
        })
        export class BCmp {}
      "#,
    );
    env.drive_main();
    assert!(!env.get_contents("test.js").contains("setComponentScope"));
}

#[test]
fn cycle_detection_should_not_consider_type_only_import_clauses() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {NgModule} from '@angular/core';
        import {ACmp} from './a';
        import {BCmp} from './b';

        @NgModule({declarations: [ACmp, BCmp]})
        export class Module {}
      "#,
    );
    env.write(
        "a.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'a-cmp',
          template: '<b-cmp></b-cmp>',
          standalone: false,
        })
        export class ACmp {}
      "#,
    );
    env.write(
        "b.ts",
        r#"
        import {Component} from '@angular/core';
        import type {ACmp} from './a';

        @Component({
          selector: 'b-cmp',
          template: 'does not use a-cmp',
          standalone: false,
        })
        export class BCmp {
          a!: ACmp;
        }
      "#,
    );
    env.drive_main();
    assert!(!env.get_contents("test.js").contains("setComponentScope"));
}

#[test]
fn cycle_detection_should_not_consider_import_clauses_where_all_specifiers_are_type_only() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
              import {NgModule} from '@angular/core';
              import {SharedOne, SharedTwo} from './shared';
              import {CyclicCmp} from './cyclic';

              @NgModule({declarations: [SharedOne, SharedTwo, CyclicCmp]})
              export class Module {}
            "#,
    );
    env.write(
        "shared.ts",
        r#"
              import {Component} from '@angular/core';

              @Component({
                selector: 'shared-one-cmp',
                template: '<cyclic-cmp></cyclic-cmp>',
                standalone: false,
              })
              export class SharedOne {}

              @Component({
                selector: 'shared-two-cmp',
                template: '<cyclic-cmp></cyclic-cmp>',
                standalone: false,
              })
              export class SharedTwo {}
            "#,
    );
    env.write(
        "cyclic.ts",
        r#"
              import {Component} from '@angular/core';
              import {type SharedOne, type SharedTwo} from './shared';

              @Component({
                selector: 'cyclic-cmp',
                template: 'does not use shared components',
                standalone: false,
              })
              export class CyclicCmp {
                one!: SharedOne;
                two!: SharedTwo;
              }
            "#,
    );
    env.drive_main();
    assert!(!env.get_contents("test.js").contains("setComponentScope"));
}

#[test]
fn cycle_detection_should_only_pass_components_actually_used_to_set_component_scope() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, NgModule} from '@angular/core';
          import {NormalComponent} from './cyclic';
          import {OtherComponent} from './other';

          @Component({
            selector: 'cyclic-component',
            template: 'Importing this causes a cycle',
            standalone: false,
          })
          export class CyclicComponent {}

          @NgModule({
            declarations: [NormalComponent, CyclicComponent, OtherComponent],
          })
          export class Module {}
        "#,
    );
    env.write(
        "cyclic.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'normal-component',
            template: '<cyclic-component></cyclic-component>',
            standalone: false,
          })
          export class NormalComponent {}
        "#,
    );
    env.write(
        "other.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'other-component',
            template: 'An unused other component',
            standalone: false,
          })
          export class OtherComponent {}
        "#,
    );
    env.drive_main();
    assert!(
        !Regex::new(r"i\d\.ɵɵsetComponentScope\([^)]*OtherComponent[^)]*\)")
            .unwrap()
            .is_match(&env.get_contents("test.js"))
    );
}

#[test]
fn cycle_detection_should_detect_simple_cycle_and_fatally_error_if_doing_partial_compilation() {
    let mut env = setup_env();
    env.tsconfig(json!({ "compilationMode": "partial" }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component, NgModule} from '@angular/core';
        import {NormalComponent} from './cyclic';

        @Component({
          selector: 'cyclic-component',
          template: 'Importing this causes a cycle',
          standalone: false,
        })
        export class CyclicComponent {}

        @NgModule({
          declarations: [NormalComponent, CyclicComponent],
        })
        export class Module {}
      "#,
    );
    env.write(
        "cyclic.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'normal-component',
          template: '<cyclic-component></cyclic-component>',
          standalone: false,
        })
        export class NormalComponent {}
      "#,
    );

    let diagnostics = env.drive_diagnostics();
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].code, ng_error_code(ErrorCode::ImportCycleDetected));
    assert!(
        diagnostics[0].flatten_message().contains(
            "One or more import cycles would need to be created to compile this component, which is not supported by the current compiler configuration."
        )
    );
    assert_eq!(
        diagnostics[0]
            .related_information
            .iter()
            .map(|r| r.message_text.as_str())
            .collect::<Vec<_>>(),
        vec![
            "The component 'CyclicComponent' is used in the template but importing it would create a cycle: /cyclic.ts -> /test.ts -> /cyclic.ts"
        ]
    );
}

#[test]
fn local_refs_should_generate_error_when_unresolved_export_as() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            template: '<div #ref="unknownTarget"></div>',
          })
          export class TestCmp {}
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "{diags:#?}");
    assert!(diags[0]
        .flatten_message()
        .contains("No directive found with exportAs 'unknownTarget'."));
}

#[test]
fn diagnostic_guide_links_should_add_error_guide_links_only_to_diagnostics_that_have_guides() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template: '<not-known>{{value | missingPipe}}</not-known>',
          })
          export class Cmp {
            value = '';
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    let schema_diag = diags
        .iter()
        .find(|d| d.code == ng_error_code(ErrorCode::SchemaInvalidElement))
        .expect("schemaDiag");
    assert!(schema_diag
        .flatten_message()
        .contains(&format!("Find more at {ERROR_DETAILS_PAGE_BASE_URL}/NG8001")));

    let pipe_diag = diags
        .iter()
        .find(|d| d.code == ng_error_code(ErrorCode::MissingPipe))
        .expect("pipeDiag");
    assert!(!pipe_diag.flatten_message().contains("Find more at"));
}

#[test]
fn diagnostic_guide_links_should_add_error_guide_link_to_multiple_component_match_diagnostics() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: '[stroked-button]',
            template: '',
          })
          export class StrokedBtn {}

          @Component({
            selector: '[raised-button]',
            template: '',
          })
          export class RaisedBtn {}

          @Component({
            selector: 'test-cmp',
            template: '<button stroked-button raised-button></button>',
            imports: [StrokedBtn, RaisedBtn],
          })
          export class Cmp {}
        "#,
    );

    let diags = env.drive_diagnostics();
    let diag = diags
        .iter()
        .find(|d| d.code == ng_error_code(ErrorCode::MultipleMatchingComponents))
        .expect("multipleComponentsDiag");
    assert!(diag
        .flatten_message()
        .contains(&format!("Find more at {ERROR_DETAILS_PAGE_BASE_URL}/NG8023")));
}

#[test]
fn multiple_local_refs_should_not_throw_for_all_cases() {
    let cases = [
        "<div #ref></div><div #ref></div>",
        "<ng-container><div #ref></div></ng-container><div #ref></div>",
        "<ng-template><div #ref></div></ng-template><div #ref></div>",
        r#"<div *ngIf="visible" #ref></div><div #ref></div>"#,
        r#"<div *ngFor="let item of items" #ref></div><div #ref></div>"#,
    ];
    for (idx, template) in cases.iter().enumerate() {
        let mut env = setup_env();
        env.write(
            "test.ts",
            &format!(
                r#"
      import {{Component, NgModule}} from '@angular/core';

      @Component({{
        selector: 'my-cmp',
        template: `{template}`,
        standalone: false,
      }})
      class Cmp {{}}

      @NgModule({{declarations: [Cmp]}})
      class Module {{}}
    "#
            ),
        );
        let errors = env.drive_diagnostics();
        assert!(errors.is_empty(), "Case {idx} failed: {errors:#?}");
    }
}

#[test]
fn should_wrap_inputs_and_outputs_keys_if_they_contain_unsafe_characters() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
      import {Directive, Input} from '@angular/core';

      @Directive({
        selector: '[somedir]',
        inputs: ['track-type', 'track-name', 'inputTrackName', 'src.xl'],
        outputs: ['output-track-type', 'output-track-name', 'outputTrackName', 'output.event']
      })
      export class SomeDir {
        @Input('track-type') trackType!: string;
        @Input('track-name') trackName!: string;
      }
    "#,
    );
    env.drive_main();
    let expected = trim(
        r#"
      inputs: {
        "track-type": "track-type",
        "track-name": "track-name",
        inputTrackName: "inputTrackName",
        "src.xl": "src.xl",
        trackType: [0, "track-type", "trackType"],
        trackName: [0, "track-name", "trackName"]
      },
      outputs: {
        "output-track-type": "output-track-type",
        "output-track-name": "output-track-name",
        outputTrackName: "outputTrackName",
        "output.event": "output.event"
      }
    "#,
    );
    assert!(trim(&env.get_contents("test.js")).contains(&expected));
}

#[test]
fn should_generate_correct_declaration_for_class_members_decorated_with_input() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Directive, Input} from '@angular/core';

        @Directive({
          selector: '[dir]',
          standalone: false,
        })
        export class TestDir {
          @Input() noArgs: any;
          @Input('aliasedStringArg') stringArg: any;
          @Input({required: true}) requiredNoAlias: any;
          @Input({alias: 'aliasedRequiredWithAlias', required: true}) requiredWithAlias: any;
        }
      "#,
    );
    env.drive_main();
    let dts = trim(&env.get_contents("test.d.ts"));
    assert!(dts.contains(
        r#"static ɵdir: i0.ɵɵDirectiveDeclaration<TestDir, "[dir]", never, { "noArgs": { "alias": "noArgs"; "required": false; }; "stringArg": { "alias": "aliasedStringArg"; "required": false; }; "requiredNoAlias": { "alias": "requiredNoAlias"; "required": true; }; "requiredWithAlias": { "alias": "aliasedRequiredWithAlias"; "required": true; }; }, {}, never, never, false, never>;"#
    ));
}

#[test]
fn should_generate_correct_declaration_for_directives_using_inputs_array() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Directive} from '@angular/core';

        @Directive({
          selector: '[dir]',
          inputs: [
            'plain',
            'withAlias: aliasedWithAlias',
            {name: 'plainLiteral'},
            {name: 'aliasedLiteral', alias: 'alisedLiteralAlias'},
            {name: 'requiredLiteral', required: true},
            {name: 'requiredAlisedLiteral', alias: 'requiredAlisedLiteralAlias', required: true}
          ],
          standalone: false,
        })
        export class TestDir {
          plainLiteral: any;
          aliasedLiteral: any;
          requiredLiteral: any;
          requiredAlisedLiteral: any;
        }
      "#,
    );
    env.drive_main();
    let dts = trim(&env.get_contents("test.d.ts"));
    assert!(dts.contains(
        r#"static ɵdir: i0.ɵɵDirectiveDeclaration<TestDir, "[dir]", never, { "plain": { "alias": "plain"; "required": false; }; "withAlias": { "alias": "aliasedWithAlias"; "required": false; }; "plainLiteral": { "alias": "plainLiteral"; "required": false; }; "aliasedLiteral": { "alias": "alisedLiteralAlias"; "required": false; }; "requiredLiteral": { "alias": "requiredLiteral"; "required": true; }; "requiredAlisedLiteral": { "alias": "requiredAlisedLiteralAlias"; "required": true; }; }, {}, never, never, false, never>;"#
    ));
}

fn verify_ngmodule_invalid_error(
    env: &mut NgtscTestEnvironment,
    code: ErrorCode,
    expected_msg: &str,
) {
    let errors = env.drive_diagnostics();
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert_eq!(errors[0].code, ng_error_code(code));
    let mut full = errors[0].flatten_message();
    for rel in &errors[0].related_information {
        full.push(' ');
        full.push_str(&rel.message_text);
    }
    assert!(trim(&full).contains(expected_msg), "{full}");
}

#[test]
fn ngmodule_invalid_import_should_provide_hint_when_from_node_modules() {
    let mut env = setup_env();
    env.write("node_modules/external/index.d.ts", "export declare class NotAModule {}");
    env.write(
        "test.ts",
        r#"
          import {NgModule} from '@angular/core';
          import {NotAModule} from 'external';

          @NgModule({
            imports: [NotAModule],
          })
          export class Module {}
        "#,
    );
    verify_ngmodule_invalid_error(
        &mut env,
        ErrorCode::NgModuleInvalidImport,
        "This likely means that the library (external) which declares NotAModule is not compatible with Angular Ivy.",
    );
}

#[test]
fn ngmodule_invalid_import_should_provide_hint_when_from_local_library() {
    let mut env = setup_env();
    env.write("libs/external/index.d.ts", "export declare class NotAModule {}");
    env.write(
        "test.ts",
        r#"
          import {NgModule} from '@angular/core';
          import {NotAModule} from './libs/external';

          @NgModule({
            imports: [NotAModule],
          })
          export class Module {}
        "#,
    );
    verify_ngmodule_invalid_error(
        &mut env,
        ErrorCode::NgModuleInvalidImport,
        "This likely means that the dependency which declares NotAModule is not compatible with Angular Ivy.",
    );
}

#[test]
fn ngmodule_invalid_import_should_provide_hint_when_in_current_program() {
    let mut env = setup_env();
    env.write("invalid.ts", "export class NotAModule {}");
    env.write(
        "test.ts",
        r#"
          import {NgModule} from '@angular/core';
          import {NotAModule} from './invalid';

          @NgModule({
            imports: [NotAModule],
          })
          export class Module {}
        "#,
    );
    verify_ngmodule_invalid_error(
        &mut env,
        ErrorCode::NgModuleInvalidImport,
        "Is it missing an @NgModule annotation?",
    );
}

#[test]
fn ngmodule_invalid_import_should_report_if_ngmodule_imports_itself() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {NgModule} from '@angular/core';

          @NgModule({imports: [MyModule]})
          export class MyModule {}
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].flatten_message(), r#"NgModule "import" field contains a cycle"#);
}

#[test]
fn ngmodule_invalid_import_should_report_if_ngmodule_exports_itself() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {NgModule} from '@angular/core';

          @NgModule({exports: [MyModule]})
          export class MyModule {}
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].flatten_message(), r#"NgModule "export" field contains a cycle"#);
}

#[test]
fn ngmodule_invalid_import_should_report_if_ngmodule_imports_itself_transitively() {
    let mut env = setup_env();
    env.write(
        "dep-2.ts",
        r#"
          import {NgModule} from '@angular/core';
          import {MyModule} from './test';

          @NgModule({imports: [MyModule]})
          export class DepModule2 {}
        "#,
    );
    env.write(
        "dep.ts",
        r#"
          import {NgModule} from '@angular/core';
          import {DepModule2} from './dep-2';

          @NgModule({imports: [DepModule2]})
          export class DepModule {}
        "#,
    );
    env.write(
        "test.ts",
        r#"
          import {NgModule} from '@angular/core';
          import {DepModule} from './dep';

          @NgModule({imports: [DepModule]})
          export class MyModule {}
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 3, "{diags:#?}");
    assert!(diags
        .iter()
        .any(|d| d.flatten_message() == r#"NgModule "import" field contains a cycle"#));
}

#[test]
fn ngmodule_invalid_import_should_report_if_ngmodule_imports_itself_via_forward_ref() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {NgModule, forwardRef} from '@angular/core';

          @NgModule({imports: [forwardRef(() => MyModule)]})
          export class DepModule {}

          @NgModule({imports: [DepModule]})
          export class MyModule {}
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2, "{diags:#?}");
    assert_eq!(
        diags[0].flatten_message(),
        "This import contains errors, which may affect components that depend on this NgModule."
    );
    assert_eq!(diags[1].flatten_message(), r#"NgModule "import" field contains a cycle"#);
}

#[test]
fn ngmodule_invalid_import_should_report_if_ngmodule_imports_itself_via_nested_forward_ref() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {NgModule, forwardRef} from '@angular/core';

          @NgModule({imports: [forwardRef(() => ModB)]})
          class ModA {}

          @NgModule({imports: [forwardRef(() => ModC)]})
          class ModB {}

          @NgModule({imports: [ModB]})
          class ModC {}
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 3, "{diags:#?}");
    assert_eq!(diags[2].flatten_message(), r#"NgModule "import" field contains a cycle"#);
}

#[test]
fn external_directives_should_not_emit_multiple_references_to_the_same_directive() {
    let mut env = setup_env();
    env.write(
        "node_modules/external/index.d.ts",
        r#"
        import {ɵɵDirectiveDeclaration, ɵɵNgModuleDeclaration} from '@angular/core';

        export declare class ExternalDir {
          static ɵdir: ɵɵDirectiveDeclaration<ExternalDir, '[test]', never, never, never, never>;
        }

        export declare class ExternalModule {
          static ɵmod: ɵɵNgModuleDeclaration<ExternalModule, [typeof ExternalDir], never, [typeof ExternalDir]>;
        }
      "#,
    );
    env.write(
        "test.ts",
        r#"
        import {Component, NgModule} from '@angular/core';
        import {ExternalModule} from 'external';

        @Component({
          template: '<div test></div>',
          standalone: false,
        })
        class Cmp {}

        @NgModule({
          declarations: [Cmp],
          imports: [ExternalModule, ExternalModule],
        })
        class Module {}
      "#,
    );
    env.drive_main();
    assert!(env.get_contents("test.js").contains("dependencies: [i1.ExternalDir]"));
}

#[test]
fn external_directives_should_import_directives_by_their_external_name() {
    let mut env = setup_env();
    env.write(
        "node_modules/external/index.d.ts",
        r#"
        import {ɵɵDirectiveDeclaration, ɵɵNgModuleDeclaration} from '@angular/core';
        import {InternalDir} from './internal';

        export {InternalDir as ExternalDir} from './internal';

        export declare class ExternalModule {
          static ɵmod: ɵɵNgModuleDeclaration<ExternalModule, [typeof InternalDir], never, [typeof InternalDir]>;
        }
      "#,
    );
    env.write(
        "node_modules/external/internal.d.ts",
        r#"
        import {ɵɵDirectiveDeclaration} from '@angular/core';
        export declare class InternalDir {
          static ɵdir: ɵɵDirectiveDeclaration<InternalDir, '[test]', never, never, never, never>;
        }
      "#,
    );
    env.write(
        "test.ts",
        r#"
        import {Component, NgModule} from '@angular/core';
        import {ExternalModule} from 'external';

        @Component({
          template: '<div test></div>',
          standalone: false,
        })
        class Cmp {}

        @NgModule({
          declarations: [Cmp],
          imports: [ExternalModule],
        })
        class Module {}
      "#,
    );
    env.drive_main();
    assert!(env.get_contents("test.js").contains("dependencies: [i1.ExternalDir]"));
}

#[test]
fn preanalysis_phase_checks_should_throw_if_component_is_missing_template() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
            import {Component} from '@angular/core';

            @Component({
              selector: 'test',
            })
            export class TestCmp {}
          "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(
        diags[0].flatten_message(),
        "@Component is missing a template. Add either a `template` or `templateUrl`"
    );
    assert_eq!(diags[0].file.unwrap().file_name(), "/test.ts");
}

#[test]
fn preanalysis_phase_checks_should_throw_if_style_urls_is_defined_incorrectly() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
            import {Component} from '@angular/core';

            @Component({
              selector: 'test',
              template: '...',
              // @ts-ignore
              styleUrls: '...'
            })
            export class TestCmp {}
          "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    let msg = diags[0].flatten_message();
    assert!(msg.contains("styleUrls must be an array of strings"));
    assert!(msg.contains("Value is of type 'string'."));
    assert_eq!(diags[0].file.unwrap().file_name(), "/test.ts");
}

#[test]
fn flat_module_indices_should_generate_basic_flat_module_index() {
    let mut env = setup_env();
    env.tsconfig(json!({ "flatModuleOutFile": "flat.js" }), None, None);
    env.write("test.ts", r#"export const TEST = "this is a test";"#);

    env.drive_main();
    assert!(env.get_contents("flat.js").contains("export * from './test';"));
}

#[test]
fn flat_module_indices_should_determine_entrypoint_within_multiple_root_files() {
    let mut env = setup_env();
    env.tsconfig(json!({ "flatModuleOutFile": "flat.js" }), None, None);
    env.write("ignored.ts", r#"export const TEST = "this is ignored";"#);
    env.write("index.ts", r#"export const ENTRY = "this is the entry";"#);

    env.drive_main();
    assert!(env.get_contents("flat.js").contains("export * from './index';"));
}

#[test]
fn flat_module_indices_should_generate_flat_module_with_id() {
    let mut env = setup_env();
    env.tsconfig(json!({
            "flatModuleOutFile": "flat.js",
            "flatModuleId": "@mymodule"
        }), None, None);
    env.write("test.ts", r#"export const TEST = "this is a test";"#);

    env.drive_main();
    assert!(env
        .get_contents("flat.d.ts")
        .contains(r#"/// <amd-module name="@mymodule" />"#));
}

#[test]
fn flat_module_indices_should_generate_proper_flat_module_index_file_when_nested() {
    let mut env = setup_env();
    env.tsconfig(json!({ "flatModuleOutFile": "./public-api/index.js" }), None, None);
    env.write("test.ts", "export const SOME_EXPORT = 'some-export'");
    env.drive_main();
    assert!(env
        .get_contents("./public-api/index.js")
        .contains("export * from '../test';"));
}

#[test]
fn flat_module_indices_should_not_throw_if_flat_module_out_file_is_null() {
    let mut env = setup_env();
    env.tsconfig(json!({ "flatModuleOutFile": null }), None, None);
    env.write("test.ts", "export const SOME_EXPORT = 'some-export'");
    env.drive_main();
}

#[test]
fn flat_module_indices_should_not_produce_flat_module_index_if_flat_module_out_file_is_empty_string() {
    let mut env = setup_env();
    env.tsconfig(json!({ "flatModuleOutFile": "" }), None, None);
    env.write("test.ts", "export const SOME_EXPORT = 'some-export'");
    env.drive_main();
    env.assert_does_not_exist(".js");
    env.assert_does_not_exist(".d.ts");
}

#[test]
fn flat_module_indices_should_report_error_when_no_entrypoint_can_be_determined() {
    let mut env = setup_env();
    env.tsconfig(json!({ "flatModuleOutFile": "flat.js" }), None, None);
    env.write("test.ts", "export class Foo {}");
    env.write("test2.ts", "export class Bar {}");

    let errors = env.drive_diagnostics();
    assert_eq!(errors.len(), 1);
    assert_eq!(
        errors[0].flatten_message(),
        r#"Angular compiler option "flatModuleOutFile" requires one and only one .ts file in the "files" field."#
    );
}

#[test]
fn flat_module_indices_should_report_error_when_visible_directive_is_not_exported() {
    let mut env = setup_env();
    env.tsconfig(json!({ "flatModuleOutFile": "flat.js" }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Directive, NgModule} from '@angular/core';

        @Directive({
          selector: 'test',
          standalone: false,
        })
        class Dir {}

        @NgModule({declarations: [Dir], exports: [Dir]})
        export class Module {}
      "#,
    );
    let errors = env.drive_diagnostics();
    assert_eq!(errors.len(), 1);
    assert_eq!(
        errors[0].flatten_message(),
        "Unsupported private class Dir. This class is visible to consumers via Module -> Dir, but is not exported from the top-level library entrypoint."
    );
    assert_eq!(get_diagnostic_source_code(&errors[0]), "Dir");
}

#[test]
fn flat_module_indices_should_report_error_when_visible_host_directive_is_not_exported() {
    let mut env = setup_env();
    env.tsconfig(json!({ "flatModuleOutFile": "flat.js" }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Directive} from '@angular/core';

        @Directive()
        class HostDir {}

        @Directive({selector: 'test', hostDirectives: [HostDir]})
        export class Dir {}
      "#,
    );
    let errors = env.drive_diagnostics();
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].code, ng_error_code(ErrorCode::SymbolNotExported));
}

#[test]
fn flat_module_indices_should_report_error_when_deeply_visible_directive_is_not_exported() {
    let mut env = setup_env();
    env.tsconfig(json!({ "flatModuleOutFile": "flat.js" }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Directive, NgModule} from '@angular/core';

        @Directive({
          selector: 'test',
          standalone: false,
        })
        class Dir {}

        @NgModule({declarations: [Dir], exports: [Dir]})
        class DirModule {}

        @NgModule({exports: [DirModule]})
        export class Module {}
      "#,
    );
    let errors = env.drive_diagnostics();
    assert_eq!(errors.len(), 2);
    assert_eq!(
        errors[0].flatten_message(),
        "Unsupported private class DirModule. This class is visible to consumers via Module -> DirModule, but is not exported from the top-level library entrypoint."
    );
    assert_eq!(
        errors[1].flatten_message(),
        "Unsupported private class Dir. This class is visible to consumers via Module -> DirModule -> Dir, but is not exported from the top-level library entrypoint."
    );
}

#[test]
fn flat_module_indices_should_report_error_when_deeply_visible_module_is_not_exported() {
    let mut env = setup_env();
    env.tsconfig(json!({ "flatModuleOutFile": "flat.js" }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Directive, NgModule} from '@angular/core';

        @Directive({
          selector: 'test',
          standalone: false,
        })
        export class Dir {}

        @NgModule({declarations: [Dir], exports: [Dir]})
        class DirModule {}

        @NgModule({exports: [DirModule]})
        export class Module {}
      "#,
    );
    let errors = env.drive_diagnostics();
    assert_eq!(errors.len(), 1);
    assert_eq!(
        errors[0].flatten_message(),
        "Unsupported private class DirModule. This class is visible to consumers via Module -> DirModule, but is not exported from the top-level library entrypoint."
    );
}

#[test]
fn flat_module_indices_should_not_report_error_when_non_exported_module_is_imported_by_visible_one() {
    let mut env = setup_env();
    env.tsconfig(json!({ "flatModuleOutFile": "flat.js" }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Directive, NgModule} from '@angular/core';

        @Directive({
          selector: 'test',
          standalone: false,
        })
        class Dir {}

        @NgModule({declarations: [Dir], exports: [Dir]})
        class DirModule {}

        @NgModule({imports: [DirModule]})
        export class Module {}
      "#,
    );
    assert!(env.drive_diagnostics().is_empty());
}

#[test]
fn flat_module_indices_should_not_report_error_when_re_exporting_external_symbol() {
    let mut env = setup_env();
    env.tsconfig(json!({ "flatModuleOutFile": "flat.js" }), None, None);
    env.write(
        "test.ts",
        r#"
        import {NgModule} from '@angular/core';
        import {ExternalModule} from 'external';

        @NgModule({exports: [ExternalModule]})
        export class Module {}
      "#,
    );
    env.write(
        "node_modules/external/index.d.ts",
        r#"
        import {ɵɵDirectiveDeclaration, ɵɵNgModuleDeclaration} from '@angular/core';

        export declare class ExternalDir {
          static ɵdir: ɵɵDirectiveDeclaration<ExternalDir, '[test]', never, never, never, never>;
        }

        export declare class ExternalModule {
          static ɵmod: ɵɵNgModuleDeclaration<ExternalModule, [typeof ExternalDir], never, [typeof ExternalDir]>;
        }
      "#,
    );
    assert!(env.drive_diagnostics().is_empty());
}
