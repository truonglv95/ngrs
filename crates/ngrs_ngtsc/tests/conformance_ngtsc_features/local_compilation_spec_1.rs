//! 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/local_compilation_spec.ts`
//! — Part 1 of 2 (first 38 `it(...)` cases, lines 43–1376).

use serde_json::{Value as JsonValue, json};

use crate::test_env::{NgtscTestEnvironment, TestEnvOptions};

fn setup() -> NgtscTestEnvironment {
    let env = NgtscTestEnvironment::setup(TestEnvOptions::default());
    tsconfig(&env, json!({}));
    env
}

fn tsconfig(env: &NgtscTestEnvironment, extra_opts: JsonValue) {
    let mut ng_opts = serde_json::Map::new();
    ng_opts.insert("compilationMode".to_owned(), json!("experimental-local"));
    if let JsonValue::Object(map) = extra_opts {
        for (k, v) in map {
            ng_opts.insert(k, v);
        }
    }
    env.tsconfig(JsonValue::Object(ng_opts));
}

#[test]
fn should_produce_no_ts_semantic_diagnostics() {
    let env = setup();
    env.write(
        "test.ts",
        r"
        import {SubExternalStuff} from './some-where';
        ",
    );

    env.drive_main();
    let diags = env.drive_diagnostics();

    assert!(diags.is_empty(), "{diags:?}");
}

mod extra_imports_generation {
    use super::*;

    fn setup_extra_imports() -> NgtscTestEnvironment {
        let env = NgtscTestEnvironment::setup(TestEnvOptions::default());
        tsconfig(&env, json!({"generateExtraImportsInLocalMode": true}));
        env
    }

    #[test]
    fn should_only_include_ng_module_external_import_as_global_import() {
        let env = setup_extra_imports();
        env.write(
            "comp1.ts",
            r"
        import {Component} from '@angular/core';

        @Component({template:''})
        export class Comp1 {
        }
        ",
        );
        env.write(
            "module1.ts",
            r"
        import {NgModule} from '@angular/core';

        import {Comp1} from './comp1';

        @NgModule({declarations:[Comp1]})
        export class Module1 {
        }
        ",
        );
        env.write(
            "a.ts",
            r"
        import {NgModule} from '@angular/core';
        import {SomeExternalStuff} from '/some_external_file';
        import {SomeExternalStuff2} from '/some_external_file2';

        import {BModule} from './b';

        @NgModule({imports: [SomeExternalStuff, BModule]})
        export class AModule {
        }
        ",
        );
        env.write(
            "b.ts",
            r"
        import {NgModule} from '@angular/core';

        @NgModule({})
        export class BModule {
        }
        ",
        );

        env.drive_main();
        let comp1_contents = env.get_contents("comp1.js");

        assert!(
            comp1_contents.contains("import \"/some_external_file\""),
            "{comp1_contents}"
        );
        assert!(
            !comp1_contents.contains("import \"/some_external_file2\""),
            "{comp1_contents}"
        );
        assert!(
            !comp1_contents.contains("import \"./b\""),
            "{comp1_contents}"
        );
    }

    #[test]
    fn should_include_global_imports_only_in_the_eligible_files() {
        let env = setup_extra_imports();
        env.write(
            "module_and_comp.ts",
            r"
        import {NgModule, Component} from '@angular/core';

        @Component({template: ''})
        export class Comp3 {
        }

        @NgModule({declarations:[Comp3]})
        export class Module3 {
        }
        ",
        );
        env.write(
            "standalone_comp.ts",
            r"
        import {Component} from '@angular/core';

        @Component({template: ''})
        export class Comp2 {
        }
        ",
        );
        env.write(
            "comp1.ts",
            r"
        import {Component} from '@angular/core';

        @Component({template:''})
        export class Comp1 {
        }
        ",
        );
        env.write(
            "module1.ts",
            r"
        import {NgModule} from '@angular/core';

        import {Comp1} from './comp1';

        @NgModule({declarations:[Comp1]})
        export class Module1 {
        }
        ",
        );
        env.write(
            "a.ts",
            r"
        import {NgModule} from '@angular/core';
        import {SomeExternalStuff} from '/some_external_file';
        import {SomeExternalStuff2} from '/some_external_file2';

        import {BModule} from './b';

        @NgModule({imports: [SomeExternalStuff, BModule]})
        export class AModule {
        }
        ",
        );
        env.write(
            "b.ts",
            r"
        import {NgModule} from '@angular/core';

        @NgModule({})
        export class BModule {
        }
        ",
        );
        env.write(
            "c.ts",
            r"
        // Some code
        ",
        );

        env.drive_main();

        assert!(env.get_contents("comp1.js").contains("import \"/some_external_file\""));
        assert!(!env.get_contents("standalone_comp.js").contains("import \"/some_external_file\""));
        assert!(!env.get_contents("module_and_comp.js").contains("import \"/some_external_file\""));
        assert!(!env.get_contents("a.js").contains("import \"/some_external_file\""));
        assert!(!env.get_contents("c.js").contains("import \"/some_external_file\""));
    }

