//! 1:1 port of `@angular/compiler-cli/test/ngtsc/ngtsc_spec.ts` (Part 4: lines 4761-6691).

use serde_json::json;

use crate::env::{NgtscTestEnvironment, get_diagnostic_source_code, trim, Regex};

fn setup_env() -> NgtscTestEnvironment {
    let mut env = NgtscTestEnvironment::setup();
    env.tsconfig_default();
    env
}

fn var_reg_exp(name: &str) -> Regex {
    Regex::new(&format!(r#"const \w+ = \["{name}"\];"#)).unwrap()
}

fn view_query_reg_exp(queries: &[(&str, u32, Option<&str>)]) -> Regex {
    use std::fmt::Write as _;
    let mut result = String::from(r"i0\.ɵɵviewQuery");
    for (predicate, flags, r_opt) in queries {
        let maybe_ref = r_opt.map_or_else(String::new, |r| format!(", {r}"));
        let _ = write!(result, r"\({predicate}, {flags}{maybe_ref}\)");
    }
    Regex::new(&result).unwrap()
}

fn content_query_reg_exp(queries: &[(&str, u32, Option<&str>)]) -> Regex {
    use std::fmt::Write as _;
    let mut result = String::from(r"i0\.ɵɵcontentQuery");
    for (predicate, flags, r_opt) in queries {
        let maybe_ref = r_opt.map_or_else(String::new, |r| format!(", {r}"));
        let _ = write!(result, r"\(dirIndex, {predicate}, {flags}{maybe_ref}\)");
    }
    Regex::new(&result).unwrap()
}

fn set_class_metadata_reg_exp(expected_type: &str) -> Regex {
    Regex::new(&format!(r"setClassMetadata\(.*?{expected_type}.*?\)")).unwrap()
}

#[test]
fn former_view_engine_ast_bugs_should_compile_array_literals_behind_conditionals() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test',
          template: '{{value ? "yes" : [no]}}',
        })
        class TestCmp {
          value = true;
          no = 'no';
        }
      "#,
    );

    env.drive_main();
    assert!(env.get_contents("test.js").contains("i0.ɵɵpureFunction1"));
}

#[test]
fn former_view_engine_ast_bugs_should_compile_array_literals_inside_function_arguments() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test',
          template: '{{fn([test])}}',
        })
        class TestCmp {
          fn(arg: any): string {
            return 'test';
          }

          test = 'test';
        }
      "#,
    );

    env.drive_main();
    assert!(env.get_contents("test.js").contains("i0.ɵɵpureFunction1"));
}

