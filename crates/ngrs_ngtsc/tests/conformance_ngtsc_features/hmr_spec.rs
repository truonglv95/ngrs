//! 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/hmr_spec.ts` (all 28 `it(...)` cases).

use std::rc::Rc;
use std::sync::Arc;

use ngrs_ngtsc::core::{CustomTsTransformer, NgCompiler, NgCompilerHost, NgCompilerOptions, NgCustomTransformers};
use ngrs_ngtsc::file_system::set_file_system;
use ngrs_ngtsc::reflection::ClassDeclaration;
use serde_json::{Value as JsonValue, json};
use tsrs_ast::{
    ModifierFlags, Node, NodeVisitorHooks, SourceFile, TokenFlags, is_class_declaration,
    new_node_visitor,
};
use tsrs_core::{CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate};
use tsrs_printer::EmitContext;

use crate::test_env::{NgtscTestEnvironment, TestEnvOptions};

fn setup() -> NgtscTestEnvironment {
    let env = NgtscTestEnvironment::setup(TestEnvOptions::default());
    env.tsconfig(json!({}));
    env
}

fn enable_hmr(
    env: &NgtscTestEnvironment,
    additional_angular_options: JsonValue,
    additional_compiler_options: Option<JsonValue>,
) {
    let mut ng_opts = serde_json::Map::new();
    ng_opts.insert("_enableHmr".to_owned(), json!(true));
    if let JsonValue::Object(map) = additional_angular_options {
        for (k, v) in map {
            ng_opts.insert(k, v);
        }
    }
    let mut root = serde_json::Map::new();
    root.insert("extends".to_owned(), json!("./tsconfig-base.json"));
    if let Some(JsonValue::Object(map)) = additional_compiler_options {
        for (k, v) in map {
            root.insert(k, v);
        }
    }
    root.insert("angularCompilerOptions".to_owned(), JsonValue::Object(ng_opts));
    env.write(
        "tsconfig.json",
        &serde_json::to_string_pretty(&JsonValue::Object(root)).unwrap(),
    );
}

#[test]
fn should_not_generate_an_hmr_code_by_default() {
    let env = setup();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            selector: 'cmp',
            template: 'hello',
          })
          export class Cmp {}
        ",
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    let hmr_contents = env.drive_hmr("test.ts", "Cmp");
    assert!(!js_contents.contains("import.meta.hot"), "{js_contents}");
    assert!(!js_contents.contains("replaceMetadata"), "{js_contents}");
    assert!(hmr_contents.is_none(), "{hmr_contents:?}");
}