    #[test]
    fn should_include_ng_module_namespace_external_import_as_global_import() {
        let env = setup_extra_imports();
        env.write(
            "comp1.ts",
            r"
        import {Component} from '@angular/core';

        @Component({template:''})
        export class Comp1 {
        }
        ",
        );
        env.write(
            "module1.ts",
            r"
        import {NgModule} from '@angular/core';

        import {Comp1} from './comp1';

        @NgModule({declarations:[Comp1]})
        export class Module1 {
        }
        ",
        );
        env.write(
            "a.ts",
            r"
        import {NgModule} from '@angular/core';
        import * as n from '/some_external_file';

        import {BModule} from './b';

        @NgModule({imports: [n.SomeExternalStuff]})
        export class AModule {
        }
        ",
        );
        env.write(
            "test.ts",
            r"
        // Some code
        ",
        );

        env.drive_main();

        assert!(env.get_contents("comp1.js").contains("import \"/some_external_file\""));
    }

    #[test]
    fn should_include_nested_ng_module_external_import_as_global_import_case_of_named_import() {
        let env = setup_extra_imports();
        env.write(
            "comp1.ts",
            r"
        import {Component} from '@angular/core';

        @Component({template:''})
        export class Comp1 {
        }
        ",
        );
        env.write(
            "module1.ts",
            r"
        import {NgModule} from '@angular/core';

        import {Comp1} from './comp1';

        @NgModule({declarations:[Comp1]})
        export class Module1 {
        }
        ",
        );
        env.write(
            "a.ts",
            r"
        import {NgModule} from '@angular/core';
        import {SomeExternalStuff} from '/some_external_file';

        import {BModule} from './b';

        @NgModule({imports: [[[SomeExternalStuff]]]})
        export class AModule {
        }
        ",
        );

        env.drive_main();

        assert!(env.get_contents("comp1.js").contains("import \"/some_external_file\""));
    }

    #[test]
    fn should_include_nested_ng_module_external_import_as_global_import_case_of_namespace_import() {
        let env = setup_extra_imports();
        env.write(
            "comp1.ts",
            r"
        import {Component} from '@angular/core';

        @Component({template:''})
        export class Comp1 {
        }
        ",
        );
        env.write(
            "module1.ts",
            r"
        import {NgModule} from '@angular/core';

        import {Comp1} from './comp1';

        @NgModule({declarations:[Comp1]})
        export class Module1 {
        }
        ",
        );
        env.write(
            "a.ts",
            r"
        import {NgModule} from '@angular/core';
        import * as n from '/some_external_file';

        import {BModule} from './b';

        @NgModule({imports: [[[n.SomeExternalStuff]]]})
        export class AModule {
        }
        ",
        );

        env.drive_main();

        assert!(env.get_contents("comp1.js").contains("import \"/some_external_file\""));
    }

    #[test]
    fn should_include_ng_module_external_imports_as_global_imports_case_of_multiple_nested_imports_including_named_and_namespace_imports()
    {
        let env = setup_extra_imports();
        env.write(
            "comp1.ts",
            r"
        import {Component} from '@angular/core';

        @Component({template:''})
        export class Comp1 {
        }
        ",
        );
        env.write(
            "module1.ts",
            r"
        import {NgModule} from '@angular/core';

        import {Comp1} from './comp1';

        @NgModule({declarations:[Comp1]})
        export class Module1 {
        }
        ",
        );
        env.write(
            "a.ts",
            r"
        import {NgModule} from '@angular/core';
        import {SomeExternalStuff} from '/some_external_file';
        import * as n from '/some_external_file2';

        import {BModule} from './b';

        @NgModule({imports: [[SomeExternalStuff], [n.SomeExternalStuff]]})
        export class AModule {
        }
        ",
        );

        env.drive_main();

        let comp1 = env.get_contents("comp1.js");
        assert!(comp1.contains("import \"/some_external_file\""), "{comp1}");
        assert!(comp1.contains("import \"/some_external_file2\""), "{comp1}");
    }