#[test]
fn mwp_should_use_local_mwp_annotated_return_type_if_function_is_not_statically_analyzable() {
    let mut env = setup_env();
    env.write(
        "module.ts",
        r#"
            import {NgModule, ModuleWithProviders} from '@angular/core';

            export function notStaticallyAnalyzable(): ModuleWithProviders<SomeModule> {
              console.log('this interferes with static analysis');
              return {
                ngModule: SomeModule,
                providers: [],
              };
            }

            @NgModule()
            export class SomeModule {}
          "#,
    );
    env.write(
        "test.ts",
        r#"
            import {NgModule} from '@angular/core';
            import {notStaticallyAnalyzable} from './module';

            @NgModule({
              imports: [notStaticallyAnalyzable()]
            })
            export class TestModule {}
          "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(js_contents.contains("imports: [notStaticallyAnalyzable()]"));
    let dts_contents = env.get_contents("test.d.ts");
    assert!(dts_contents.contains(r#"import * as i1 from "./module";"#));
    assert!(dts_contents.contains(
        "i0.ɵɵNgModuleDeclaration<TestModule, never, [typeof i1.SomeModule], never>"
    ));
}

#[test]
fn mwp_should_extract_generic_type_and_include_it_in_module_declaration() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {NgModule} from '@angular/core';
        import {RouterModule} from 'router';

        @NgModule({imports: [RouterModule.forRoot()]})
        export class TestModule {}
    "#,
    );
    env.write(
        "node_modules/router/index.d.ts",
        r#"
        import {ModuleWithProviders, ɵɵNgModuleDeclaration} from '@angular/core';

        export declare class RouterModule {
          static forRoot(): ModuleWithProviders<RouterModule>;
          static ɵmod: ɵɵNgModuleDeclaration<RouterModule, never, never, never>;
        }
    "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(js_contents.contains("imports: [RouterModule.forRoot()]"));
    let dts_contents = env.get_contents("test.d.ts");
    assert!(dts_contents.contains(r#"import * as i1 from "router";"#));
    assert!(dts_contents.contains(
        "i0.ɵɵNgModuleDeclaration<TestModule, never, [typeof i1.RouterModule], never>"
    ));
}

#[test]
fn mwp_should_throw_if_missing_generic_type_argument() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {NgModule} from '@angular/core';
          import {RouterModule} from 'router';

          @NgModule({imports: [RouterModule.forRoot()]})
          export class TestModule {}
        "#,
    );
    env.write(
        "node_modules/router/index.d.ts",
        r#"
          import {ModuleWithProviders, ɵɵNgModuleDeclaration} from '@angular/core';

          export declare class RouterModule {
            static forRoot(): ModuleWithProviders;
            static ɵmod: ɵɵNgModuleDeclaration<RouterModule, never, never, never>;
          }
        "#,
    );
    let errors = env.drive_diagnostics();
    assert!(
        trim(&errors[0].flatten_message()).contains(
            "RouterModule.forRoot returns a ModuleWithProviders type without a generic type argument. Please add a generic type argument to the ModuleWithProviders type. If this occurrence is in library code you don't control, please contact the library authors."
        ),
        "{errors:#?}"
    );
}

#[test]
fn mwp_should_extract_generic_type_if_provided_as_qualified_type_name() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {NgModule} from '@angular/core';
        import {RouterModule} from 'router';

        @NgModule({imports: [RouterModule.forRoot()]})
        export class TestModule {}
    "#,
    );
    env.write(
        "node_modules/router/index.d.ts",
        r#"
        import {ModuleWithProviders} from '@angular/core';
        import * as internal from './internal';
        export {InternalRouterModule} from './internal';

        export declare class RouterModule {
          static forRoot(): ModuleWithProviders<internal.InternalRouterModule>;
        }
    "#,
    );
    env.write(
        "node_modules/router/internal.d.ts",
        r#"
        import {ɵɵNgModuleDeclaration} from '@angular/core';
        export declare class InternalRouterModule {
          static ɵmod: ɵɵNgModuleDeclaration<InternalRouterModule, never, never, never>;
        }
    "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(js_contents.contains("imports: [RouterModule.forRoot()]"));
    let dts_contents = env.get_contents("test.d.ts");
    assert!(dts_contents.contains(r#"import * as i1 from "router";"#), "{dts_contents}");
    assert!(
        dts_contents.contains(
            "i0.ɵɵNgModuleDeclaration<TestModule, never, [typeof i1.InternalRouterModule], never>"
        ),
        "{dts_contents}"
    );
}

#[test]
fn mwp_should_extract_generic_type_if_provided_as_qualified_type_name_from_another_package() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
            import {NgModule} from '@angular/core';
            import {RouterModule} from 'router';

            @NgModule({imports: [RouterModule.forRoot()]})
            export class TestModule {}"#,
    );
    env.write(
        "node_modules/router/index.d.ts",
        r#"
            import {ModuleWithProviders} from '@angular/core';
            import * as router2 from 'router2';

            export declare class RouterModule {
              static forRoot(): ModuleWithProviders<router2.Router2Module>;
            }"#,
    );
    env.write(
        "node_modules/router2/index.d.ts",
        r#"
            import {ɵɵNgModuleDeclaration} from '@angular/core';
            export declare class Router2Module {
              static ɵmod: ɵɵNgModuleDeclaration<Router2Module, never, never, never>;
            }"#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(js_contents.contains("imports: [RouterModule.forRoot()]"));
    let dts_contents = env.get_contents("test.d.ts");
    assert!(dts_contents.contains(r#"import * as i1 from "router2";"#), "{dts_contents}");
    assert!(
        dts_contents.contains(
            "i0.ɵɵNgModuleDeclaration<TestModule, never, [typeof i1.Router2Module], never>"
        ),
        "{dts_contents}"
    );
}

#[test]
fn mwp_should_not_reference_constant_with_mwp_value_in_module_def_imports() {
    let mut env = setup_env();
    env.write(
        "dep.d.ts",
        r#"
          import {ModuleWithProviders, ɵɵNgModuleDeclaration as ɵɵNgModuleDeclaration} from '@angular/core';

          export declare class DepModule {
            static forRoot(arg1: any, arg2: any): ModuleWithProviders<DepModule>;
            static ɵmod: ɵɵNgModuleDeclaration<DepModule, never, never, never>;
          }
        "#,
    );
    env.write(
        "test.ts",
        r#"
          import {NgModule, ModuleWithProviders} from '@angular/core';
          import {DepModule} from './dep';

          @NgModule({})
          export class Base {}

          const mwp = DepModule.forRoot(1,2);

          @NgModule({
            imports: [mwp],
          })
          export class Module {}
        "#,
    );
    env.drive_main();
    assert!(env.get_contents("test.js").contains("imports: [i1.DepModule]"));
}

#[test]
fn should_unwrap_mwp_like_function_if_matching_literal_type_is_provided() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
      import {NgModule} from '@angular/core';
      import {RouterModule} from 'router';

      @NgModule({imports: [RouterModule.forRoot()]})
      export class TestModule {}
  "#,
    );
    env.write(
        "node_modules/router/index.d.ts",
        r#"
      import {ModuleWithProviders, ɵɵNgModuleDeclaration} from '@angular/core';

      export interface MyType extends ModuleWithProviders {}

      export declare class RouterModule {
        static forRoot(): (MyType)&{ngModule: typeof RouterModule};
        static ɵmod: ɵɵNgModuleDeclaration<RouterModule, never, never, never>;
      }
  "#,
    );

    env.drive_main();
    let dts_contents = env.get_contents("test.d.ts");
    assert!(dts_contents.contains(r#"import * as i1 from "router";"#), "{dts_contents}");
    assert!(
        dts_contents.contains(
            "i0.ɵɵNgModuleDeclaration<TestModule, never, [typeof i1.RouterModule], never>"
        ),
        "{dts_contents}"
    );
}

#[test]
fn should_unwrap_namespace_imported_mwp_function_if_generic_type_is_provided() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {NgModule} from '@angular/core';
        import {RouterModule} from 'router';

        @NgModule({imports: [RouterModule.forRoot()]})
        export class TestModule {}
    "#,
    );
    env.write(
        "node_modules/router/index.d.ts",
        r#"
        import * as core from '@angular/core';
        import {RouterModule} from 'router';

        export declare class RouterModule {
          static forRoot(): core.ModuleWithProviders<RouterModule>;
          static ɵmod: core.ɵɵNgModuleDeclaration<RouterModule, never, never, never>;
        }
    "#,
    );

    env.drive_main();
    let dts_contents = env.get_contents("test.d.ts");
    assert!(dts_contents.contains(r#"import * as i1 from "router";"#), "{dts_contents}");
    assert!(
        dts_contents.contains(
            "i0.ɵɵNgModuleDeclaration<TestModule, never, [typeof i1.RouterModule], never>"
        ),
        "{dts_contents}"
    );
}

#[test]
fn should_inject_special_types_according_to_metadata() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {
          Attribute,
          ChangeDetectorRef,
          Component,
          ElementRef,
          Injector,
          Renderer2,
          TemplateRef,
          ViewContainerRef,
        } from '@angular/core';

        @Component({
          selector: 'test',
          template: 'Test',
        })
        class FooCmp {
          constructor(
            @Attribute("test") attr: string,
            cdr: ChangeDetectorRef,
            er: ElementRef,
            i: Injector,
            r2: Renderer2,
            tr: TemplateRef<unknown>,
            vcr: ViewContainerRef,
          ) {}
        }
    "#,
    );

    env.drive_main();
    let js_contents = env.get_contents("test.js");
    let re = Regex::new(
        r#"FooCmp\.ɵfac = function FooCmp_Factory\(__ngFactoryType__\) \{ (?:/\* @ts-ignore \*/\s*)?return new \(__ngFactoryType__ \|\| FooCmp\)\(i0\.ɵɵinjectAttribute\("test"\), i0\.ɵɵdirectiveInject\((?:i0\.)?ChangeDetectorRef\), i0\.ɵɵdirectiveInject\((?:i0\.)?ElementRef\), i0\.ɵɵdirectiveInject\((?:i0\.)?Injector\), i0\.ɵɵdirectiveInject\((?:i0\.)?Renderer2\), i0\.ɵɵdirectiveInject\((?:i0\.)?TemplateRef\), i0\.ɵɵdirectiveInject\((?:i0\.)?ViewContainerRef\)\); \}"#,
    )
    .unwrap();
    assert!(re.is_match(&js_contents), "{js_contents}");
}

#[test]
fn should_include_constructor_dependency_metadata_for_directives_components_pipes() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Attribute, Component, Directive, Pipe, Self, SkipSelf, Host, Optional} from '@angular/core';

        export class MyService {}
        export function dynamic() {return ''};

        @Directive()
        export class WithDecorators {
          constructor(
            @Self() withSelf: MyService,
            @SkipSelf() withSkipSelf: MyService,
            @Host() withHost: MyService,
            @Optional() withOptional: MyService,
            @Attribute("attr") withAttribute: string,
            @Attribute(dynamic()) withAttributeDynamic: string,
            @Optional() @SkipSelf() @Host() withMany: MyService,
            noDecorators: MyService) {}
        }

        @Directive()
        export class NoCtor {}

        @Directive()
        export class EmptyCtor {
          constructor() {}
        }

        @Directive()
        export class WithoutDecorators {
          constructor(noDecorators: MyService) {}
        }

        @Component({ template: 'test' })
        export class MyCmp {
          constructor(@Host() withHost: MyService) {}
        }

        @Pipe({ name: 'test' })
        export class MyPipe {
          constructor(@Host() withHost: MyService) {}
        }
    "#,
    );

    env.drive_main();
    let dts_contents = trim(&env.get_contents("test.d.ts"));
    assert!(
        dts_contents.contains(
            r#"static ɵfac: i0.ɵɵFactoryDeclaration<WithDecorators, [{ self: true; }, { skipSelf: true; }, { host: true; }, { optional: true; }, { attribute: "attr"; }, { attribute: unknown; }, { optional: true; host: true; skipSelf: true; }, null]>"#
        ),
        "{dts_contents}"
    );
    assert!(dts_contents.contains("static ɵfac: i0.ɵɵFactoryDeclaration<NoCtor, never>"));
    assert!(dts_contents.contains("static ɵfac: i0.ɵɵFactoryDeclaration<EmptyCtor, never>"));
    assert!(dts_contents.contains("static ɵfac: i0.ɵɵFactoryDeclaration<WithoutDecorators, never>"));
    assert!(dts_contents.contains("static ɵfac: i0.ɵɵFactoryDeclaration<MyCmp, [{ host: true; }]>"));
    assert!(dts_contents.contains("static ɵfac: i0.ɵɵFactoryDeclaration<MyPipe, [{ host: true; }]>"));
}