#[test]
fn should_generate_an_hmr_initializer_and_update_code_when_enabled() {
    let env = setup();
    enable_hmr(&env, json!({}), None);
    env.write(
        "dep.ts",
        r"
          import {Directive, InjectionToken} from '@angular/core';

          export const TOKEN = new InjectionToken<any>('token');

          export function transformValue(value: string) {
            return parseInt(value);
          }

          @Directive({
            selector: '[dep]',
          })
          export class Dep {}
        ",
    );

    env.write(
        "test.ts",
        r"
          import {Component, ViewChild, Input, Inject} from '@angular/core';
          import {Dep, transformValue, TOKEN} from './dep';

          @Component({
            selector: 'cmp',
            template: '<div dep><div>',
            imports: [Dep],
          })
          export class Cmp {
            @ViewChild(Dep) dep: Dep;
            @Input({transform: transformValue}) value: number;
            constructor(@Inject(TOKEN) readonly token: any) {}
          }
        ",
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    let hmr_contents = env.drive_hmr("test.ts", "Cmp").expect("hmr update module");

    assert!(
        js_contents.contains("import * as i0 from \"@angular/core\";")
            || js_contents.contains("import * as i0 from '@angular/core';"),
        "{js_contents}"
    );
    assert!(js_contents.contains("const id = \"test.ts%40Cmp\";"), "{js_contents}");
    assert!(js_contents.contains("function Cmp_HmrLoad(t) {"), "{js_contents}");
    assert!(
        js_contents.contains("i0.ɵɵgetReplaceMetadataURL(id, t, import.meta.url)"),
        "{js_contents}"
    );
    assert!(
        js_contents.contains(
            "i0.ɵɵreplaceMetadata(Cmp, m.default, [i0], [Dep, transformValue, TOKEN, Component, Inject, ViewChild, Input], import.meta, id)"
        ),
        "{js_contents}"
    );
    assert!(js_contents.contains("Cmp_HmrLoad(Date.now());"), "{js_contents}");
    assert!(
        js_contents.contains("import.meta.hot && import.meta.hot.on(\"angular:component-update\"")
            || js_contents.contains("import.meta.hot && import.meta.hot.on('angular:component-update'"),
        "{js_contents}"
    );
    assert!(js_contents.contains("Cmp_HmrLoad(d.timestamp)"), "{js_contents}");

    assert!(
        hmr_contents.contains(
            "export default function Cmp_UpdateMetadata(Cmp, ɵɵnamespaces, Dep, transformValue, TOKEN, Component, Inject, ViewChild, Input) {"
        ),
        "{hmr_contents}"
    );
    assert!(hmr_contents.contains("const ɵhmr0 = ɵɵnamespaces[0];"), "{hmr_contents}");
    assert!(hmr_contents.contains("Cmp.ɵfac = function Cmp_Factory"), "{hmr_contents}");
    assert!(
        hmr_contents.contains("Cmp.ɵcmp = /*@__PURE__*/ ɵhmr0.ɵɵdefineComponent")
            || hmr_contents.contains("Cmp.ɵcmp = ɵhmr0.ɵɵdefineComponent"),
        "{hmr_contents}"
    );
    assert!(hmr_contents.contains("ɵhmr0.ɵsetClassMetadata(Cmp,"), "{hmr_contents}");
    assert!(hmr_contents.contains("ɵhmr0.ɵsetClassDebugInfo(Cmp,"), "{hmr_contents}");
}

#[test]
fn should_generate_an_hmr_initializer_and_update_function_for_a_class_that_depends_on_multiple_namespaces()
{
    let env = setup();
    enable_hmr(&env, json!({}), None);
    env.write(
        "dep.ts",
        r"
          import {Directive, NgModule} from '@angular/core';

          @Directive({
            selector: '[dep]',
          })
          export class Dep {}

          @NgModule({
            imports: [Dep],
            exports: [Dep]
          })
          export class DepModule {}
        ",
    );

    env.write(
        "test.ts",
        r"
          import {Component, ViewChild, Input, Inject} from '@angular/core';
          import {DepModule} from './dep';

          @Component({
            selector: 'cmp',
            template: '<div dep><div>',
            imports: [DepModule],
          })
          export class Cmp {}
        ",
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    let hmr_contents = env.drive_hmr("test.ts", "Cmp").expect("hmr update module");
    assert!(js_contents.contains("import * as i0 from \"@angular/core\";"), "{js_contents}");
    assert!(js_contents.contains("import * as i1 from \"./dep\";"), "{js_contents}");
    assert!(js_contents.contains("const id = \"test.ts%40Cmp\";"), "{js_contents}");
    assert!(js_contents.contains("function Cmp_HmrLoad(t) {"), "{js_contents}");
    assert!(
        js_contents.contains("i0.ɵɵgetReplaceMetadataURL(id, t, import.meta.url)"),
        "{js_contents}"
    );
    assert!(
        js_contents.contains(
            "i0.ɵɵreplaceMetadata(Cmp, m.default, [i0, i1], [DepModule, Component], import.meta, id)"
        ),
        "{js_contents}"
    );
    assert!(js_contents.contains("Cmp_HmrLoad(Date.now());"), "{js_contents}");
    assert!(js_contents.contains("Cmp_HmrLoad(d.timestamp)"), "{js_contents}");

    assert!(
        hmr_contents.contains(
            "export default function Cmp_UpdateMetadata(Cmp, ɵɵnamespaces, DepModule, Component) {"
        ),
        "{hmr_contents}"
    );
    assert!(hmr_contents.contains("const ɵhmr0 = ɵɵnamespaces[0];"), "{hmr_contents}");
    assert!(hmr_contents.contains("const ɵhmr1 = ɵɵnamespaces[1];"), "{hmr_contents}");
    assert!(hmr_contents.contains("Cmp.ɵfac = function Cmp_Factory"), "{hmr_contents}");
    assert!(
        hmr_contents.contains("Cmp.ɵcmp = /*@__PURE__*/ ɵhmr0.ɵɵdefineComponent")
            || hmr_contents.contains("Cmp.ɵcmp = ɵhmr0.ɵɵdefineComponent"),
        "{hmr_contents}"
    );
    assert!(hmr_contents.contains("ɵhmr0.ɵsetClassMetadata(Cmp,"), "{hmr_contents}");
    assert!(hmr_contents.contains("ɵhmr0.ɵsetClassDebugInfo(Cmp,"), "{hmr_contents}");
    assert!(hmr_contents.contains("dependencies: [DepModule, ɵhmr1.Dep]"), "{hmr_contents}");
}

#[test]
fn should_generate_an_hmr_update_function_for_a_component_that_has_embedded_views() {
    let env = setup();
    enable_hmr(&env, json!({}), None);
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            selector: 'cmp',
            template: '@if (true) {hello}',
          })
          export class Cmp {}
        ",
    );

    let hmr_contents = env.drive_hmr("test.ts", "Cmp").expect("hmr update module");

    assert!(
        hmr_contents.contains(
            "export default function Cmp_UpdateMetadata(Cmp, ɵɵnamespaces, Component) {"
        ),
        "{hmr_contents}"
    );
    assert!(
        hmr_contents.contains("function Cmp_Conditional_0_Template(rf, ctx) {"),
        "{hmr_contents}"
    );
    assert!(
        hmr_contents.contains("ɵhmr0.ɵɵconditionalCreate(0, Cmp_Conditional_0_Template, 1, 0);"),
        "{hmr_contents}"
    );
}