    #[test]
    fn should_include_extra_import_for_the_local_component_dependencies_component_directive_and_pipe()
    {
        let env = setup_extra_imports();
        env.write(
            "internal_comp.ts",
            r"
        import {Component} from '@angular/core';

        @Component({
          template: '...',
          selector: 'internal-comp',
          standalone: false,
        })
        export class InternalComp {
        }
        ",
        );
        env.write(
            "internal_dir.ts",
            r"
        import {Directive} from '@angular/core';

        @Directive({
          selector: '[internal-dir]',
          standalone: false,
        })
        export class InternalDir {
        }
        ",
        );
        env.write(
            "internal_pipe.ts",
            r"
        import {Pipe, PipeTransform} from '@angular/core';

        @Pipe({
          name: 'internalPipe',
          standalone: false,
        })
        export class InternalPipe implements PipeTransform {
          transform(value: number): number {
            return value*2;
          }
        }
        ",
        );
        env.write(
            "internal_module.ts",
            r"
        import {NgModule} from '@angular/core';

        import {InternalComp} from './internal_comp';
        import {InternalDir} from './internal_dir';
        import {InternalPipe} from './internal_pipe';

        @NgModule({declarations: [InternalComp, InternalDir, InternalPipe], exports: [InternalComp, InternalDir, InternalPipe]})
        export class InternalModule {
        }
        ",
        );
        env.write(
            "main_comp.ts",
            r"
        import {Component} from '@angular/core';

        @Component({template: '<internal-comp></internal-comp> <span internal-dir></span> <span>{{2 | internalPipe}}</span>'})
        export class MainComp {
        }
        ",
        );
        env.write(
            "main_module.ts",
            r"
        import {NgModule} from '@angular/core';

        import {MainComp} from './main_comp';
        import {InternalModule} from './internal_module';

        @NgModule({declarations: [MainComp], imports: [InternalModule]})
        export class MainModule {
        }
        ",
        );

        env.drive_main();

        let main_comp = env.get_contents("main_comp.js");
        assert!(main_comp.contains("import \"./internal_comp\""), "{main_comp}");
        assert!(main_comp.contains("import \"./internal_dir\""), "{main_comp}");
        assert!(main_comp.contains("import \"./internal_pipe\""), "{main_comp}");
    }

    #[test]
    fn should_not_include_extra_import_and_remote_scope_runtime_for_the_local_component_dependencies_when_cycle_is_produced()
    {
        let env = setup_extra_imports();
        env.write(
            "internal_comp.ts",
            r"
        import {Component} from '@angular/core';
        import {cycleCreatingDep} from './main_comp';

        @Component({template: '...', selector: 'internal-comp'})
        export class InternalComp {
        }
        ",
        );
        env.write(
            "internal_module.ts",
            r"
        import {NgModule} from '@angular/core';

        import {InternalComp} from 'internal_comp';

        @NgModule({declarations: [InternalComp], exports: [InternalComp]})
        export class InternalModule {
        }
        ",
        );
        env.write(
            "main_comp.ts",
            r"
        import {Component} from '@angular/core';

        @Component({template: '<internal-comp></internal-comp>'})
        export class MainComp {
        }
        ",
        );
        env.write(
            "main_module.ts",
            r"
        import {NgModule} from '@angular/core';

        import {MainComp} from 'main_comp';
        import {InternalModule} from 'internal_module';

        @NgModule({declarations: [MainComp], imports: [InternalModule]})
        export class MainModule {
        }
        ",
        );

        env.drive_main();

        assert!(!env.get_contents("main_comp.js").contains("import \"internal_comp\""));
        assert!(!env.get_contents("main_module.js").contains("ɵɵsetComponentScope"));
    }
}

mod ng_module_injector_def {
    use super::*;