#[test]
fn should_include_constructor_dependency_metadata_for_injectable() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Injectable, Self, Host} from '@angular/core';

        export class MyService {}

        @Injectable()
        export class Inj {
          constructor(@Self() service: MyService) {}
        }

        @Injectable({ useExisting: MyService, providedIn: 'root' })
        export class InjUseExisting {
          constructor(@Self() service: MyService) {}
        }

        @Injectable({ useClass: MyService, providedIn: 'root' })
        export class InjUseClass {
          constructor(@Self() service: MyService) {}
        }

        @Injectable({ useClass: MyService, deps: [[new Host(), MyService]], providedIn: 'root' })
        export class InjUseClassWithDeps {
          constructor(@Self() service: MyService) {}
        }

        @Injectable({ useFactory: () => new MyService(), providedIn: 'root' })
        export class InjUseFactory {
          constructor(@Self() service: MyService) {}
        }

        @Injectable({ useFactory: (service: MyService) => service, deps: [[new Host(), MyService]], providedIn: 'root'})
        export class InjUseFactoryWithDeps {
          constructor(@Self() service: MyService) {}
        }

        @Injectable({ useValue: new MyService(), providedIn: 'root' })
        export class InjUseValue {
          constructor(@Self() service: MyService) {}
        }
    "#,
    );

    env.drive_main();
    let dts_contents = trim(&env.get_contents("test.d.ts"));
    for name in [
        "Inj",
        "InjUseExisting",
        "InjUseClass",
        "InjUseClassWithDeps",
        "InjUseFactory",
        "InjUseFactoryWithDeps",
        "InjUseValue",
    ] {
        assert!(
            dts_contents.contains(&format!(
                "static ɵfac: i0.ɵɵFactoryDeclaration<{name}, [{{ self: true; }}]>"
            )),
            "Missing {name} in {dts_contents}"
        );
    }
}

#[test]
fn should_include_ng_content_selectors_in_metadata() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test',
          template: '<ng-content></ng-content> <ng-content select=".foo"></ng-content>',
          standalone: false,
        })
        export class TestCmp {
        }
    "#,
    );

    env.drive_main();
    assert!(env.get_contents("test.d.ts").contains(
        r#"static ɵcmp: i0.ɵɵComponentDeclaration<TestCmp, "test", never, {}, {}, never, ["*", ".foo"], false, never>"#
    ));
}

#[test]
fn should_generate_queries_for_components() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component, ContentChild, ContentChildren, TemplateRef, ViewChild} from '@angular/core';

        @Component({
          selector: 'test',
          template: '<div #foo></div>',
          queries: {
            'mview': new ViewChild('test1'),
            'mcontent': new ContentChild('test2'),
          }
        })
        class FooCmp {
          @ContentChild('bar', {read: TemplateRef}) child: any;
          @ContentChildren(TemplateRef) children: any;
          get aview(): any { return null; }
          @ViewChild('accessor') set aview(value: any) {}
        }
    "#,
    );

    env.drive_main();
    let js_contents = env.get_contents("test.js");
    assert!(var_reg_exp("bar").is_match(&js_contents));
    assert!(var_reg_exp("test1").is_match(&js_contents));
    assert!(var_reg_exp("test2").is_match(&js_contents));
    assert!(var_reg_exp("accessor").is_match(&js_contents));
    assert!(
        content_query_reg_exp(&[(r"\w+", 5, Some("TemplateRef"))]).is_match(&js_contents),
        "{js_contents}"
    );
    assert!(
        view_query_reg_exp(&[(r"\w+", 5, None)]).is_match(&js_contents),
        "{js_contents}"
    );
}

#[test]
fn should_generate_queries_for_directives() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Directive, ContentChild, ContentChildren, TemplateRef, ViewChild} from '@angular/core';
        import * as core from '@angular/core';

        @Directive({
          selector: '[test]',
          queries: {
            'mview': new ViewChild('test1'),
            'mcontent': new core.ContentChild('test2'),
          }
        })
        class FooCmp {
          @ContentChild('bar', {read: TemplateRef}) child: any;
          @ContentChildren(TemplateRef) children: any;
          get aview(): any { return null; }
          @ViewChild('accessor') set aview(value: any) {}
        }
    "#,
    );

    env.drive_main();
    let js_contents = env.get_contents("test.js");
    assert!(var_reg_exp("bar").is_match(&js_contents));
    assert!(var_reg_exp("test1").is_match(&js_contents));
    assert!(var_reg_exp("test2").is_match(&js_contents));
    assert!(var_reg_exp("accessor").is_match(&js_contents));
    assert!(content_query_reg_exp(&[(r"\w+", 5, Some("TemplateRef"))]).is_match(&js_contents));
    assert!(view_query_reg_exp(&[(r"\w+", 5, None)]).is_match(&js_contents));
}