#[test]
fn should_generate_an_hmr_update_function_for_a_component_whose_definition_produces_variables() {
    let env = setup();
    enable_hmr(&env, json!({}), None);
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'cmp',
            template: '<ng-content select="header"/><ng-content/>',
          })
          export class Cmp {}
        "#,
    );

    let hmr_contents = env.drive_hmr("test.ts", "Cmp").expect("hmr update module");

    assert!(
        hmr_contents.contains(
            "export default function Cmp_UpdateMetadata(Cmp, ɵɵnamespaces, Component) {"
        ),
        "{hmr_contents}"
    );
    assert!(
        hmr_contents.contains("const _c0 = [[[\"header\"]], \"*\"];"),
        "{hmr_contents}"
    );
    assert!(
        hmr_contents.contains("const _c1 = [\"header\", \"*\"];"),
        "{hmr_contents}"
    );
    assert!(hmr_contents.contains("ngContentSelectors: _c1"), "{hmr_contents}");
    assert!(hmr_contents.contains("ɵhmr0.ɵɵprojectionDef(_c0);"), "{hmr_contents}");
}

#[test]
fn should_not_defer_dependencies_when_hmr_is_enabled() {
    let env = setup();
    enable_hmr(&env, json!({}), None);
    env.write(
        "dep.ts",
        r"
          import {Directive} from '@angular/core';

          @Directive({
            selector: '[dep]',
          })
          export class Dep {}
        ",
    );

    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';
          import {Dep} from './dep';

          @Component({
            selector: 'cmp',
            template: '@defer (on timer(1000)) {<div dep></div>}',
            imports: [Dep],
          })
          export class Cmp {}
        ",
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    let hmr_contents = env.drive_hmr("test.ts", "Cmp").expect("hmr update module");

    assert!(
        js_contents.contains("import { Dep } from './dep';")
            || js_contents.contains("import { Dep } from \"./dep\";")
            || js_contents.contains("import {Dep} from './dep';"),
        "{js_contents}"
    );
    assert!(
        js_contents.contains("const Cmp_Defer_1_DepsFn = () => [Dep];"),
        "{js_contents}"
    );
    assert!(
        js_contents.contains("function Cmp_Defer_0_Template(rf, ctx) {"),
        "{js_contents}"
    );
    assert!(
        js_contents.contains("i0.ɵɵdefer(1, 0, Cmp_Defer_1_DepsFn);"),
        "{js_contents}"
    );

    assert!(
        hmr_contents.contains(
            "export default function Cmp_UpdateMetadata(Cmp, ɵɵnamespaces, Dep, Component) {"
        ),
        "{hmr_contents}"
    );
    assert!(
        hmr_contents.contains("const Cmp_Defer_1_DepsFn = () => [Dep];"),
        "{hmr_contents}"
    );
    assert!(
        hmr_contents.contains("function Cmp_Defer_0_Template(rf, ctx) {"),
        "{hmr_contents}"
    );
    assert!(
        hmr_contents.contains("ɵhmr0.ɵɵdefer(1, 0, Cmp_Defer_1_DepsFn);"),
        "{hmr_contents}"
    );
    assert!(!hmr_contents.contains("import("), "{hmr_contents}");
}

#[test]
fn should_not_defer_deferred_imports_dependencies_when_hmr_is_enabled() {
    let env = setup();
    enable_hmr(&env, json!({"onlyExplicitDeferDependencyImports": true}), None);
    env.write(
        "dep.ts",
        r"
          import {Directive} from '@angular/core';

          @Directive({
            selector: '[dep]',
          })
          export class Dep {}
        ",
    );

    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';
          import {Dep} from './dep';

          @Component({
            selector: 'cmp',
            template: '@defer (name block; on timer(1000)) {<div dep></div>}',
            // @ts-ignore
            deferredImports: {block: [Dep]},
          })
          export class Cmp {}
        ",
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    let hmr_contents = env.drive_hmr("test.ts", "Cmp").expect("hmr update module");

    assert!(
        js_contents.contains("import { Dep } from './dep';")
            || js_contents.contains("import { Dep } from \"./dep\";")
            || js_contents.contains("import {Dep} from './dep';"),
        "{js_contents}"
    );
    assert!(
        js_contents.contains("const Cmp_Defer_1_DepsFn = () => [Dep];"),
        "{js_contents}"
    );
    assert!(
        js_contents.contains("i0.ɵɵdefer(1, 0, Cmp_Defer_1_DepsFn);"),
        "{js_contents}"
    );
    assert!(!js_contents.contains("dependencies:"), "{js_contents}");
    assert!(!js_contents.contains("import(\"./dep\")"), "{js_contents}");
    assert!(!js_contents.contains("ɵsetClassMetadataAsync"), "{js_contents}");
    assert!(
        js_contents.contains("ɵɵreplaceMetadata(Cmp, m.default, [i0], [Component, Dep], import.meta, id)"),
        "{js_contents}"
    );

    assert!(
        hmr_contents.contains(
            "export default function Cmp_UpdateMetadata(Cmp, ɵɵnamespaces, Component, Dep) {"
        ),
        "{hmr_contents}"
    );
    assert!(
        hmr_contents.contains("const Cmp_Defer_1_DepsFn = () => [Dep];"),
        "{hmr_contents}"
    );
    assert!(!hmr_contents.contains("import("), "{hmr_contents}");
}