    #[test]
    fn should_produce_empty_injector_def_imports_when_module_has_no_imports_exports() {
        let env = setup();
        env.write(
            "test.ts",
            r"
        import {NgModule} from '@angular/core';

        @NgModule({})
        export class MainModule {
        }
        ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains("MainModule.ɵinj = /*@__PURE__*/ i0.ɵɵdefineInjector({})"),
            "{js_contents}"
        );
    }

    #[test]
    fn should_include_raw_module_imports_array_elements_including_forward_refs_in_the_injector_def_imports()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
        import {NgModule, forwardRef} from '@angular/core';
        import {SubModule1} from './some-where';
        import {SubModule2} from './another-where';

        @NgModule({})
        class LocalModule1 {}

        @NgModule({
          imports: [SubModule1, forwardRef(() => SubModule2), LocalModule1, forwardRef(() => LocalModule2)],
        })
        export class MainModule {
        }

        @NgModule({})
        class LocalModule2 {}
        ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains(
                "MainModule.ɵinj = /*@__PURE__*/ i0.ɵɵdefineInjector({ imports: [SubModule1, forwardRef(() => SubModule2), LocalModule1, forwardRef(() => LocalModule2)] })"
            ),
            "{js_contents}"
        );
    }

    #[test]
    fn should_include_non_array_raw_module_imports_as_it_is_in_the_injector_def_imports() {
        let env = setup();
        env.write(
            "test.ts",
            r"
        import {NgModule, forwardRef} from '@angular/core';
        import {SubModule1} from './some-where';
        import {SubModule2} from './another-where';

        const NG_IMPORTS = [SubModule1, forwardRef(() => SubModule2), LocalModule1, forwardRef(() => LocalModule2)];

        @NgModule({})
        class LocalModule1 {}

        @NgModule({
          imports: NG_IMPORTS,
        })
        export class MainModule {
        }

        @NgModule({})
        class LocalModule2 {}
        ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains(
                "MainModule.ɵinj = /*@__PURE__*/ i0.ɵɵdefineInjector({ imports: [NG_IMPORTS] })"
            ),
            "{js_contents}"
        );
    }

    #[test]
    fn should_include_raw_module_exports_array_elements_including_forward_refs_in_the_injector_def_imports()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
        import {NgModule, forwardRef} from '@angular/core';
        import {SubModule1} from './some-where';
        import {SubModule2} from './another-where';

        @NgModule({})
        class LocalModule1 {}

        @NgModule({
          exports: [SubModule1, forwardRef(() => SubModule2), LocalModule1, forwardRef(() => LocalModule2)],
        })
        export class MainModule {
        }

        @NgModule({})
        class LocalModule2 {}
        ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains(
                "MainModule.ɵinj = /*@__PURE__*/ i0.ɵɵdefineInjector({ imports: [SubModule1, forwardRef(() => SubModule2), LocalModule1, forwardRef(() => LocalModule2)] })"
            ),
            "{js_contents}"
        );
    }

    #[test]
    fn should_include_non_array_raw_module_exports_including_forward_refs_in_the_injector_def_imports()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
        import {NgModule, forwardRef} from '@angular/core';
        import {SubModule1} from './some-where';
        import {SubModule2} from './another-where';

        const NG_EXPORTS = [SubModule1, forwardRef(() => SubModule2), LocalModule1, forwardRef(() => LocalModule2)];

        @NgModule({})
        class LocalModule1 {}

        @NgModule({
          exports: NG_EXPORTS,
        })
        export class MainModule {
        }

        @NgModule({})
        class LocalModule2 {}
        ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains(
                "MainModule.ɵinj = /*@__PURE__*/ i0.ɵɵdefineInjector({ imports: [NG_EXPORTS] })"
            ),
            "{js_contents}"
        );
    }

    #[test]
    fn should_concat_raw_module_imports_and_exports_arrays_including_forward_refs_in_the_injector_def_imports()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
        import {NgModule, forwardRef} from '@angular/core';
        import {SubModule1, SubModule2} from './some-where';
        import {SubModule3, SubModule4} from './another-where';

        @NgModule({
          imports: [SubModule1, forwardRef(() => SubModule2)],
          exports: [SubModule3, forwardRef(() => SubModule4)],
        })
        export class MainModule {
        }
        ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains(
                "MainModule.ɵinj = /*@__PURE__*/ i0.ɵɵdefineInjector({ imports: [SubModule1, forwardRef(() => SubModule2), SubModule3, forwardRef(() => SubModule4)] })"
            ),
            "{js_contents}"
        );
    }

    #[test]
    fn should_combines_non_array_raw_module_imports_and_exports_including_forward_refs_in_the_injector_def_imports()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
        import {NgModule, forwardRef} from '@angular/core';
        import {NG_IMPORTS} from './some-where';
        import {NG_EXPORTS} from './another-where';

        @NgModule({
          imports: NG_IMPORTS,
          exports: NG_EXPORTS,
        })
        export class MainModule {
        }
        ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains(
                "MainModule.ɵinj = /*@__PURE__*/ i0.ɵɵdefineInjector({ imports: [NG_IMPORTS, NG_EXPORTS] })"
            ),
            "{js_contents}"
        );
    }
}