#[test]
fn should_handle_queries_that_use_forward_ref() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component, ContentChild, TemplateRef, ViewContainerRef, forwardRef} from '@angular/core';

        @Component({
          selector: 'test',
          template: '<div #foo></div>',
        })
        class FooCmp {
          @ContentChild(forwardRef(() => TemplateRef)) child: any;

          @ContentChild(forwardRef(function() { return ViewContainerRef; })) child2: any;

          @ContentChild((forwardRef((function() { return 'parens'; }) as any))) childInParens: any;
        }
    "#,
    );

    env.drive_main();
    let js_contents = env.get_contents("test.js");
    assert!(
        content_query_reg_exp(&[
            ("TemplateRef", 5, None),
            ("ViewContainerRef", 5, None),
            ("_c0", 5, None)
        ])
        .is_match(&js_contents),
        "{js_contents}"
    );
    assert!(js_contents.contains(r#"_c0 = ["parens"];"#), "{js_contents}");
}

#[test]
fn should_handle_queries_that_use_an_injection_token() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component, ContentChild, InjectionToken, ViewChild} from '@angular/core';

        const TOKEN = new InjectionToken('token');

        @Component({
          selector: 'test',
          template: '<div></div>',
        })
        class FooCmp {
          @ViewChild(TOKEN) viewChild: any;
          @ContentChild(TOKEN) contentChild: any;
        }
      "#,
    );

    env.drive_main();
    let js_contents = env.get_contents("test.js");
    assert!(view_query_reg_exp(&[("TOKEN", 5, None)]).is_match(&js_contents));
    assert!(content_query_reg_exp(&[("TOKEN", 5, None)]).is_match(&js_contents));
}

#[test]
fn should_compile_expressions_that_write_keys() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test',
          template: '<div (click)="test[key] = $event">',
        })
        class TestCmp {
          test: any;
          key!: string;
        }
    "#,
    );

    env.drive_main();
    assert!(env.get_contents("test.js").contains("test[key] = $event"));
}

#[test]
fn should_generate_host_listeners_for_components() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component, HostListener} from '@angular/core';

        @Component({
          selector: 'test',
          template: 'Test'
        })
        class FooCmp {
          @HostListener('click')
          onClick(): void {}

          @HostListener('document:click', ['$event.target'])
          onDocumentClick(eventTarget: EventTarget | null): void {}

          @HostListener('window:scroll')
          onWindowScroll(): void {}
        }
    "#,
    );

    env.drive_main();
    let js_contents = env.get_contents("test.js");
    let expected = trim(
        r#"
      hostBindings: function FooCmp_HostBindings(rf, ctx) {
        if (rf & 1) {
          i0.ɵɵlistener("click", function FooCmp_click_HostBindingHandler() { return ctx.onClick(); })("click", function FooCmp_click_HostBindingHandler($event) { return ctx.onDocumentClick($event.target); }, i0.ɵɵresolveDocument)("scroll", function FooCmp_scroll_HostBindingHandler() { return ctx.onWindowScroll(); }, i0.ɵɵresolveWindow);
        }
      }
    "#,
    );
    assert!(trim(&js_contents).contains(&expected), "{js_contents}");
}

#[test]
fn should_throw_in_case_unknown_global_target_is_provided() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component, HostListener} from '@angular/core';

        @Component({
          selector: 'test',
          template: 'Test'
        })
        class FooCmp {
          @HostListener('UnknownTarget:click')
          onClick(): void {}
        }
    "#,
    );
    let errors = env.drive_diagnostics();
    assert!(trim(&errors[0].flatten_message()).contains(
        "Unexpected global target 'UnknownTarget' defined for 'click' event. Supported list of global targets: window,document,body."
    ));
}

#[test]
fn should_provide_error_location_for_invalid_host_properties() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test',
          template: '...',
          host: {
            '(click)': 'act() | pipe',
          }
        })
        class FooCmp {}
      "#,
    );

    let errors = env.drive_diagnostics();
    assert_eq!(get_diagnostic_source_code(&errors[0]), "'act() | pipe'");
    assert!(
        errors[0].flatten_message().contains("/test.ts@7:17"),
        "{}",
        errors[0].flatten_message()
    );
}

#[test]
fn should_throw_in_case_pipes_are_used_in_host_listeners() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test',
          template: '...',
          host: {
            '(click)': 'doSmth() | myPipe'
          }
        })
        class FooCmp {}
      "#,
    );
    let errors = env.drive_diagnostics();
    assert!(trim(&errors[0].flatten_message()).contains("Cannot have a pipe in an action expression"));
}

#[test]
fn should_throw_in_case_pipes_are_used_in_host_bindings() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
            import {Component} from '@angular/core';

            @Component({
              selector: 'test',
              template: '...',
              host: {
                '[id]': 'id | myPipe'
              }
            })
            class FooCmp {}
         "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "{diags:#?}");
    assert!(trim(&diags[0].flatten_message()).contains("Host binding expression cannot contain pipes"));
    assert_eq!(get_diagnostic_source_code(&diags[0]), "'id | myPipe'");
}

#[test]
fn should_generate_host_bindings_for_directives() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component, HostBinding, HostListener} from '@angular/core';

        @Component({
          selector: 'test',
          template: 'Test',
          host: {
            '[attr.hello]': 'foo',
            '(click)': 'onClick($event)',
            '(body:click)': 'onBodyClick($event)',
            '[id]': 'bar',
          },
        })
        class FooCmp {
          arg1: any;
          arg2: any;
          arg3: any;
          foo: any;
          bar: any;

          onClick(event: any): void {}
          onBodyClick(event: any): void {}

          @HostBinding('class.someclass')
          get someClass(): boolean { return false; }

          @HostListener('change', ['$event', 'arg1', 'arg2', 'arg3'])
          onChange(event: any, arg1: any, arg2: any, arg3: any): void {}
        }
    "#,
    );

    env.drive_main();
    let js_contents = env.get_contents("test.js");
    let expected = trim(
        r#"
      hostVars: 4,
      hostBindings: function FooCmp_HostBindings(rf, ctx) {
        if (rf & 1) {
          i0.ɵɵlistener("click", function FooCmp_click_HostBindingHandler($event) { return ctx.onClick($event); })("click", function FooCmp_click_HostBindingHandler($event) { return ctx.onBodyClick($event); }, i0.ɵɵresolveBody)("change", function FooCmp_change_HostBindingHandler($event) { return ctx.onChange($event, ctx.arg1, ctx.arg2, ctx.arg3); });
        }
        if (rf & 2) {
          i0.ɵɵdomProperty("id", ctx.bar);
          i0.ɵɵattribute("hello", ctx.foo);
          i0.ɵɵclassProp("someclass", ctx.someClass);
        }
      }
    "#,
    );
    assert!(trim(&js_contents).contains(&expected), "{js_contents}");
}