#[test]
fn should_capture_dependencies_of_non_literal_inject_and_attribute_arguments() {
    let env = setup();
    enable_hmr(&env, json!({"supportTestBed": false}), None);
    env.write(
        "test.ts",
        r"
          import {Component, Inject, Attribute, InjectionToken, forwardRef} from '@angular/core';

          const TOKEN = new InjectionToken<number>('TEST');
          const ATTR = 'some-attr';

          export const enum Foo {
            one,
            two = '2',
          }

          @Component({template: ''})
          export class Cmp {
            constructor(
              @Inject(forwardRef(() => TOKEN)) token: number,
              @Inject(Foo.two) viaEnum: string,
              @Attribute(ATTR) attr: string,
            ) {}
          }
        ",
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    let hmr_contents = env.drive_hmr("test.ts", "Cmp").expect("hmr update module");

    assert!(
        js_contents.contains(
            "ɵɵreplaceMetadata(Cmp, m.default, [i0], [forwardRef, TOKEN, { one: 0, two: \"2\" }, ATTR], import.meta, id)"
        ),
        "{js_contents}"
    );
    assert!(
        hmr_contents.contains(
            "export default function Cmp_UpdateMetadata(Cmp, ɵɵnamespaces, forwardRef, TOKEN, Foo, ATTR) {"
        ),
        "{hmr_contents}"
    );
}

#[test]
fn should_capture_deferred_dependencies_when_no_class_metadata_is_produced() {
    let env = setup();
    enable_hmr(&env, json!({"supportTestBed": false}), None);
    env.write(
        "dep.ts",
        r"
          import {Directive} from '@angular/core';

          @Directive({
            selector: '[dep]',
          })
          export class Dep {}
        ",
    );

    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';
          import {Dep} from './dep';

          @Component({
            selector: 'cmp',
            template: '@defer (on timer(1000)) {<div dep></div>}',
            imports: [Dep],
          })
          export class Cmp {}
        ",
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    let hmr_contents = env.drive_hmr("test.ts", "Cmp").expect("hmr update module");

    assert!(
        js_contents.contains("import { Dep } from './dep';")
            || js_contents.contains("import { Dep } from \"./dep\";")
            || js_contents.contains("import {Dep} from './dep';"),
        "{js_contents}"
    );
    assert!(
        js_contents.contains("const Cmp_Defer_1_DepsFn = () => [Dep];"),
        "{js_contents}"
    );
    assert!(
        js_contents.contains("function Cmp_Defer_0_Template(rf, ctx) {"),
        "{js_contents}"
    );
    assert!(
        js_contents.contains("i0.ɵɵdefer(1, 0, Cmp_Defer_1_DepsFn);"),
        "{js_contents}"
    );
    assert!(
        js_contents.contains("ɵɵreplaceMetadata(Cmp, m.default, [i0], [Dep], import.meta, id));"),
        "{js_contents}"
    );
    assert!(!js_contents.contains("setClassMetadata"), "{js_contents}");

    assert!(
        hmr_contents.contains("export default function Cmp_UpdateMetadata(Cmp, ɵɵnamespaces, Dep) {"),
        "{hmr_contents}"
    );
    assert!(
        hmr_contents.contains("const Cmp_Defer_1_DepsFn = () => [Dep];"),
        "{hmr_contents}"
    );
    assert!(
        hmr_contents.contains("function Cmp_Defer_0_Template(rf, ctx) {"),
        "{hmr_contents}"
    );
    assert!(
        hmr_contents.contains("ɵhmr0.ɵɵdefer(1, 0, Cmp_Defer_1_DepsFn);"),
        "{hmr_contents}"
    );
    assert!(!hmr_contents.contains("import("), "{hmr_contents}");
    assert!(!hmr_contents.contains("setClassMetadata"), "{hmr_contents}");
}

#[test]
fn should_not_generate_an_hmr_update_function_for_a_component_that_has_errors() {
    let env = setup();
    enable_hmr(&env, json!({}), None);
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            selector: 'cmp',
            template: '{{#invalid}}',
          })
          export class Cmp {}
        ",
    );

    let hmr_contents = env.drive_hmr("test.ts", "Cmp");
    assert!(hmr_contents.is_none(), "{hmr_contents:?}");
}

#[test]
fn should_not_generate_an_hmr_update_function_for_an_angular_class_that_does_not_support_hmr() {
    let env = setup();
    enable_hmr(&env, json!({}), None);
    env.write(
        "test.ts",
        r"
          import {Directive} from '@angular/core';

          @Component({selector: '[dir]'})
          export class Dir {}
        ",
    );

    let hmr_contents = env.drive_hmr("test.ts", "Dir");
    assert!(hmr_contents.is_none(), "{hmr_contents:?}");
}

#[test]
fn should_not_generate_an_hmr_update_function_for_an_undecorated_class() {
    let env = setup();
    enable_hmr(&env, json!({}), None);
    env.write(
        "test.ts",
        r"
          export class Foo {}
        ",
    );

    let hmr_contents = env.drive_hmr("test.ts", "Foo");
    assert!(hmr_contents.is_none(), "{hmr_contents:?}");
}

