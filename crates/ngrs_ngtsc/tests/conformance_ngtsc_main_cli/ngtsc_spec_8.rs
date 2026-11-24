//! 1:1 port of `@angular/compiler-cli/test/ngtsc/ngtsc_spec.ts` (Part 8: lines 11228-11994).

use std::sync::Arc;

use ngrs_ngtsc::core::{CustomTsTransformer, NgCustomTransformers};
use serde_json::json;

use crate::env::NgtscTestEnvironment;

fn setup_env() -> NgtscTestEnvironment {
    let mut env = NgtscTestEnvironment::setup();
    env.tsconfig_default();
    env
}

#[test]
fn injector_def_emit_optimizations_should_not_filter_components_out_of_ngmodule_imports() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, Injectable, NgModule} from '@angular/core';

          @Injectable()
          export class Service {}

          @NgModule({ providers: [Service] })
          export class DepModule {}

          @Component({
            selector: 'standalone-cmp',
            imports: [DepModule],
            template: '',
          })
          export class StandaloneCmp {}

          @NgModule({
            imports: [StandaloneCmp],
            exports: [StandaloneCmp],
          })
          export class Module {}
        "#,
    );
    env.drive_main();
    assert!(env
        .get_contents("test.js")
        .contains("i0.ɵɵdefineInjector({ imports: [StandaloneCmp] })"));
}

#[test]
fn injector_def_emit_optimizations_should_filter_directives_and_pipes_out_of_ngmodule_imports() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Directive, ModuleWithProviders, NgModule, Pipe} from '@angular/core';
          @Directive({standalone: true})
          export class StandaloneDir {}

          @NgModule({})
          export class SubModule {};

          declare function SubModuleWithProviders(): ModuleWithProviders<SubModule>;

          @Pipe({standalone: true, name: 'st'})
          export class StandalonePipe {}

          export const LOCAL_ARRAY = [StandaloneDir, StandalonePipe, SubModule];

          export const ARRAY_WITH_MWP = [StandalonePipe, SubModuleWithProviders()];

          @NgModule({
            imports: [
              StandaloneDir,
              ...LOCAL_ARRAY,
              SubModule,
              SubModuleWithProviders(),
              ARRAY_WITH_MWP,
            ],
          })
          export class Module {}
        "#,
    );
    env.drive_main();
    let no_ws: String = env
        .get_contents("test.js")
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    assert!(
        no_ws.contains(
            "Module.ɵinj=/*@__PURE__*/i0.ɵɵdefineInjector({imports:[SubModule,SubModule,SubModuleWithProviders(),ARRAY_WITH_MWP]});"
        ),
        "{no_ws}"
    );
}