#[test]
fn should_support_bindings_with_object_builtin_names() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test-cmp',
          template: '<div [valueOf]="123"></div>',
        })
        export class TestCmp {}
    "#,
    );

    let errors = env.drive_diagnostics();
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(
        errors[0]
            .flatten_message()
            .contains("Can't bind to 'valueOf' since it isn't a known property of 'div'.")
    );
}

#[test]
fn should_handle_dollar_any_used_inside_a_listener() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test-cmp',
          template: '<div (click)="$any(123)"></div>',
        })
        export class TestCmp {}
    "#,
    );

    env.drive_main();
    assert!(
        Regex::new(r#"ɵɵdomListener\("click", function TestCmp_Template_div_click_0_listener\(\) \{\s*return 123;\s*\}\);"#)
            .unwrap()
            .is_match(&env.get_contents("test.js"))
    );
}

#[test]
fn should_accept_dynamic_host_attribute_bindings() {
    let mut env = setup_env();
    env.write("other.d.ts", "export declare const foo: any;");
    env.write(
        "test.ts",
        r#"
      import {Component} from '@angular/core';
      import {foo} from './other';

      const test = foo.bar();

      @Component({
        selector: 'test',
        template: '',
        host: {
          'test': test,
        },
      })
      export class TestCmp {}
    "#,
    );
    env.drive_main();
    assert!(env.get_contents("test.js").contains(r#"hostAttrs: ["test", test]"#));
}

#[test]
fn should_accept_enum_values_as_host_bindings() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        enum HostBindings {
          Hello = 'foo'
        }

        @Component({
          selector: 'test',
          template: 'Test',
          host: {
            '[attr.hello]': HostBindings.Hello,
          },
        })
        class FooCmp {
          foo = 'test';
        }
    "#,
    );

    env.drive_main();
    assert!(env.get_contents("test.js").contains(r#"i0.ɵɵattribute("hello", ctx.foo)"#));
}

#[test]
fn should_generate_host_listeners_for_directives_within_host_bindings_section() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Directive, HostListener} from '@angular/core';

        @Directive({
          selector: '[test]',
        })
        class Dir {
          arg: any;

          @HostListener('change', ['$event', 'arg'])
          onChange(event: any, arg: any): void {}
        }
    "#,
    );

    env.drive_main();
    let expected = trim(
        r#"
      hostBindings: function Dir_HostBindings(rf, ctx) {
        if (rf & 1) {
          i0.ɵɵlistener("change", function Dir_change_HostBindingHandler($event) { return ctx.onChange($event, ctx.arg); });
        }
      }
    "#,
    );
    assert!(trim(&env.get_contents("test.js")).contains(&expected));
}

#[test]
fn should_report_diagnostics_for_invalid_host_binding_decorator_attribute_names() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Directive, HostBinding} from '@angular/core';

        @Directive({selector: '[test1]'})
        export class Dir1 {
          @HostBinding('attr.onclick') onClick = 'alert(1)';
        }

        @Directive({selector: '[test2]'})
        export class Dir2 {
          @HostBinding('attr.:onclick') colonOnClick = 'alert(1)';
        }

        @Directive({selector: '[test3]'})
        export class Dir3 {
          @HostBinding('attr.::onclick') doubleColonOnClick = 'alert(1)';
        }

        @Directive({selector: '[test4]'})
        export class Dir4 {
          @HostBinding('attr.svg:onclick') svgOnClick = 'alert(1)';
        }

        @Directive({selector: '[test5]'})
        export class Dir5 {
          @HostBinding('attr.:href') colonHref = 'javascript:alert(1)';
        }

        @Directive({selector: '[test6]'})
        export class Dir6 {
          @HostBinding('attr.::href') doubleColonHref = 'javascript:alert(1)';
        }
      "#,
    );

    let errors = env.drive_diagnostics();
    let messages: Vec<String> = errors
        .iter()
        .map(ngrs_ngtsc::diagnostics::NgDiagnostic::flatten_message)
        .collect();
    assert_eq!(
        messages,
        vec![
            "Binding to event attribute 'onclick' is disallowed for security reasons, please use (click)=...",
            "Invalid attribute name ':onclick'. Attribute names cannot start with a colon.",
            "Invalid attribute name '::onclick'. Attribute names cannot start with a colon.",
            "Binding to event attribute 'svg:onclick' is disallowed for security reasons, please use (click)=...",
            "Invalid attribute name ':href'. Attribute names cannot start with a colon.",
            "Invalid attribute name '::href'. Attribute names cannot start with a colon.",
        ]
    );
}

#[test]
fn should_allow_host_binding_with_colon_variant_class_and_style_bindings() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Directive, HostBinding} from '@angular/core';

        @Directive({selector: '[test]'})
        export class Dir {
          @HostBinding('class.hover:online') isOnline = true;
          @HostBinding('style.color:only') colorOnly = 'red';
        }
      "#,
    );

    assert!(env.drive_diagnostics().is_empty());
}