#[test]
fn should_capture_self_referencing_component_during_hmr() {
    let env = setup();
    enable_hmr(&env, json!({}), None);
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({selector: 'cmp', template: '<cmp/>',})
          export class Cmp {}
        ",
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    let hmr_contents = env.drive_hmr("test.ts", "Cmp").expect("hmr update module");
    assert!(js_contents.contains("dependencies: [Cmp]"), "{js_contents}");
    assert!(
        js_contents.contains("ɵɵreplaceMetadata(Cmp, m.default, [i0], [Component], import.meta, id));"),
        "{js_contents}"
    );
    assert!(
        hmr_contents.contains(
            "export default function Cmp_UpdateMetadata(Cmp, ɵɵnamespaces, Component) {"
        ),
        "{hmr_contents}"
    );
}

#[test]
fn should_capture_component_in_its_own_dependencies_if_it_is_not_used_in_the_template() {
    let env = setup();
    enable_hmr(&env, json!({}), None);
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({selector: 'cmp', template: ''})
          export class Cmp {}
        ",
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    let hmr_contents = env.drive_hmr("test.ts", "Cmp").expect("hmr update module");
    assert!(!js_contents.contains("dependencies"), "{js_contents}");
    assert!(
        js_contents.contains("ɵɵreplaceMetadata(Cmp, m.default, [i0], [Component], import.meta, id));"),
        "{js_contents}"
    );
    assert!(
        hmr_contents.contains(
            "export default function Cmp_UpdateMetadata(Cmp, ɵɵnamespaces, Component) {"
        ),
        "{hmr_contents}"
    );
}

#[test]
fn should_capture_shorthand_property_assignment_dependencies() {
    let env = setup();
    enable_hmr(&env, json!({}), None);
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          const providers: any[] = [];

          @Component({template: '', providers})
          export class Cmp {}
        ",
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    let hmr_contents = env.drive_hmr("test.ts", "Cmp").expect("hmr update module");

    assert!(
        js_contents.contains(
            "ɵɵreplaceMetadata(Cmp, m.default, [i0], [providers, Component], import.meta, id));"
        ),
        "{js_contents}"
    );
    assert!(
        hmr_contents.contains(
            "export default function Cmp_UpdateMetadata(Cmp, ɵɵnamespaces, providers, Component) {"
        ),
        "{hmr_contents}"
    );
}