#[test]
fn input_transforms_should_compile_directive_input_with_transform_function() {
    let mut env = setup_env();
    env.write(
        "/test.ts",
        r#"
          import {Directive, Input} from '@angular/core';

          function toNumber(value: boolean | string) { return 1; }

          @Directive({standalone: true})
          export class Dir {
            @Input({transform: toNumber}) value!: number;
          }
        "#,
    );
    env.drive_main();
    assert!(env
        .get_contents("test.js")
        .contains(r#"inputs: { value: [2, "value", "value", toNumber] }"#));
    assert!(env
        .get_contents("test.d.ts")
        .contains("static ngAcceptInputType_value: boolean | string;"));
}

#[test]
fn input_transforms_should_compile_component_input_with_transform_function() {
    let mut env = setup_env();
    env.write(
        "/test.ts",
        r#"
          import {Component, Input} from '@angular/core';

          function toNumber(value: boolean | string) { return 1; }

          @Component({standalone: true, template: 'hello'})
          export class Dir {
            @Input({transform: toNumber}) value!: number;
          }
        "#,
    );
    env.drive_main();
    assert!(env
        .get_contents("test.js")
        .contains(r#"inputs: { value: [2, "value", "value", toNumber] }"#));
    assert!(env
        .get_contents("test.d.ts")
        .contains("static ngAcceptInputType_value: boolean | string;"));
}

#[test]
fn input_transforms_should_compile_input_with_generic_parameter() {
    let mut env = setup_env();
    env.write("types.ts", "export interface GenericWrapper<T> { value: T; }");
    env.write(
        "/test.ts",
        r#"
            import {Directive, Input} from '@angular/core';
            import {GenericWrapper} from './types';

            function toNumber(value: boolean | string | GenericWrapper<string>) { return 1; }

            @Directive({standalone: true})
            export class Dir {
              @Input({transform: toNumber}) value!: number;
            }
          "#,
    );
    env.drive_main();
    let dts = env.get_contents("test.d.ts");
    assert!(env
        .get_contents("test.js")
        .contains(r#"inputs: { value: [2, "value", "value", toNumber] }"#));
    assert!(dts.contains(r#"import * as i1 from "./types""#));
    assert!(dts.contains("static ngAcceptInputType_value: boolean | string | i1.GenericWrapper<string>;"));
}

#[test]
fn input_transforms_should_compile_input_with_nested_generic_parameters() {
    let mut env = setup_env();
    env.write("types.ts", "export interface GenericWrapper<T> { value: T; }");
    env.write("other-types.ts", "export class GenericClass<T> { foo!: T; }");
    env.write(
        "/test.ts",
        r#"
              import {Directive, Input} from '@angular/core';
              import {GenericWrapper} from './types';
              import {GenericClass} from './other-types';

              function toNumber(value: boolean | string | GenericWrapper<GenericClass<string>>) { return 1; }

              @Directive({standalone: true})
              export class Dir {
                @Input({transform: toNumber}) value!: number;
              }
            "#,
    );
    env.drive_main();
    let dts = env.get_contents("test.d.ts");
    assert!(dts.contains(r#"import * as i1 from "./types""#));
    assert!(dts.contains(r#"import * as i2 from "./other-types""#));
    assert!(dts.contains(
        "static ngAcceptInputType_value: boolean | string | i1.GenericWrapper<i2.GenericClass<string>>;"
    ));
}

#[test]
fn input_transforms_should_compile_input_with_external_transform_function() {
    let mut env = setup_env();
    env.write(
        "node_modules/external/index.d.ts",
        r#"
          export interface ExternalObj { foo: boolean; }
          export type ExternalToNumberType = string | boolean | ExternalObj;
          export declare function externalToNumber(val: ExternalToNumberType): number;
        "#,
    );
    env.write(
        "/test.ts",
        r#"
          import {Directive, Input} from '@angular/core';
          import {externalToNumber} from 'external';

          @Directive({standalone: true})
          export class Dir {
            @Input({transform: externalToNumber}) value!: number;
          }
        "#,
    );
    env.drive_main();
    let js = env.get_contents("test.js");
    let dts = env.get_contents("test.d.ts");
    assert!(js.contains("externalToNumber"));
    assert!(js.contains(r#"inputs: { value: [2, "value", "value", externalToNumber] }"#));
    assert!(dts.contains(r#"import * as i1 from "external";"#));
    assert!(dts.contains("static ngAcceptInputType_value: i1.ExternalToNumberType;"));
}

#[test]
fn input_transforms_should_compile_input_with_inline_transform_function() {
    let mut env = setup_env();
    env.write(
        "node_modules/external/index.d.ts",
        r#"
          export interface ExternalObj { foo: boolean; }
          export type ExternalToNumberType = string | boolean | ExternalObj;
        "#,
    );
    env.write(
        "/test.ts",
        r#"
          import {Directive, Input} from '@angular/core';
          import {ExternalToNumberType} from 'external';

          @Directive({standalone: true})
          export class Dir {
            @Input({transform: (value: ExternalToNumberType) => value ? 1 : 0}) value!: number;
          }
        "#,
    );
    env.drive_main();
    let js = env.get_contents("test.js");
    let dts = env.get_contents("test.d.ts");
    assert!(js.contains(r#"inputs: { value: [2, "value", "value", (value) => value ? 1 : 0] }"#));
    assert!(dts.contains(r#"import * as i1 from "external";"#));
    assert!(dts.contains("static ngAcceptInputType_value: i1.ExternalToNumberType;"));
}

#[test]
fn input_transforms_should_compile_input_referencing_imported_function_with_literal_types() {
    let mut env = setup_env();
    env.write(
        "/transforms.ts",
        r#"
          export function toBoolean(value: boolean | '' | 'true' | 'false'): boolean {
            return !!value;
          }
        "#,
    );
    env.write(
        "/test.ts",
        r#"
          import {Directive, Input} from '@angular/core';
          import {toBoolean} from './transforms';

          @Directive({standalone: true})
          export class Dir {
            @Input({transform: toBoolean}) value!: number;
          }
        "#,
    );
    env.drive_main();
    assert!(env
        .get_contents("test.js")
        .contains(r#"inputs: { value: [2, "value", "value", toBoolean] }"#));
    assert!(env
        .get_contents("test.d.ts")
        .contains(r#"static ngAcceptInputType_value: boolean | "" | "true" | "false";"#));
}

#[test]
fn input_transforms_should_compile_directive_input_with_this_typing() {
    let mut env = setup_env();
    env.write(
        "/test.ts",
        r#"
          import {Directive, Input} from '@angular/core';

          function toNumber(this: Dir, value: boolean | string) { return 1; }

          @Directive({standalone: true})
          export class Dir {
            @Input({transform: toNumber}) value!: number;
          }
        "#,
    );
    env.drive_main();
    assert!(env
        .get_contents("test.js")
        .contains(r#"inputs: { value: [2, "value", "value", toNumber] }"#));
    assert!(env
        .get_contents("test.d.ts")
        .contains("static ngAcceptInputType_value: boolean | string;"));
}

#[test]
fn input_transforms_should_treat_only_this_parameter_as_unknown() {
    let mut env = setup_env();
    env.write(
        "/test.ts",
        r#"
          import {Directive, Input} from '@angular/core';

          function toNumber(this: Dir) { return 1; }

          @Directive({standalone: true})
          export class Dir {
            @Input({transform: toNumber}) value!: number;
          }
        "#,
    );
    env.drive_main();
    assert!(env
        .get_contents("test.js")
        .contains(r#"inputs: { value: [2, "value", "value", toNumber] }"#));
    assert!(env
        .get_contents("test.d.ts")
        .contains("static ngAcceptInputType_value: unknown;"));
}

#[test]
fn input_transforms_should_compile_input_using_ambient_type() {
    let mut env = setup_env();
    env.write(
        "node_modules/external/index.d.ts",
        r#"
          import {ElementRef} from '@angular/core';
          export declare function coerceElement(value: HTMLElement | ElementRef<HTMLElement>): HTMLElement;
        "#,
    );
    env.write(
        "/test.ts",
        r#"
          import {Directive, Input} from '@angular/core';
          import {coerceElement} from 'external';

          @Directive({standalone: true})
          export class Dir {
            @Input({transform: coerceElement}) element!: HTMLElement;
          }
        "#,
    );
    env.drive_main();
    assert!(env
        .get_contents("test.js")
        .contains(r#"inputs: { element: [2, "element", "element", coerceElement] }"#));
    assert!(env
        .get_contents("test.d.ts")
        .contains("static ngAcceptInputType_element: HTMLElement | i0.ElementRef<HTMLElement>;"));
}

#[test]
fn input_transforms_should_compile_input_whose_name_needs_to_be_quoted() {
    let mut env = setup_env();
    env.write(
        "/test.ts",
        r#"
          import {Directive, Input} from '@angular/core';

          @Directive({selector: '[dir]'})
          export class Dir {
            @Input({transform: (value: string) => value}) 'aria-label': string = '';
          }
        "#,
    );
    env.drive_main();
    assert!(env
        .get_contents("test.d.ts")
        .contains(r#"static "ngAcceptInputType_aria-label": string;"#));
}

#[test]
fn input_transforms_should_compile_input_in_inputs_array_referenced_via_constant() {
    let mut env = setup_env();
    env.write(
        "/test.ts",
        r#"
          import {Directive} from '@angular/core';

          const INPUT_CONFIG = {
            name: 'value',
            transform: (value: boolean | string) => 1,
          };

          @Directive({
            selector: '[dir]',
            inputs: [INPUT_CONFIG],
          })
          export class Dir {
            value!: number;
          }
        "#,
    );
    env.drive_main();
    assert!(env
        .get_contents("test.js")
        .contains(r#"inputs: { value: [2, "value", "value", (value) => 1] }"#));
    assert!(env
        .get_contents("test.d.ts")
        .contains("static ngAcceptInputType_value: boolean | string;"));
}

#[test]
fn debug_info_forbid_orphan_rendering_tests() {
    // 1 & 2: forbidOrphanComponents: true
    for _ in 0..2 {
        let mut env = setup_env();
        env.write(
            "tsconfig.json",
            &serde_json::to_string_pretty(&json!({
                "extends": "./tsconfig-base.json",
                "angularCompilerOptions": { "forbidOrphanComponents": true }
            }))
            .unwrap(),
        );
        env.write(
            "test.ts",
            r#"
            import {Component} from '@angular/core';
            @Component({ template: '...' })
            export class Comp {}
            "#,
        );
        env.drive_main();
        assert!(env
            .get_contents("test.js")
            .contains("forbidOrphanRendering: true"));
    }
    // 3: not set
    {
        let mut env = setup_env();
        env.write(
            "test.ts",
            r#"
          import {Component} from '@angular/core';
          @Component({ template: '...' })
          export class Comp {}
      "#,
        );
        env.drive_main();
        assert!(!env
            .get_contents("test.js")
            .contains("forbidOrphanRendering:"));
    }
}

#[test]
fn tsickle_compatibility_should_preserve_fileoverview_comments() {
    let mut env = setup_env();
    env.tsconfig(json!({ "annotateForClosureCompiler": true }), None, None);
    env.write(
        "test.ts",
        r#"
          // type-only import that will be elided.
          import {SimpleChanges} from '@angular/core';

          export class X {
            p: SimpleChanges = null!;
          }
        "#,
    );

    let fake_tsickle_transform: CustomTsTransformer = Arc::new(|sf, ctx| {
        let factory = ctx.factory.as_node_factory();
        let not_emitted = ctx.new_not_emitted_statement(sf.as_node());
        ctx.add_synthetic_leading_comment(
            not_emitted,
            tsrs_ast::Kind::MultiLineCommentTrivia,
            "*\n * @fileoverview Closure comment\n * @suppress bla1\n * @suppress bla2\n",
            true,
        );
        let mut stmts = vec![not_emitted];
        stmts.extend_from_slice(sf.statements().nodes());
        let list = factory.new_node_list(stmts);
        factory
            .update_source_file(sf.as_node(), list, sf.end_of_file_token)
            .as_source_file_p()
    });

    env.drive_main_with_transformers(NgCustomTransformers {
        before_ts: vec![fake_tsickle_transform],
        after_ts: Vec::new(),
    });
    assert!(
        env.get_contents("test.js")
            .contains("* @fileoverview Closure comment"),
        "{}",
        env.get_contents("test.js")
    );
}

#[test]
fn standalone_by_default_opt_out_tests() {
    let standalone_by_default_src = r#"
            import {Directive, Component, Pipe, NgModule} from '@angular/core';

            @Directive()
            export class TestDir {}

            @Component({template: ''})
            export class TestComp {}

            @Pipe({name: 'test'})
            export class TestPipe {}

            @NgModule({
              declarations: [TestDir, TestComp, TestPipe]
            })
            export class TestModule {}
          "#;

    // 1. Default
    {
        let mut env = setup_env();
        env.write("/test.ts", standalone_by_default_src);
        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 3, "{diags:#?}");
        assert!(diags[0]
            .flatten_message()
            .contains("Directive TestDir is standalone, and cannot be declared in an NgModule."));
        assert!(diags[1]
            .flatten_message()
            .contains("Component TestComp is standalone, and cannot be declared in an NgModule."));
        assert!(diags[2]
            .flatten_message()
            .contains("Pipe TestPipe is standalone, and cannot be declared in an NgModule."));
    }
    // 2. v19 pre-release
    {
        let mut env = setup_env();
        env.tsconfig(json!({ "_angularCoreVersion": "19.1.0-next.0" }), None, None);
        env.write("/test.ts", standalone_by_default_src);
        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 3, "{diags:#?}");
    }
    // 3. v18.2.10 disables standalone by default
    {
        let mut env = setup_env();
        env.tsconfig(json!({ "_angularCoreVersion": "18.2.10" }), None, None);
        env.write(
            "/test.ts",
            r#"
            import {Directive, Component, Pipe, NgModule} from '@angular/core';

            @Directive()
            export class TestDir {}

            @Component({template: ''})
            export class TestComp {}

            @Pipe({name: 'test'})
            export class TestPipe {}

            @NgModule({
              imports: [TestDir, TestComp, TestPipe]
            })
            export class TestModule {}
          "#,
        );
        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 3, "{diags:#?}");
        assert!(diags[0]
            .flatten_message()
            .contains("The directive 'TestDir' appears in 'imports', but is not standalone"));
        assert!(diags[1]
            .flatten_message()
            .contains("The component 'TestComp' appears in 'imports', but is not standalone"));
        assert!(diags[2]
            .flatten_message()
            .contains("The pipe 'TestPipe' appears in 'imports', but is not standalone"));
    }
    // 4. Not recurse when non-standalone component is both declared and imported
    {
        let mut env = setup_env();
        env.write(
            "/test.ts",
            r#"
            import {Component, NgModule} from '@angular/core';

            @Component({standalone: false, template: ''})
            export class TestComp {}

            @NgModule({
              declarations: [TestComp],
              imports: [TestComp],
            })
            export class TestModule {}
          "#,
        );
        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "{diags:#?}");
        assert!(diags[0]
            .flatten_message()
            .contains("The component 'TestComp' appears in 'imports', but is not standalone"));
    }
}