#[test]
fn should_use_proper_default_value_for_preserve_whitespaces_config_param() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
      import {Component} from '@angular/core';
       @Component({
        selector: 'test',
        preserveWhitespaces: false,
        template: `
          <div>
            Template with whitespaces
          </div>
        `
      })
      class FooCmp {}
    "#,
    );
    env.drive_main();
    assert!(env.get_contents("test.js").contains(r#"text(1, " Template with whitespaces ");"#));
}

#[test]
fn should_take_preserve_whitespaces_config_option_into_account() {
    let mut env = setup_env();
    env.tsconfig(json!({ "preserveWhitespaces": true }), None, None);
    env.write(
        "test.ts",
        r#"
      import {Component} from '@angular/core';
       @Component({
        selector: 'test',
        template: `
          <div>
            Template with whitespaces
          </div>
        `
      })
      class FooCmp {}
    "#,
    );
    env.drive_main();
    assert!(
        Regex::new(r#"text\(2, ['"]\\n            Template with whitespaces\\n          ['"]\);"#)
            .unwrap()
            .is_match(&env.get_contents("test.js"))
    );
}

#[test]
fn components_preserve_whitespaces_should_override_the_one_defined_in_config() {
    let mut env = setup_env();
    env.tsconfig(json!({ "preserveWhitespaces": true }), None, None);
    env.write(
        "test.ts",
        r#"
      import {Component} from '@angular/core';
       @Component({
        selector: 'test',
        preserveWhitespaces: false,
        template: `
          <div>
            Template with whitespaces
          </div>
        `
      })
      class FooCmp {}
    "#,
    );
    env.drive_main();
    assert!(env.get_contents("test.js").contains(r#"text(1, " Template with whitespaces ");"#));
}

#[test]
fn should_use_proper_default_value_for_i18n_use_external_ids_config_param() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
      import {Component} from '@angular/core';
       @Component({
        selector: 'test',
        template: '<div i18n>Some text</div>'
      })
      class FooCmp {}
    "#,
    );
    env.drive_main();
    assert!(env.get_contents("test.js").contains("MSG_EXTERNAL_8321000940098097247$$TEST_TS_0"));
}

#[test]
fn should_take_i18n_use_external_ids_config_option_into_account() {
    let mut env = setup_env();
    env.tsconfig(json!({ "i18nUseExternalIds": false }), None, None);
    env.write(
        "test.ts",
        r#"
      import {Component} from '@angular/core';
       @Component({
        selector: 'test',
        template: '<div i18n>Some text</div>'
      })
      class FooCmp {}
    "#,
    );
    env.drive_main();
    assert!(!env.get_contents("test.js").contains("MSG_EXTERNAL_"));
}

#[test]
fn should_render_legacy_ids_when_enable_i18n_legacy_message_id_format_is_not_false() {
    let mut env = setup_env();
    env.tsconfig(json!({}), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';
        @Component({
          selector: 'test',
          template: '<div i18n>Some text</div>'
        })
        class FooCmp {}"#,
    );
    env.drive_main();
    let js_contents = env.get_contents("test.js");
    assert!(
        js_contents.contains(
            "`:\u{241F}5dbba0a3da8dff890e20cf76eb075d58900fbcd3\u{241F}8321000940098097247:Some text`"
        ),
        "{js_contents}"
    );
}

#[test]
fn should_render_custom_id_and_legacy_ids_if_enable_i18n_legacy_message_id_format_is_not_false() {
    let mut env = setup_env();
    env.tsconfig(json!({ "i18nFormatIn": "xlf" }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';
        @Component({
          selector: 'test',
          template: '<div i18n="@@custom">Some text</div>'
        })
        class FooCmp {}"#,
    );
    env.drive_main();
    let js_contents = env.get_contents("test.js");
    assert!(
        js_contents.contains(
            ":@@custom\u{241F}5dbba0a3da8dff890e20cf76eb075d58900fbcd3\u{241F}8321000940098097247:Some text"
        ),
        "{js_contents}"
    );
}

#[test]
fn should_not_render_legacy_ids_when_enable_i18n_legacy_message_id_format_is_set_to_false() {
    let mut env = setup_env();
    env.tsconfig(json!({ "enableI18nLegacyMessageIdFormat": false, "i18nInFormat": "xmb" }), None, None);
    env.write(
        "test.ts",
        r#"
     import {Component} from '@angular/core';
     @Component({
       selector: 'test',
       template: '<div i18n>Some text</div>'
     })
     class FooCmp {}"#,
    );
    env.drive_main();
    assert!(!env.get_contents("test.js").contains(":Some text"));
}

#[test]
fn should_also_render_legacy_ids_for_icus_when_normal_messages_are_using_legacy_ids() {
    let mut env = setup_env();
    env.tsconfig(json!({ "i18nInFormat": "xliff" }), None, None);
    env.write(
        "test.ts",
        r#"
     import {Component} from '@angular/core';
     @Component({
       selector: 'test',
       template: '<div i18n="@@custom">Some text {age, plural, 10 {ten} other {other}}</div>'
     })
     class FooCmp {
       age = 1;
     }"#,
    );
    env.drive_main();
    let js_contents = env.get_contents("test.js");
    assert!(
        js_contents.contains(
            ":\u{241F}720ba589d043a0497ac721ff972f41db0c919efb\u{241F}3221232817843005870:{VAR_PLURAL, plural, 10 {ten} other {other}}"
        ),
        "{js_contents}"
    );
    assert!(
        js_contents.contains(
            ":@@custom\u{241F}dcb6170595f5d548a3d00937e87d11858f51ad04\u{241F}7419139165339437596:Some text"
        ),
        "{js_contents}"
    );
}

#[test]
fn should_handle_encapsulation_field() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
      import {Component, ViewEncapsulation} from '@angular/core';
      @Component({
        selector: 'comp-a',
        template: '...',
        encapsulation: ViewEncapsulation.None
      })
      class CompA {}
    "#,
    );
    env.drive_main();
    assert!(env.get_contents("test.js").contains("encapsulation: 2"));
}

#[test]
fn should_throw_if_encapsulation_contains_invalid_value() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
      import {Component} from '@angular/core';
      @Component({
        selector: 'comp-a',
        template: '...',
        // @ts-ignore
        encapsulation: 'invalid-value'
      })
      class CompA {}
    "#,
    );
    let errors = env.drive_diagnostics();
    assert_eq!(errors.len(), 1, "{errors:#?}");
    let msg = errors[0].flatten_message();
    assert!(msg.contains("encapsulation must be a member of ViewEncapsulation enum from @angular/core"));
    assert!(msg.contains("Value is of type 'string'."));
}

#[test]
fn should_handle_change_detection_field_with_default_value_on_push() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
      import {Component, ChangeDetectionStrategy} from '@angular/core';
      @Component({
        selector: 'comp-a',
        template: '...',
        changeDetection: ChangeDetectionStrategy.OnPush
      })
      class CompA {}
    "#,
    );
    env.drive_main();
    assert!(!env.get_contents("test.js").contains("changeDetection: 0"));
}

#[test]
fn should_handle_change_detection_field() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
      import {Component, ChangeDetectionStrategy} from '@angular/core';
      @Component({
        selector: 'comp-a',
        template: '...',
        changeDetection: ChangeDetectionStrategy.Eager
      })
      class CompA {}
    "#,
    );
    env.drive_main();
    assert!(env.get_contents("test.js").contains("changeDetection: 1"));
}

#[test]
fn should_throw_if_change_detection_contains_invalid_value() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
      import {Component} from '@angular/core';
      @Component({
        selector: 'comp-a',
        template: '...',
        // @ts-ignore
        changeDetection: 'invalid-value'
      })
      class CompA {}
    "#,
    );
    let errors = env.drive_diagnostics();
    assert_eq!(errors.len(), 1, "{errors:#?}");
    let msg = errors[0].flatten_message();
    assert!(msg.contains("changeDetection must be a member of ChangeDetectionStrategy enum from @angular/core"));
    assert!(msg.contains("Value is of type 'string'."));
}

#[test]
fn should_ignore_empty_bindings() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
      import {Component} from '@angular/core';
       @Component({
        selector: 'test',
        template: '<div [class]></div>'
      })
      class FooCmp {}
    "#,
    );
    env.drive_main();
    assert!(!env.get_contents("test.js").contains("i0.ɵɵproperty"));
}