mod component_dependencies {
    use super::*;

    #[test]
    fn should_generate_get_component_deps_factory_for_component_def_dependencies_for_non_standalone_component()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {NgModule, Component} from '@angular/core';

          @Component({
            selector: 'test-main',
            template: '<span>Hello world!</span>',
            standalone: false,
          })
          export class MainComponent {
          }

          @NgModule({
            declarations: [MainComponent],
          })
          export class MainModule {
          }
          ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains("dependencies: i0.ɵɵgetComponentDepsFactory(MainComponent)"),
            "{js_contents}"
        );
    }

    #[test]
    fn should_generate_get_component_deps_factory_with_raw_imports_as_second_param_for_component_def_dependencies_for_standalone_component_with_non_empty_imports()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Component, forwardRef} from '@angular/core';
          import {SomeThing} from 'some-where';
          import {SomeThing2} from 'some-where2';

          @Component({
            imports: [SomeThing, forwardRef(()=>SomeThing2)],
            selector: 'test-main',
            template: '<span>Hello world!</span>',
          })
          export class MainComponent {
          }
          ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains(
                "dependencies: i0.ɵɵgetComponentDepsFactory(MainComponent, [SomeThing, forwardRef(() => SomeThing2)])"
            ),
            "{js_contents}"
        );
    }

    #[test]
    fn should_generate_get_component_deps_factory_with_raw_non_array_imports_as_second_param_for_component_def_dependencies_for_standalone_component_with_non_empty_imports()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Component, forwardRef} from '@angular/core';
          import {SomeThing} from 'some-where';
          import {SomeThing2} from 'some-where2';

          const NG_IMPORTS = [SomeThing, forwardRef(()=>SomeThing2)];

          @Component({
            imports: NG_IMPORTS,
            selector: 'test-main',
            template: '<span>Hello world!</span>',
          })
          export class MainComponent {
          }
          ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains(
                "dependencies: i0.ɵɵgetComponentDepsFactory(MainComponent, NG_IMPORTS)"
            ),
            "{js_contents}"
        );
    }

    #[test]
    fn should_generate_get_component_deps_factory_with_empty_array_as_second_arg_for_standalone_component_with_empty_imports()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
      import {Component} from '@angular/core';

      @Component({
        imports: [],
        selector: 'test-main',
        template: '<span>Hello world!</span>',
      })
      export class MainComponent {
      }
      ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains("dependencies: i0.ɵɵgetComponentDepsFactory(MainComponent, [])"),
            "{js_contents}"
        );
    }

    #[test]
    fn should_not_generate_get_component_deps_factory_for_standalone_component_with_no_imports() {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Component} from '@angular/core';

          @Component({
            selector: 'test-main',
            template: '<span>Hello world!</span>',
          })
          export class MainComponent {
          }
          ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            !js_contents.contains("i0.ɵɵgetComponentDepsFactory"),
            "{js_contents}"
        );
    }
}

mod component_fields {
    use super::*;

    #[test]
    fn should_place_the_change_detection_as_it_is_into_the_component_def() {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Component} from '@angular/core';
          import {SomeWeirdThing} from 'some-where';