#[test]
fn should_capture_variable_initializer_dependencies() {
    let env = setup();
    enable_hmr(&env, json!({}), None);
    env.write(
        "test.ts",
        r"
          import {Component, InjectionToken} from '@angular/core';

          const token = new InjectionToken<number>('TEST');
          const value = 123;

          @Component({
            template: '',
            providers: [{
              provide: token,
              useFactory: () => {
                const v = value;
                return v;
              }
            }]
          })
          export class Cmp {}
        ",
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    let hmr_contents = env.drive_hmr("test.ts", "Cmp").expect("hmr update module");

    assert!(
        js_contents.contains(
            "ɵɵreplaceMetadata(Cmp, m.default, [i0], [token, value, Component], import.meta, id));"
        ),
        "{js_contents}"
    );
    assert!(
        hmr_contents.contains(
            "export default function Cmp_UpdateMetadata(Cmp, ɵɵnamespaces, token, value, Component) {"
        ),
        "{hmr_contents}"
    );
}

#[test]
fn should_capture_arrow_function_dependencies() {
    let env = setup();
    enable_hmr(&env, json!({}), None);
    env.write(
        "test.ts",
        r"
          import {Component, InjectionToken} from '@angular/core';

          const token = new InjectionToken<number>('TEST');
          const value = 123;

          @Component({
            template: '',
            providers: [{
              provide: token,
              useFactory: () => value
            }]
          })
          export class Cmp {}
        ",
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    let hmr_contents = env.drive_hmr("test.ts", "Cmp").expect("hmr update module");

    assert!(
        js_contents.contains(
            "ɵɵreplaceMetadata(Cmp, m.default, [i0], [token, value, Component], import.meta, id));"
        ),
        "{js_contents}"
    );
    assert!(
        hmr_contents.contains(
            "export default function Cmp_UpdateMetadata(Cmp, ɵɵnamespaces, token, value, Component) {"
        ),
        "{hmr_contents}"
    );
}

#[test]
fn should_capture_conditional_expression_dependencies() {
    let env = setup();
    enable_hmr(&env, json!({}), None);
    env.write(
        "test.ts",
        r"
          import {Component, InjectionToken} from '@angular/core';

          const providersA: any[] = [];
          const providersB: any[] = [];
          const condition = true;

          @Component({
            template: '',
            providers: [condition ? providersA : providersB]
          })
          export class Cmp {}
        ",
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    let hmr_contents = env.drive_hmr("test.ts", "Cmp").expect("hmr update module");

    assert!(
        js_contents.contains(
            "ɵɵreplaceMetadata(Cmp, m.default, [i0], [condition, providersA, providersB, Component], import.meta, id));"
        ),
        "{js_contents}"
    );
    assert!(
        hmr_contents.contains(
            "export default function Cmp_UpdateMetadata(Cmp, ɵɵnamespaces, condition, providersA, providersB, Component) {"
        ),
        "{hmr_contents}"
    );
}

#[test]
fn should_capture_parenthesized_dependencies() {
    let env = setup();
    enable_hmr(&env, json!({}), None);
    env.write(
        "test.ts",
        r"
          import {Component, InjectionToken} from '@angular/core';

          const token = new InjectionToken<number>('TEST');
          const value = 123;
          const otherValue = 321;

          @Component({
            template: '',
            providers: [{
              provide: token,
              useFactory: () => [(value), ((((otherValue))))]
            }]
          })
          export class Cmp {}
        ",
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    let hmr_contents = env.drive_hmr("test.ts", "Cmp").expect("hmr update module");
    assert!(
        js_contents.contains(
            "ɵɵreplaceMetadata(Cmp, m.default, [i0], [token, value, otherValue, Component], import.meta, id));"
        ),
        "{js_contents}"
    );
    assert!(
        js_contents.contains("useFactory: () => [(value), ((((otherValue))))]"),
        "{js_contents}"
    );
    assert!(
        hmr_contents.contains(
            "export default function Cmp_UpdateMetadata(Cmp, ɵɵnamespaces, token, value, otherValue, Component) {"
        ),
        "{hmr_contents}"
    );
}

#[test]
fn should_capture_new_expression_dependencies() {
    let env = setup();
    enable_hmr(&env, json!({}), None);
    env.write(
        "test.ts",
        r"
          import {Component, InjectionToken, Optional} from '@angular/core';
          const token = new InjectionToken<number>('TEST');
          const dep = new InjectionToken<number>('TEST-DEP');
          const value = 5;
          @Component({
            template: '',
            providers: [{
              provide: token,
              useFactory: () => {
                const v = value;
                return v;
              },
              deps: [[new Optional(), dep]]
            }]
          })
          export class Cmp {}
        ",
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    let hmr_contents = env.drive_hmr("test.ts", "Cmp").expect("hmr update module");

    assert!(
        js_contents.contains(
            "ɵɵreplaceMetadata(Cmp, m.default, [i0], [token, value, Optional, dep, Component], import.meta, id));"
        ),
        "{js_contents}"
    );
    assert!(
        hmr_contents.contains(
            "export default function Cmp_UpdateMetadata(Cmp, ɵɵnamespaces, token, value, Optional, dep, Component) {"
        ),
        "{hmr_contents}"
    );
}

#[test]
fn should_preserve_eager_standalone_imports_in_hmr_even_if_they_are_not_used_in_the_template() {
    let env = setup();
    enable_hmr(
        &env,
        json!({
            "supportTestBed": false,
            "extendedDiagnostics": {
                "checks": {
                    "unusedStandaloneImports": "suppress"
                }
            }
        }),
        None,
    );

    env.write(
        "dep.ts",
        r"
          import {Directive} from '@angular/core';

          @Directive({selector: '[dep]'})
          export class Dep {}
        ",
    );

    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';
          import {Dep} from './dep';

          @Component({
            selector: 'cmp',
            template: '',
            imports: [Dep],
          })
          export class Cmp {}
        ",
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    let hmr_contents = env.drive_hmr("test.ts", "Cmp").expect("hmr update module");

    assert!(js_contents.contains("dependencies: [Dep]"), "{js_contents}");
    assert!(
        js_contents.contains("ɵɵreplaceMetadata(Cmp, m.default, [i0], [Dep], import.meta, id));"),
        "{js_contents}"
    );
    assert!(
        hmr_contents.contains("function Cmp_UpdateMetadata(Cmp, ɵɵnamespaces, Dep) {"),
        "{hmr_contents}"
    );
}

#[test]
fn should_preserve_eager_module_imports_inside_standalone_component_in_hmr_even_if_they_are_not_used_in_the_template()
{
    let env = setup();
    enable_hmr(&env, json!({"supportTestBed": false}), None);

    env.write(
        "dep.ts",
        r"
          import {NgModule, Directive} from '@angular/core';

          @Directive({selector: '[dep]', standalone: false})
          export class Dep {}

          @NgModule({declarations: [Dep], exports: [Dep]})
          export class DepModule {}
        ",
    );

    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';
          import {DepModule} from './dep';

          @Component({
            selector: 'cmp',
            template: '',
            imports: [DepModule],
          })
          export class Cmp {}
        ",
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    let hmr_contents = env.drive_hmr("test.ts", "Cmp").expect("hmr update module");

    assert!(
        js_contents.contains("dependencies: [DepModule, i1.Dep]"),
        "{js_contents}"
    );
    assert!(
        js_contents.contains(
            "ɵɵreplaceMetadata(Cmp, m.default, [i0, i1], [DepModule], import.meta, id));"
        ),
        "{js_contents}"
    );
    assert!(
        hmr_contents.contains("function Cmp_UpdateMetadata(Cmp, ɵɵnamespaces, DepModule) {"),
        "{hmr_contents}"
    );
}

#[test]
fn should_preserve_eager_module_imports_inside_non_standalone_component_in_hmr_even_if_they_are_not_used_in_the_template()
{
    let env = setup();
    enable_hmr(&env, json!({"supportTestBed": false}), None);

    env.write(
        "dep.ts",
        r"
          import {NgModule, Directive} from '@angular/core';

          @Directive({selector: '[dep]', standalone: false})
          export class Dep {}

          @NgModule({declarations: [Dep], exports: [Dep]})
          export class DepModule {}
        ",
    );

    env.write(
        "test-module.ts",
        r"
        import {NgModule} from '@angular/core';
        import {Cmp} from './test';
        import {DepModule} from './dep';

        @NgModule({imports: [DepModule], declarations: [Cmp], exports: [Cmp]})
        export class CmpModule {}
      ",
    );

    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';
          import {DepModule} from './dep';

          @Component({
            selector: 'cmp',
            template: '',
            standalone: false,
          })
          export class Cmp {}
        ",
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    let hmr_contents = env.drive_hmr("test.ts", "Cmp").expect("hmr update module");

    assert!(js_contents.contains("dependencies: [i1.Dep]"), "{js_contents}");
    assert!(
        js_contents.contains("ɵɵreplaceMetadata(Cmp, m.default, [i0, i1], [], import.meta, id));"),
        "{js_contents}"
    );
    assert!(
        hmr_contents.contains("function Cmp_UpdateMetadata(Cmp, ɵɵnamespaces) {"),
        "{hmr_contents}"
    );
}

#[test]
fn should_pass_const_enums_defined_in_the_same_file_as_an_object_literal() {
    let env = setup();
    enable_hmr(&env, json!({}), None);
    env.write(
        "test.ts",
        r"
          import {Component, InjectionToken} from '@angular/core';

          const token = new InjectionToken<number>('TEST');

          const numberThree = 3;

          export const enum Foo {
            one,
            two = '2',
            three = numberThree
          }

          @Component({
            template: '',
            providers: [{
              provide: token,
              useValue: Foo.three
            }]
          })
          export class Cmp {}
        ",
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    let hmr_contents = env.drive_hmr("test.ts", "Cmp").expect("hmr update module");
    assert!(
        js_contents.contains(
            "ɵɵreplaceMetadata(Cmp, m.default, [i0], [token, { one: 0, two: \"2\", three: 3 }, Component], import.meta, id));"
        ),
        "{js_contents}"
    );
    assert!(
        hmr_contents.contains(
            "export default function Cmp_UpdateMetadata(Cmp, ɵɵnamespaces, token, Foo, Component) {"
        ),
        "{hmr_contents}"
    );
}

#[test]
fn should_pass_const_enum_defined_in_other_file_as_an_object_literal() {
    let env = setup();
    enable_hmr(&env, json!({}), None);

    env.write(
        "deps.ts",
        r"
        const numberThree = 3;

        export const enum Foo {
          one,
          two = '2',
          three = numberThree
        }
      ",
    );

    env.write(
        "test.ts",
        r"
          import {Component, InjectionToken} from '@angular/core';
          import {Foo} from './deps';

          const token = new InjectionToken<number>('TEST');

          @Component({
            template: '',
            providers: [{
              provide: token,
              useValue: Foo.three
            }]
          })
          export class Cmp {}
        ",
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    let hmr_contents = env.drive_hmr("test.ts", "Cmp").expect("hmr update module");
    assert!(
        js_contents.contains(
            "ɵɵreplaceMetadata(Cmp, m.default, [i0], [token, { one: 0, two: \"2\", three: 3 }, Component], import.meta, id));"
        ),
        "{js_contents}"
    );
    assert!(
        hmr_contents.contains(
            "export default function Cmp_UpdateMetadata(Cmp, ɵɵnamespaces, token, Foo, Component) {"
        ),
        "{hmr_contents}"
    );
}

#[test]
fn should_capture_expressions_with_type_arguments() {
    let env = setup();
    enable_hmr(&env, json!({}), None);

    env.write(
        "test.ts",
        r"
          import {Component, viewChild, TemplateRef} from '@angular/core';

          @Component({
            template: '<ng-template #template/>'
          })
          export class Cmp {
            template = viewChild('template', {
              read: TemplateRef<unknown>,
            });
          }
        ",
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    let hmr_contents = env.drive_hmr("test.ts", "Cmp").expect("hmr update module");
    assert!(
        js_contents.contains(
            "ɵɵreplaceMetadata(Cmp, m.default, [i0], [TemplateRef, Component], import.meta, id));"
        ),
        "{js_contents}"
    );
    assert!(
        hmr_contents.contains(
            "export default function Cmp_UpdateMetadata(Cmp, ɵɵnamespaces, TemplateRef, Component) {"
        ),
        "{hmr_contents}"
    );
}

#[test]
fn should_generate_hmr_code_for_a_transformed_class() {
    let env = setup();
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({template: ''})
          export class Cmp {}
        ",
    );

    set_file_system(Arc::clone(&env.fs));
    let ts_options = P::new(CompilerOptions {
        target: ScriptTarget::ES2022,
        module: ModuleKind::ES_NEXT,
        module_resolution: ModuleResolutionKind::BUNDLER,
        experimental_decorators: Tristate::True,
        skip_lib_check: Tristate::True,
        out_dir: "/built".to_owned(),
        root_dir: "/".to_owned(),
        no_lib: Tristate::True,
        single_threaded: Tristate::True,
        ..CompilerOptions::default()
    });
    let mut ng_options = NgCompilerOptions::with_ts_options(ts_options);
    ng_options.enable_hmr = true;
    ng_options.strict_templates = true;

    let root_names = vec!["/__minimal_lib__.d.ts".to_owned(), "/test.ts".to_owned()];
    let host = NgCompilerHost::wrap(Arc::clone(&env.fs), root_names, &ng_options);
    let program = host.create_single_threaded_program(ng_options.ts_options);
    let adapter = host.create_adapter(program, &ng_options);
    let mut compiler = NgCompiler::new(program, Box::new(adapter), ng_options);

    let class_transform: CustomTsTransformer = Arc::new(|sf: P<SourceFile>, ctx: P<EmitContext>| {
        let factory = ctx.factory.as_node_factory().clone();
        let factory_cb = factory.clone();
        let visit_fn: tsrs_ast::VisitFn = Rc::new(move |ts_visitor, node: P<Node>| {
            if is_class_declaration(node) && node.name().is_some_and(|n| n.text() == "Cmp") {
                let cd = node.as_class_declaration();
                let new_member = factory_cb.new_property_declaration(
                    None,
                    factory_cb.new_identifier("newProp"),
                    None,
                    None,
                    Some(factory_cb.new_numeric_literal("123", TokenFlags::None)),
                );
                let mut members = Vec::with_capacity(1 + cd.members().nodes().len());
                members.push(new_member);
                members.extend_from_slice(cd.members().nodes());
                let updated = factory_cb.update_class_declaration(
                    node,
                    node.modifiers(),
                    cd.name(),
                    cd.type_parameters(),
                    cd.heritage_clauses(),
                    factory_cb.new_node_list(members),
                );
                ctx.set_original_ex(updated, node, true);
                return Some(updated);
            }
            ts_visitor.visit_each_child(Some(node))
        });
        let mut visitor =
            new_node_visitor(Some(visit_fn), Some(factory), NodeVisitorHooks::default());
        visitor
            .visit_node(Some(sf.as_node()))
            .map_or(sf, |n| n.as_source_file_p())
    });

    let custom_transformers = NgCustomTransformers {
        before_ts: vec![class_transform],
        after_ts: Vec::new(),
    };

    let emit_res = compiler.emit_with_custom_transformers(false, true, false, Some(&custom_transformers));
    assert!(emit_res.diagnostics.is_empty(), "{:?}", emit_res.diagnostics);
    assert!(!emit_res.emit_skipped);

    let sf = program.get_source_file("/test.ts").expect("/test.ts");
    let declaration = sf
        .statements()
        .nodes()
        .iter()
        .copied()
        .find_map(|stmt| {
            ClassDeclaration::try_from_node(stmt).filter(|cls| cls.name == "Cmp")
        })
        .expect("Cmp class");

    let js_contents = env.get_contents("test.js");
    let hmr_contents = compiler
        .emit_hmr_update_module(&declaration)
        .expect("hmr update module");

    let _ = ModifierFlags::None;
    assert!(js_contents.contains("ɵreplaceMetadata(Cmp"), "{js_contents}");
    assert!(js_contents.contains("newProp = 123"), "{js_contents}");
    assert!(
        hmr_contents.contains("export default function Cmp_UpdateMetadata"),
        "{hmr_contents}"
    );
}

#[test]
fn should_generate_an_hmr_initializer_and_update_function_for_a_class_with_node_next() {
    let env = setup();
    enable_hmr(
        &env,
        json!({}),
        Some(json!({
            "compilerOptions": {
                "module": "NodeNext",
                "moduleResolution": "NodeNext",
            }
        })),
    );

    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';

          @Component({selector: 'cmp', template: ''})
          export class Cmp {}
        ",
    );

    env.drive_main();

    let hmr_contents = env.drive_hmr("test.ts", "Cmp").expect("hmr update module");
    assert!(
        hmr_contents.contains(
            "export default function Cmp_UpdateMetadata(Cmp, ɵɵnamespaces, Component) {"
        ),
        "{hmr_contents}"
    );
}

#[test]
fn should_capture_the_imports_that_constructor_dependencies_are_referred_to_through() {
    let env = setup();
    enable_hmr(&env, json!({"supportTestBed": false}), None);
    env.write("dep.ts", "export class Dep {}");
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';
          import {Dep, Dep as Aliased} from './dep';
          import * as deps from './dep';

          @Component({template: ''})
          export class Cmp {
            constructor(dep: Dep, aliased: Aliased, member: deps.Dep) {}
          }
        ",
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    let hmr_contents = env.drive_hmr("test.ts", "Cmp").expect("hmr update module");

    assert!(
        js_contents.contains(
            "ɵɵreplaceMetadata(Cmp, m.default, [i0], [Dep, Aliased, deps], import.meta, id)"
        ),
        "js:\n{js_contents}"
    );
    assert!(
        hmr_contents.contains(
            "export default function Cmp_UpdateMetadata(Cmp, ɵɵnamespaces, Dep, Aliased, deps) {"
        ),
        "hmr:\n{hmr_contents}"
    );
}