#[test]
fn should_correctly_recognize_local_symbols() {
    let mut env = setup_env();
    env.write(
        "module.ts",
        r#"
        import {NgModule} from '@angular/core';
        import {Dir, Comp} from './test';

        @NgModule({
          declarations: [Dir, Comp],
          exports: [Dir, Comp],
        })
        class Module {}
    "#,
    );
    env.write(
        "test.ts",
        r#"
        import {Component, Directive} from '@angular/core';

        @Directive({
          selector: '[dir]',
          standalone: false,
        })
        export class Dir {}

        @Component({
          selector: 'test',
          template: '<div dir>Test</div>',
          standalone: false,
        })
        export class Comp {}
    "#,
    );
    env.drive_main();
    assert!(
        !Regex::new(r#"import \* as i[0-9] from ['"]\./test['"]"#)
            .unwrap()
            .is_match(&env.get_contents("test.js"))
    );
}

#[test]
fn should_generate_export_as_declarations() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Directive} from '@angular/core';

        @Directive({
          selector: '[test]',
          exportAs: 'foo',
          standalone: false,
        })
        class Dir {}
    "#,
    );
    env.drive_main();
    assert!(env.get_contents("test.js").contains(r#"exportAs: ["foo"]"#));
}

#[test]
fn should_generate_multiple_export_as_declarations() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Directive} from '@angular/core';

        @Directive({
          selector: '[test]',
          exportAs: 'foo, bar',
          standalone: false,
        })
        class Dir {}
    "#,
    );
    env.drive_main();
    assert!(env.get_contents("test.js").contains(r#"exportAs: ["foo", "bar"]"#));
}

#[test]
fn should_compile_a_banana_in_a_box_inside_of_a_template() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictTemplates": false }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          template: '<div *tmpl [(bananaInABox)]="prop"></div>',
          selector: 'test',
          standalone: false,
        })
        class TestCmp {}
    "#,
    );
    env.drive_main();
}

#[test]
fn generates_inherited_factory_definitions() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Injectable} from '@angular/core';

        class Dep {}

        @Injectable()
        class Base {
          constructor(dep: Dep) {}
        }

        @Injectable()
        class Child extends Base {}

        @Injectable()
        class GrandChild extends Child {
          constructor() {
            super(null!);
          }
        }
    "#,
    );

    env.drive_main();
    let js_contents = env.get_contents("test.js");
    assert!(
        Regex::new(r"function Base_Factory\(__ngFactoryType__\) \{ (?:/\* @ts-ignore \*/\s*)?return new \(__ngFactoryType__ \|\| Base\)\(i0\.ɵɵinject\(Dep\)\); \}")
            .unwrap()
            .is_match(&js_contents)
    );
    assert!(
        Regex::new(r"\(\(\) => \{\s*let ɵChild_BaseFactory;\s*return function Child_Factory\(__ngFactoryType__\) \{\s*return \(ɵChild_BaseFactory \|\| \(ɵChild_BaseFactory = i0\.ɵɵgetInheritedFactory\(Child\)\)\)\(\(?__ngFactoryType__ \|\| Child\)?\);\s*\};\s*\}\)\(\);")
            .unwrap()
            .is_match(&js_contents),
        "{js_contents}"
    );
    assert!(js_contents.contains(
        "function GrandChild_Factory(__ngFactoryType__) { return new (__ngFactoryType__ || GrandChild)(); }"
    ));
}

#[test]
fn generates_base_factories_for_directives() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Directive} from '@angular/core';

        @Directive({
          selector: '[base]',
        })
        class Base {}

        @Directive({
          selector: '[test]',
        })
        class Dir extends Base {
        }
    "#,
    );
    env.drive_main();
    assert!(
        Regex::new(r"/\*@__PURE__\*/ \(\(\) => \{\s*let ɵDir_BaseFactory;\s*return function Dir_Factory\(__ngFactoryType__\) \{\s*return \(ɵDir_BaseFactory \|\| \(ɵDir_BaseFactory = i0\.ɵɵgetInheritedFactory\(Dir\)\)\)\(\(?__ngFactoryType__ \|\| Dir\)?\);\s*\};\s*\}\)\(\);")
            .unwrap()
            .is_match(&env.get_contents("test.js"))
    );
}

#[test]
fn should_wrap_directives_in_component_metadata_in_closure_when_forward_references_are_present() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component, NgModule} from '@angular/core';

        @Component({
          selector: 'cmp-a',
          template: '<cmp-b></cmp-b>',
          standalone: false,
        })
        class CmpA {}

        @Component({
          selector: 'cmp-b',
          template: 'This is B',
          standalone: false,
        })
        class CmpB {}

        @NgModule({
          declarations: [CmpA, CmpB],
        })
        class Module {}
    "#,
    );
    env.drive_main();
    assert!(env.get_contents("test.js").contains("dependencies: () => [CmpB]"));
}

#[test]
fn should_wrap_set_class_metadata_in_iife_with_ng_dev_mode_guard() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Injectable} from '@angular/core';

        @Injectable({providedIn: 'root'})
        export class Service {}
      "#,
    );
    env.drive_main();
    let js_contents = trim(&env.get_contents("test.js"));
    assert!(
        Regex::new(r#"\(\(\) => \{ \(typeof ngDevMode === "undefined" \|\| ngDevMode\) && i0\.ɵsetClassMetadata\(Service, \[\{ type: Injectable, args: \[\{ providedIn: ['"]root['"] \}\] \}\], null, null\); \}\)\(\);"#)
            .unwrap()
            .is_match(&js_contents),
        "{js_contents}"
    );
}

#[test]
fn should_not_include_schemas_in_component_and_module_defs() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component, NgModule, NO_ERRORS_SCHEMA} from '@angular/core';
        @Component({
          selector: 'comp',
          template: '<custom-el></custom-el>',
          standalone: false,
        })
        class MyComp {}
        @NgModule({
          declarations: [MyComp],
          schemas: [NO_ERRORS_SCHEMA],
        })
        class MyModule {}
      "#,
    );
    env.drive_main();
    let js_contents = trim(&env.get_contents("test.js"));
    assert!(js_contents.contains(&trim(
        r#"
        MyComp.ɵcmp = /*@__PURE__*/ i0.ɵɵdefineComponent({
          type: MyComp,
          selectors: [["comp"]],
          standalone: false,
          decls: 1,
          vars: 0,
          template: function MyComp_Template(rf, ctx) {
            if (rf & 1) {
              i0.ɵɵelement(0, "custom-el");
            }
          },
          encapsulation: 2
        });
      "#
    )));
    assert!(js_contents.contains("MyModule.ɵmod = /*@__PURE__*/ i0.ɵɵdefineNgModule({ type: MyModule });"));
}