          @Component({
            changeDetection: SomeWeirdThing,
            template: '<span>Hello world!</span>',
          })
          export class MainComponent {
          }
          ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains("changeDetection: SomeWeirdThing"),
            "{js_contents}"
        );
    }

    #[test]
    fn should_place_the_correct_value_of_encapsulation_into_the_component_def_case_of_view_encapsulation_emulated_with_no_styles()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Component, ViewEncapsulation} from '@angular/core';

          @Component({
            encapsulation: ViewEncapsulation.Emulated,
            template: '<span>Hello world!</span>',
          })
          export class MainComponent {
          }
          ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(js_contents.contains("encapsulation: 2"), "{js_contents}");
    }

    #[test]
    fn should_place_the_correct_value_of_encapsulation_into_the_component_def_case_of_view_encapsulation_emulated_with_styles()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Component, ViewEncapsulation} from '@angular/core';

          @Component({
            encapsulation: ViewEncapsulation.Emulated,
            styles: ['color: blue'],
            template: '<span>Hello world!</span>',
          })
          export class MainComponent {
          }
          ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(!js_contents.contains("encapsulation: 0"), "{js_contents}");
        assert!(js_contents.contains("styles: [\"color: blue\"]"), "{js_contents}");
    }

    #[test]
    fn should_place_the_correct_value_of_encapsulation_into_the_component_def_case_of_view_encapsulation_shadow_dom()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Component, ViewEncapsulation} from '@angular/core';

          @Component({
            encapsulation: ViewEncapsulation.ShadowDom,
            template: '<span>Hello world!</span>',
          })
          export class MainComponent {
          }
          ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(js_contents.contains("encapsulation: 3"), "{js_contents}");
    }

    #[test]
    fn should_place_the_correct_value_of_encapsulation_into_the_component_def_case_of_view_encapsulation_none()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Component, ViewEncapsulation} from '@angular/core';

          @Component({
            encapsulation: ViewEncapsulation.None,
            template: '<span>Hello world!</span>',
          })
          export class MainComponent {
          }
          ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(js_contents.contains("encapsulation: 2"), "{js_contents}");
    }

    #[test]
    fn should_default_encapsulation_to_emulated() {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Component, ViewEncapsulation} from '@angular/core';

          @Component({
            template: '<span>Hello world!</span>',
          })
          export class MainComponent {
          }
          ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(js_contents.contains("encapsulation: 2"), "{js_contents}");
    }
}

mod constructor_injection_part_1 {
    use super::*;

    fn check_factory_call(js: &str, class_name: &str, fn_name: &str, extra_arg: &str) {
        assert!(
            js.contains(&format!(
                "{class_name}.ɵfac = function {class_name}_Factory(__ngFactoryType__) {{ /* @ts-ignore */\nreturn new (__ngFactoryType__ || {class_name})("
            )),
            "Missing factory header for {class_name} in:\n{js}"
        );
        assert!(
            js.contains(&format!("i0.ɵɵ{fn_name}(SomeService1{extra_arg})"))
                || js.contains(&format!("i0.ɵɵ{fn_name}(i1.SomeService1{extra_arg})")),
            "Missing SomeService1 inject in:\n{js}"
        );
        assert!(
            js.contains(&format!("i0.ɵɵ{fn_name}(SomeService2{extra_arg})")),
            "Missing SomeService2 inject in:\n{js}"
        );
        assert!(
            js.contains(&format!("i0.ɵɵ{fn_name}(SomeWhere3.SomeService3{extra_arg})"))
                || js.contains(&format!("i0.ɵɵ{fn_name}(i2.SomeService3{extra_arg})")),
            "Missing SomeService3 inject in:\n{js}"
        );
        assert!(
            js.contains(&format!("i0.ɵɵ{fn_name}(SomeWhere4.nested.SomeService4{extra_arg})"))
                || js.contains(&format!("i0.ɵɵ{fn_name}(i3.nested.SomeService4{extra_arg})")),
            "Missing SomeService4 inject in:\n{js}"
        );
        assert!(
            js.contains("i0.ɵɵinjectAttribute('title')")
                || js.contains("i0.ɵɵinjectAttribute(\"title\")"),
            "Missing injectAttribute('title') in:\n{js}"
        );
        assert!(
            js.contains(&format!("i0.ɵɵ{fn_name}(MESSAGE_TOKEN{extra_arg})); }};")),
            "Missing MESSAGE_TOKEN inject in:\n{js}"
        );
    }

    #[test]
    fn should_include_injector_types_with_all_possible_import_injection_styles_into_component_factory()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Component, NgModule, Attribute, Inject} from '@angular/core';
          import {SomeClass} from './some-where'
          import {SomeService1} from './some-where1'
          import SomeService2 from './some-where2'
          import * as SomeWhere3 from './some-where3'
          import * as SomeWhere4 from './some-where4'

          @Component({
            selector: 'test-main',
            template: '<span>Hello world</span>',
          })
          export class MainComponent {
            constructor(
              private someService1: SomeService1,
              private someService2: SomeService2,
              private someService3: SomeWhere3.SomeService3,
              private someService4: SomeWhere4.nested.SomeService4,
              @Attribute('title') title: string,
              @Inject(MESSAGE_TOKEN) tokenMessage: SomeClass,
              ) {}
          }

          @NgModule({
            declarations: [MainComponent],
          })
          export class MainModule {
          }
          ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");
        check_factory_call(&js_contents, "MainComponent", "directiveInject", "");
    }

    #[test]
    fn should_include_injector_types_with_all_possible_import_injection_styles_into_standalone_component_factory()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Component, NgModule, Attribute, Inject} from '@angular/core';
          import {SomeClass} from './some-where'
          import {SomeService1} from './some-where1'
          import SomeService2 from './some-where2'
          import * as SomeWhere3 from './some-where3'
          import * as SomeWhere4 from './some-where4'

          @Component({
            selector: 'test-main',
            template: '<span>Hello world</span>',
          })
          export class MainComponent {
            constructor(
              private someService1: SomeService1,
              private someService2: SomeService2,
              private someService3: SomeWhere3.SomeService3,
              private someService4: SomeWhere4.nested.SomeService4,
              @Attribute('title') title: string,
              @Inject(MESSAGE_TOKEN) tokenMessage: SomeClass,
              ) {}
          }
          ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");
        check_factory_call(&js_contents, "MainComponent", "directiveInject", "");
    }

    #[test]
    fn should_include_injector_types_with_all_possible_import_injection_styles_into_directive_factory()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Directive, NgModule, Attribute, Inject} from '@angular/core';
          import {SomeClass} from './some-where'
          import {SomeService1} from './some-where1'
          import SomeService2 from './some-where2'
          import * as SomeWhere3 from './some-where3'
          import * as SomeWhere4 from './some-where4'

          @Directive({
          })
          export class MainDirective {
            constructor(
              private someService1: SomeService1,
              private someService2: SomeService2,
              private someService3: SomeWhere3.SomeService3,
              private someService4: SomeWhere4.nested.SomeService4,
              @Attribute('title') title: string,
              @Inject(MESSAGE_TOKEN) tokenMessage: SomeClass,
              ) {}
          }

          @NgModule({
            declarations: [MainDirective],
          })
          export class MainModule {
          }
          ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");
        check_factory_call(&js_contents, "MainDirective", "directiveInject", "");
    }

    #[test]
    fn should_include_injector_types_with_all_possible_import_injection_styles_into_standalone_directive_factory()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Directive, Attribute, Inject} from '@angular/core';
          import {SomeClass} from './some-where'
          import {SomeService1} from './some-where1'
          import SomeService2 from './some-where2'
          import * as SomeWhere3 from './some-where3'
          import * as SomeWhere4 from './some-where4'

          @Directive()
          export class MainDirective {
            constructor(
              private someService1: SomeService1,
              private someService2: SomeService2,
              private someService3: SomeWhere3.SomeService3,
              private someService4: SomeWhere4.nested.SomeService4,
              @Attribute('title') title: string,
              @Inject(MESSAGE_TOKEN) tokenMessage: SomeClass,
              ) {}
          }
          ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");
        check_factory_call(&js_contents, "MainDirective", "directiveInject", "");
    }

    #[test]
    fn should_include_injector_types_with_all_possible_import_injection_styles_into_pipe_factory() {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Pipe, NgModule, Attribute, Inject} from '@angular/core';
          import {SomeClass} from './some-where'
          import {SomeService1} from './some-where1'
          import SomeService2 from './some-where2'
          import * as SomeWhere3 from './some-where3'
          import * as SomeWhere4 from './some-where4'

          @Pipe({name: 'pipe'})
          export class MainPipe {
            constructor(
              private someService1: SomeService1,
              private someService2: SomeService2,
              private someService3: SomeWhere3.SomeService3,
              private someService4: SomeWhere4.nested.SomeService4,
              @Attribute('title') title: string,
              @Inject(MESSAGE_TOKEN) tokenMessage: SomeClass,
              ) {}
          }

          @NgModule({
            declarations: [MainPipe],
          })
          export class MainModule {
          }
          ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");
        check_factory_call(&js_contents, "MainPipe", "directiveInject", ", 16");
    }

    #[test]
    fn should_include_injector_types_with_all_possible_import_injection_styles_into_standalone_pipe_factory()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Pipe, Attribute, Inject} from '@angular/core';
          import {SomeClass} from './some-where'
          import {SomeService1} from './some-where1'
          import SomeService2 from './some-where2'
          import * as SomeWhere3 from './some-where3'
          import * as SomeWhere4 from './some-where4'

          @Pipe({name: 'pipe'})
          export class MainPipe {
            constructor(
              private someService1: SomeService1,
              private someService2: SomeService2,
              private someService3: SomeWhere3.SomeService3,
              private someService4: SomeWhere4.nested.SomeService4,
              @Attribute('title') title: string,
              @Inject(MESSAGE_TOKEN) tokenMessage: SomeClass,
              ) {}
          }
          ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");
        check_factory_call(&js_contents, "MainPipe", "directiveInject", ", 16");
    }

    #[test]
    fn should_include_injector_types_with_all_possible_import_injection_styles_into_injectable_factory()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Injectable, Attribute, Inject} from '@angular/core';
          import {SomeClass} from './some-where'
          import {SomeService1} from './some-where1'
          import SomeService2 from './some-where2'
          import * as SomeWhere3 from './some-where3'
          import * as SomeWhere4 from './some-where4'

          @Injectable({
            providedIn: 'root',
          })
          export class MainService {
            constructor(
              private someService1: SomeService1,
              private someService2: SomeService2,
              private someService3: SomeWhere3.SomeService3,
              private someService4: SomeWhere4.nested.SomeService4,
              @Attribute('title') title: string,
              @Inject(MESSAGE_TOKEN) tokenMessage: SomeClass,
              ) {}
          }
          ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");
        check_factory_call(&js_contents, "MainService", "inject", "");
    }

    #[test]
    fn should_include_injector_types_with_all_possible_import_injection_styles_into_ng_module_factory()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Component, NgModule, Attribute, Inject} from '@angular/core';
          import {SomeClass} from './some-where'
          import {SomeService1} from './some-where1'
          import SomeService2 from './some-where2'
          import * as SomeWhere3 from './some-where3'
          import * as SomeWhere4 from './some-where4'

          @NgModule({
          })
          export class MainModule {
            constructor(
              private someService1: SomeService1,
              private someService2: SomeService2,
              private someService3: SomeWhere3.SomeService3,
              private someService4: SomeWhere4.nested.SomeService4,
              @Attribute('title') title: string,
              @Inject(MESSAGE_TOKEN) tokenMessage: SomeClass,
              ) {}
          }
          ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");
        check_factory_call(&js_contents, "MainModule", "inject", "");
    }

    #[test]
    fn should_generate_invalid_factory_for_injectable_when_type_parameter_types_are_used_as_token()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Injectable} from '@angular/core';

          @Injectable()
          export class MainService<S> {
            constructor(
              private someService1: S,
              ) {}
          }
          ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains(
                "MainService.ɵfac = function MainService_Factory(__ngFactoryType__) { i0.ɵɵinvalidFactory(); };"
            ),
            "{js_contents}"
        );
    }

    #[test]
    fn should_generate_invalid_factory_for_injectable_when_token_is_imported_as_type() {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Injectable} from '@angular/core';
          import {type MyService} from './somewhere';

          @Injectable()
          export class MainService {
            constructor(
              private myService: MyService,
              ) {}
          }
          ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains(
                "MainService.ɵfac = function MainService_Factory(__ngFactoryType__) { i0.ɵɵinvalidFactory(); };"
            ),
            "{js_contents}"
        );
    }

    #[test]
    fn should_generate_invalid_factory_for_injectable_when_token_is_a_type() {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Injectable} from '@angular/core';

          type MyService = {a:string};

          @Injectable()
          export class MainService {
            constructor(
              private myService: MyService,
              ) {}
          }
          ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains(
                "MainService.ɵfac = function MainService_Factory(__ngFactoryType__) { i0.ɵɵinvalidFactory(); };"
            ),
            "{js_contents}"
        );
    }
}