const ALL_TYPES_SNIPPET: &str = r#"
      import {Component, Directive, Injectable, NgModule, Pipe} from '@angular/core';

      @Component({selector: 'cmp', template: 'I am a component!', standalone: false}) class TestComponent {}
      @Directive({selector: 'dir', standalone: false}) class TestDirective {}
      @Injectable() class TestInjectable {}
      @NgModule({declarations: [TestComponent, TestDirective]}) class TestNgModule {}
      @Pipe({name: 'pipe', standalone: false}) class TestPipe {}
"#;

#[test]
fn should_emit_set_ngmodule_scope_calls_for_ngmodules_by_default() {
    let mut env = setup_env();
    env.write("test.ts", ALL_TYPES_SNIPPET);
    env.drive_main();
    assert!(env.get_contents("test.js").contains("ɵsetNgModuleScope(TestNgModule, "));
}

#[test]
fn should_emit_set_ngmodule_scope_calls_for_ngmodules_when_support_jit_mode_is_true() {
    let mut env = setup_env();
    env.tsconfig(json!({ "supportJitMode": true }), None, None);
    env.write("test.ts", ALL_TYPES_SNIPPET);
    env.drive_main();
    assert!(env.get_contents("test.js").contains("ɵsetNgModuleScope(TestNgModule, "));
}

#[test]
fn should_not_emit_set_ngmodule_scope_calls_for_ngmodules_when_support_jit_mode_is_false() {
    let mut env = setup_env();
    env.tsconfig(json!({ "supportJitMode": false }), None, None);
    env.write("test.ts", ALL_TYPES_SNIPPET);
    env.drive_main();
    assert!(!env.get_contents("test.js").contains("ɵsetNgModuleScope("));
}

#[test]
fn should_emit_set_class_metadata_calls_for_all_types_by_default() {
    let mut env = setup_env();
    env.write("test.ts", ALL_TYPES_SNIPPET);
    env.drive_main();
    let js = env.get_contents("test.js");
    for cls in [
        "TestComponent",
        "TestDirective",
        "TestInjectable",
        "TestNgModule",
        "TestPipe",
    ] {
        assert!(js.contains(&format!("ɵsetClassMetadata({cls}, ")));
    }
}

#[test]
fn should_emit_set_class_metadata_calls_for_all_types_when_support_test_bed_is_true() {
    let mut env = setup_env();
    env.tsconfig(json!({ "supportTestBed": true }), None, None);
    env.write("test.ts", ALL_TYPES_SNIPPET);
    env.drive_main();
    let js = env.get_contents("test.js");
    for cls in [
        "TestComponent",
        "TestDirective",
        "TestInjectable",
        "TestNgModule",
        "TestPipe",
    ] {
        assert!(js.contains(&format!("ɵsetClassMetadata({cls}, ")));
    }
}

#[test]
fn should_not_emit_set_class_metadata_calls_for_all_types_when_support_test_bed_is_false() {
    let mut env = setup_env();
    env.tsconfig(json!({ "supportTestBed": false }), None, None);
    env.write("test.ts", ALL_TYPES_SNIPPET);
    env.drive_main();
    assert!(!env.get_contents("test.js").contains("ɵsetClassMetadata("));
}

#[test]
fn should_use_imported_types_in_set_class_metadata_if_they_can_be_represented_as_values() {
    let mut env = setup_env();
    env.write("types.ts", "export class MyTypeA {}\nexport class MyTypeB {}");
    env.write(
        "test.ts",
        r#"
      import {Component, Inject, Injectable} from '@angular/core';
      import {MyTypeA, MyTypeB} from './types';

      @Injectable({providedIn: 'root'})
      export class SomeService {
        constructor(arg: MyTypeA) {}
      }

      @Component({
        selector: 'some-comp',
        template: '...',
      })
      export class SomeComp {
        constructor(@Inject('arg-token') arg: MyTypeB) {}
      }
    "#,
    );
    env.drive_main();
    let js = trim(&env.get_contents("test.js"));
    assert!(set_class_metadata_reg_exp(r"type: (?:i1\.MyTypeA|MyTypeA)").is_match(&js));
    assert!(set_class_metadata_reg_exp(r"type: (?:i1\.MyTypeB|MyTypeB)").is_match(&js));
}

#[test]
fn should_use_imported_types_in_set_class_metadata_when_imported_as_namespace() {
    let mut env = setup_env();
    env.write("types.ts", "export class MyTypeA {}\nexport class MyTypeB {}");
    env.write(
        "test.ts",
        r#"
         import {Component, Inject, Injectable} from '@angular/core';
         import * as types from './types';

         @Injectable({providedIn: 'root'})
         export class SomeService {
           constructor(arg: types.MyTypeA) {}
         }

         @Component({
           selector: 'some-comp',
           template: '...',
         })
         export class SomeComp {
           constructor(@Inject('arg-token') arg: types.MyTypeB) {}
         }
      "#,
    );
    env.drive_main();
    let js = trim(&env.get_contents("test.js"));
    assert!(set_class_metadata_reg_exp(r"type: (?:i1|types)\.MyTypeA").is_match(&js));
    assert!(set_class_metadata_reg_exp(r"type: (?:i1|types)\.MyTypeB").is_match(&js));
}

#[test]
fn should_use_default_imported_types_if_they_can_be_represented_as_values() {
    let mut env = setup_env();
    env.write(
        "types.ts",
        "export default class Default {}\nexport class Other {}",
    );
    env.write(
        "test.ts",
        r#"
            import {Component} from '@angular/core';
            import {Other} from './types';
            import Default from './types';

            @Component({selector: 'test', template: 'test'})
            export class SomeCmp {
              constructor(arg: Default, other: Other) {}
            }
         "#,
    );
    env.drive_main();
    let js = trim(&env.get_contents("test.js"));
    assert!(js.contains("i0.ɵɵdirectiveInject(Default)"), "{js}");
    assert!(Regex::new(r"i0\.ɵɵdirectiveInject\((?:i1\.Other|Other)\)").unwrap().is_match(&js));
    assert!(set_class_metadata_reg_exp("type: Default").is_match(&js));
    assert!(set_class_metadata_reg_exp(r"type: (?:i1\.Other|Other)").is_match(&js));
}

#[test]
fn should_not_throw_when_using_an_svg_specific_title_tag() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component, NgModule} from '@angular/core';
        @Component({
          template: `
            <svg>
              <rect>
                <svg:title>I'm a title tag</svg:title>
              </rect>
            </svg>
          `,
          standalone: false,
        })
        export class SvgCmp {}
        @NgModule({
          declarations: [SvgCmp],
        })
        export class SvgModule {}
      "#,
    );
    assert!(env.drive_diagnostics().is_empty());
}
