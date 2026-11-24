//! 1:1 conformance specs for `_submodules/angular/packages/compiler-cli/test/ngtsc/local_compilation_spec.ts`.

use ngrs_ngtsc::diagnostics::{ErrorCode, ng_error_code};
use serde_json::{Value as JsonValue, json};

use crate::test_env::{NgtscTestEnvironment, TestEnvOptions, clean_newlines, extract_message};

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

mod constructor_injection_part_2 {
    use super::*;

    #[test]
    fn should_generate_invalid_factory_for_injectable_when_token_is_an_interface() {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Injectable} from '@angular/core';

          interface MyService {a:string}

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
    fn should_generate_invalid_factory_for_directive_without_selector_type_parameter_types_are_used_as_token()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Directive} from '@angular/core';

          @Directive()
          export class MyDirective<S> {
            constructor(
              private myService: S,
              ) {}
          }
          ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains(
                "MyDirective.ɵfac = function MyDirective_Factory(__ngFactoryType__) { i0.ɵɵinvalidFactory(); };"
            ),
            "{js_contents}"
        );
    }

    #[test]
    fn should_generate_invalid_factory_for_directive_without_selector_when_token_is_imported_as_type()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Directive} from '@angular/core';
          import {type MyService} from './somewhere';

          @Directive()
          export class MyDirective {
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
                "MyDirective.ɵfac = function MyDirective_Factory(__ngFactoryType__) { i0.ɵɵinvalidFactory(); };"
            ),
            "{js_contents}"
        );
    }

    #[test]
    fn should_generate_invalid_factory_for_directive_without_selector_when_token_is_a_type() {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Directive} from '@angular/core';

          type MyService = {a:string};

          @Directive()
          export class MyDirective {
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
                "MyDirective.ɵfac = function MyDirective_Factory(__ngFactoryType__) { i0.ɵɵinvalidFactory(); };"
            ),
            "{js_contents}"
        );
    }

    #[test]
    fn should_generate_invalid_factory_for_directive_without_selector_when_token_is_an_interface() {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Directive} from '@angular/core';

          interface MyService {a:string}

          @Directive()
          export class MyDirective {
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
                "MyDirective.ɵfac = function MyDirective_Factory(__ngFactoryType__) { i0.ɵɵinvalidFactory(); };"
            ),
            "{js_contents}"
        );
    }

    #[test]
    fn should_guard_unresolvable_constructor_parameter_types_in_class_metadata() {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Directive, Optional} from '@angular/core';
          import {SomeService1} from './some-where1'
          import SomeService2 from './some-where2'

          @Directive({
            selector: '[main]',
          })
          export class MainDirective {
            constructor(
              private someService1: SomeService1,
              @Optional() private someService2: SomeService2,
              ) {}
          }
          ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");
        let flat = clean_newlines(&js_contents);

        assert!(
            js_contents.contains("/* @ts-ignore */\n")
                && (flat.contains("() => [{ /* @ts-ignore */ type: SomeService1 }, { /* @ts-ignore */ type: SomeService2, decorators: [{ type: Optional }] }], null)")
                    || flat.contains("() => [{ /* @ts-ignore */ type: i1.SomeService1 }, { /* @ts-ignore */ type: SomeService2, decorators: [{ type: Optional }] }], null)")),
            "{js_contents}"
        );
    }

    #[test]
    fn should_not_guard_constructor_parameter_types_that_are_known_to_exist_at_runtime() {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Directive} from '@angular/core';

          export class SomeService {}

          @Directive({
            selector: '[main]',
          })
          export class MainDirective {
            constructor(private someService: SomeService) {}
          }
          ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains("() => [{ type: SomeService }], null)"),
            "{js_contents}"
        );
    }
}

mod local_compilation_unresolved_const_errors {
    use super::*;

    #[test]
    fn should_show_correct_error_message_when_using_an_external_symbol_for_component_template() {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Component} from '@angular/core';
          import {ExternalString} from './some-where';

          @Component({
            template: ExternalString,
          })
          export class Main {
          }
          ",
        );

        let errors = env.drive_diagnostics();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(
            errors[0].code,
            ng_error_code(ErrorCode::LocalCompilationUnresolvedConst)
        );
        assert_eq!(errors[0].length, Some(14));
        assert!(errors[0].related_information.is_empty());
        assert_eq!(
            errors[0].flatten_message(),
            "Unresolved identifier found for @Component.template field! Did you import this identifier from a file outside of the compilation unit? This is not allowed when Angular compiler runs in local mode. Possible solutions: 1) Move the declaration into a file within the compilation unit, 2) Inline the template, 3) Move the template into a separate .html file and include it using @Component.templateUrl"
        );
    }

    #[test]
    fn should_show_correct_error_message_when_using_an_external_symbol_for_component_styles_array()
    {
        let env = setup();
        env.write(
            "test.ts",
            r#"
          import {Component} from '@angular/core';
          import {ExternalString} from './some-where';

          const InternalStyle = "p{color:blue}";

          @Component({
            styles: [InternalStyle, ExternalString],
            template: '',
          })
          export class Main {
          }
          "#,
        );

        let errors = env.drive_diagnostics();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(
            errors[0].code,
            ng_error_code(ErrorCode::LocalCompilationUnresolvedConst)
        );
        assert_eq!(errors[0].length, Some(14));
        assert!(errors[0].related_information.is_empty());
        assert_eq!(
            errors[0].flatten_message(),
            "Unresolved identifier found for @Component.styles field! Did you import this identifier from a file outside of the compilation unit? This is not allowed when Angular compiler runs in local mode. Possible solutions: 1) Move the declarations into a file within the compilation unit, 2) Inline the styles, 3) Move the styles into separate files and include it using @Component.styleUrls"
        );
    }

    #[test]
    fn should_show_correct_error_message_when_using_an_external_symbol_for_component_styles() {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Component} from '@angular/core';
          import {ExternalString} from './some-where';

          @Component({
            styles: ExternalString,
            template: '',

          })
          export class Main {
          }
          ",
        );

        let errors = env.drive_diagnostics();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(
            errors[0].code,
            ng_error_code(ErrorCode::LocalCompilationUnresolvedConst)
        );
        assert_eq!(errors[0].length, Some(14));
        assert!(errors[0].related_information.is_empty());
        assert_eq!(
            errors[0].flatten_message(),
            "Unresolved identifier found for @Component.styles field! Did you import this identifier from a file outside of the compilation unit? This is not allowed when Angular compiler runs in local mode. Possible solutions: 1) Move the declarations into a file within the compilation unit, 2) Inline the styles, 3) Move the styles into separate files and include it using @Component.styleUrls"
        );
    }

    #[test]
    fn should_show_correct_error_message_when_using_an_external_symbol_for_component_selector() {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Component} from '@angular/core';
          import {ExternalString} from './some-where';

          @Component({
            selector: ExternalString,
            template: '',

          })
          export class Main {
          }
          ",
        );

        let errors = env.drive_diagnostics();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(
            errors[0].code,
            ng_error_code(ErrorCode::LocalCompilationUnresolvedConst)
        );
        assert_eq!(errors[0].length, Some(14));
        assert!(errors[0].related_information.is_empty());
        assert_eq!(
            errors[0].flatten_message(),
            "Unresolved identifier found for @Component.selector field! Did you import this identifier from a file outside of the compilation unit? This is not allowed when Angular compiler runs in local mode. Possible solutions: 1) Move the declarations into a file within the compilation unit, 2) Inline the selector"
        );
    }

    #[test]
    fn should_show_correct_error_message_when_using_an_external_symbol_for_component_host_listener_event_name_argument()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Component, HostListener} from '@angular/core';
          import {ExternalString} from './some-where';

          @Component({
            template: '',
          })
          export class Main {
            @HostListener(ExternalString, ['$event'])
            handle() {}
          }
          ",
        );

        let errors = env.drive_diagnostics();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(
            errors[0].code,
            ng_error_code(ErrorCode::LocalCompilationUnresolvedConst)
        );
        assert_eq!(errors[0].length, Some(14));
        assert!(errors[0].related_information.is_empty());
        assert_eq!(
            errors[0].flatten_message(),
            "Unresolved identifier found for @HostListener's event name argument! Did you import this identifier from a file outside of the compilation unit? This is not allowed when Angular compiler runs in local mode. Possible solutions: 1) Move the declaration into a file within the compilation unit, 2) Inline the argument"
        );
    }

    #[test]
    fn should_show_correct_error_message_when_using_an_external_symbol_for_directive_host_listener_event_name_argument()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Directive, HostListener} from '@angular/core';
          import {ExternalString} from './some-where';

          @Directive({selector: '[test]'})
          export class Main {
            @HostListener(ExternalString, ['$event'])
            handle() {}
          }
          ",
        );

        let errors = env.drive_diagnostics();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(
            errors[0].code,
            ng_error_code(ErrorCode::LocalCompilationUnresolvedConst)
        );
        assert_eq!(errors[0].length, Some(14));
        assert!(errors[0].related_information.is_empty());
        assert_eq!(
            errors[0].flatten_message(),
            "Unresolved identifier found for @HostListener's event name argument! Did you import this identifier from a file outside of the compilation unit? This is not allowed when Angular compiler runs in local mode. Possible solutions: 1) Move the declaration into a file within the compilation unit, 2) Inline the argument"
        );
    }

    #[test]
    fn should_show_correct_error_message_when_using_an_external_symbol_for_component_host_binding_argument()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Component, HostBinding} from '@angular/core';
          import {ExternalString} from './some-where';

          @Component({template: ''})
          export class Main {
            @HostBinding(ExternalString) id = 'some thing';
          }
          ",
        );

        let errors = env.drive_diagnostics();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(
            errors[0].code,
            ng_error_code(ErrorCode::LocalCompilationUnresolvedConst)
        );
        assert_eq!(errors[0].length, Some(14));
        assert!(errors[0].related_information.is_empty());
        assert_eq!(
            errors[0].flatten_message(),
            "Unresolved identifier found for @HostBinding's argument! Did you import this identifier from a file outside of the compilation unit? This is not allowed when Angular compiler runs in local mode. Possible solutions: 1) Move the declaration into a file within the compilation unit, 2) Inline the argument"
        );
    }

    #[test]
    fn should_show_correct_error_message_when_using_an_external_symbol_for_directive_host_binding_argument()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Directive, HostBinding} from '@angular/core';
          import {ExternalString} from './some-where';

          @Directive({selector: '[test]'})
          export class Main {
            @HostBinding(ExternalString) id = 'some thing';
          }
          ",
        );

        let errors = env.drive_diagnostics();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(
            errors[0].code,
            ng_error_code(ErrorCode::LocalCompilationUnresolvedConst)
        );
        assert_eq!(errors[0].length, Some(14));
        assert!(errors[0].related_information.is_empty());
        assert_eq!(
            errors[0].flatten_message(),
            "Unresolved identifier found for @HostBinding's argument! Did you import this identifier from a file outside of the compilation unit? This is not allowed when Angular compiler runs in local mode. Possible solutions: 1) Move the declaration into a file within the compilation unit, 2) Inline the argument"
        );
    }

    #[test]
    fn should_show_correct_error_message_when_using_an_external_symbol_for_directive_export_as_argument()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Directive} from '@angular/core';
          import {ExternalString} from './some-where';

          @Directive({selector: '[test]', exportAs: ExternalString})
          export class Main {}
          ",
        );

        let errors = env.drive_diagnostics();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(
            errors[0].code,
            ng_error_code(ErrorCode::LocalCompilationUnresolvedConst)
        );
        assert_eq!(errors[0].length, Some(14));
        assert!(errors[0].related_information.is_empty());
        assert_eq!(
            errors[0].flatten_message(),
            "Unresolved identifier found for exportAs field! Did you import this identifier from a file outside of the compilation unit? This is not allowed when Angular compiler runs in local mode. Possible solutions: 1) Move the declarations into a file within the compilation unit, 2) Inline the selector"
        );
    }
}

mod ng_module_bootstrap_def {
    use super::*;

    #[test]
    fn should_include_the_bootstrap_definition_in_set_ng_module_scope_instead_of_define_ng_module()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
        import {NgModule} from '@angular/core';
        import {App} from './some-where';

        @NgModule({
          declarations: [App],
          bootstrap: [App],
        })
        export class AppModule {
        }
        ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains("AppModule.ɵmod = /*@__PURE__*/ i0.ɵɵdefineNgModule({ type: AppModule });"),
            "{js_contents}"
        );
        assert!(
            js_contents.contains("ɵɵsetNgModuleScope(AppModule, { declarations: [App], bootstrap: [App] }); })();"),
            "{js_contents}"
        );
    }

    #[test]
    fn should_include_no_bootstrap_definition_in_set_ng_module_scope_if_the_ng_module_has_no_bootstrap_field()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
        import {NgModule} from '@angular/core';
        import {App} from './some-where';

        @NgModule({
          declarations: [App],
        })
        export class AppModule {
        }
        ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains("AppModule.ɵmod = /*@__PURE__*/ i0.ɵɵdefineNgModule({ type: AppModule });"),
            "{js_contents}"
        );
        assert!(
            js_contents.contains("ɵɵsetNgModuleScope(AppModule, { declarations: [App] }); })();"),
            "{js_contents}"
        );
    }
}

mod host_directives {
    use super::*;

    #[test]
    fn should_generate_component_host_directives_definition_without_input_and_output() {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Directive, Component} from '@angular/core';
          import {ExternalDirective} from 'some_where';
          import * as n from 'some_where2';

          @Directive({standalone: true})
          export class LocalDirective {
          }

          @Component({
            selector: 'my-comp',
            template: '',
            hostDirectives: [ExternalDirective, n.ExternalDirective, LocalDirective],
            standalone: false,
          })
          export class MyComp {}
        ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains("features: [i0.ɵɵHostDirectivesFeature([ExternalDirective, n.ExternalDirective, LocalDirective])]")
                || js_contents.contains("features: [i0.ɵɵHostDirectivesFeature([ExternalDirective, i1.ExternalDirective, LocalDirective])]")
                || js_contents.contains("features: [i0.ɵɵHostDirectivesFeature([ExternalDirective, i2.ExternalDirective, LocalDirective])]"),
            "{js_contents}"
        );
    }

    #[test]
    fn should_generate_component_host_directives_definition_for_externally_imported_directives_with_input_and_output()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Directive, Component} from '@angular/core';
          import {HostDir} from 'some_where';

          @Component({
            selector: 'my-comp',
            template: '',
            hostDirectives: [{
              directive: HostDir,
              inputs: ['value', 'color: colorAlias'],
              outputs: ['opened', 'closed: closedAlias'],
            }],
            standalone: false,
          })
          export class MyComp {}
        ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains(
                "features: [i0.ɵɵHostDirectivesFeature([{ directive: HostDir, inputs: [\"value\", \"value\", \"color\", \"colorAlias\"], outputs: [\"opened\", \"opened\", \"closed\", \"closedAlias\"] }])]"
            ),
            "{js_contents}"
        );
    }

    #[test]
    fn should_generate_component_host_directives_definition_for_local_directives_with_input_and_output()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Directive, Component} from '@angular/core';

          @Directive()
          export class LocalDirective {
          }

          @Component({
            selector: 'my-comp',
            template: '',
            hostDirectives: [{
              directive: LocalDirective,
              inputs: ['value', 'color: colorAlias'],
              outputs: ['opened', 'closed: closedAlias'],
            }],
            standalone: false,
          })
          export class MyComp {}
        ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains(
                "features: [i0.ɵɵHostDirectivesFeature([{ directive: LocalDirective, inputs: [\"value\", \"value\", \"color\", \"colorAlias\"], outputs: [\"opened\", \"opened\", \"closed\", \"closedAlias\"] }])]"
            ),
            "{js_contents}"
        );
    }

    #[test]
    fn should_generate_directive_host_directives_definitions() {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Directive, Component} from '@angular/core';
          import {ExternalDirective} from 'some_where';

          @Directive({hostDirectives: [ExternalDirective]})
          export class LocalDirective {}

          @Directive({hostDirectives: [LocalDirective]})
          export class LocalDirective2 {}
        ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains(
                "ɵɵdefineDirective({ type: LocalDirective, features: [i0.ɵɵHostDirectivesFeature([ExternalDirective])] });"
            ),
            "{js_contents}"
        );
        assert!(
            js_contents.contains(
                "ɵɵdefineDirective({ type: LocalDirective2, features: [i0.ɵɵHostDirectivesFeature([LocalDirective])] });"
            ),
            "{js_contents}"
        );
    }

    #[test]
    fn should_generate_host_directives_definition_with_forward_references_of_local_directives() {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Component, Directive, forwardRef, Input} from '@angular/core';

          @Component({
            selector: 'my-component',
            template: '',
            hostDirectives: [forwardRef(() => DirectiveB)],
            standalone: false,
          })
          export class MyComponent {
          }

          @Directive({
            hostDirectives: [{directive: forwardRef(() => DirectiveA), inputs: ['value']}],
          })
          export class DirectiveB {
          }

          @Directive({standalone: true})
          export class DirectiveA {
            @Input() value: any;
          }
        ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");
        let flat = clean_newlines(&js_contents);

        assert!(
            flat.contains("features: [i0.ɵɵHostDirectivesFeature(function () { return [DirectiveB]; })]"),
            "{js_contents}"
        );
        assert!(
            flat.contains("features: [i0.ɵɵHostDirectivesFeature(function () { return [{ directive: DirectiveA, inputs: [\"value\", \"value\"] }]; })]"),
            "{js_contents}"
        );
    }

    #[test]
    fn should_produce_fatal_diagnostics_for_host_directives_with_forward_references_of_externally_imported_directive()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Component, Directive, forwardRef} from '@angular/core';
          import {ExternalDirective} from 'some_where';

          @Component({
            selector: 'my-component',
            template: '',
            hostDirectives: [forwardRef(() => ExternalDirective)]
            //hostDirectives: [ExternalDirective]
          })
          export class MyComponent {
          }
        ",
        );

        let messages = env.drive_diagnostics();
        assert!(!messages.is_empty(), "Expected diagnostics");
        assert_eq!(
            messages[0].code,
            ng_error_code(ErrorCode::LocalCompilationUnsupportedExpression)
        );
        assert_eq!(
            extract_message(&messages[0]),
            "In local compilation mode, host directive cannot be an expression. Use an identifier instead"
        );
    }
}

mod input_transform {
    use super::*;

    #[test]
    fn should_generate_input_info_for_transform_function_imported_externally_using_name() {
        let env = setup();
        env.write(
            "test.ts",
            r"
        import {Component, NgModule, Input} from '@angular/core';
        import {externalFunc} from './some_where';

        @Component({
          template: '<span>{{x}}</span>',
        })
        export class Main {
          @Input({transform: externalFunc})
          x: string = '';
        }
     ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains("inputs: { x: [2, \"x\", \"x\", externalFunc] }"),
            "{js_contents}"
        );
    }

    #[test]
    fn should_generate_input_info_for_transform_function_imported_externally_using_namespace() {
        let env = setup();
        env.write(
            "test.ts",
            r"
        import {Component, NgModule, Input} from '@angular/core';
        import * as n from './some_where';

        @Component({
          template: '<span>{{x}}</span>',
        })
        export class Main {
          @Input({transform: n.externalFunc})
          x: string = '';
        }
     ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains("inputs: { x: [2, \"x\", \"x\", n.externalFunc] }"),
            "{js_contents}"
        );
    }

    #[test]
    fn should_generate_input_info_for_transform_function_defined_locally() {
        let env = setup();
        env.write(
            "test.ts",
            r"
        import {Component, NgModule, Input} from '@angular/core';

        @Component({
          template: '<span>{{x}}</span>',
        })
        export class Main {
          @Input({transform: localFunc})
          x: string = '';
        }

        function localFunc(value: string) {
          return value;
        }
     ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains("inputs: { x: [2, \"x\", \"x\", localFunc] }"),
            "{js_contents}"
        );
    }

    #[test]
    fn should_generate_input_info_for_inline_transform_function() {
        let env = setup();
        env.write(
            "test.ts",
            r"
        import {Component, NgModule, Input} from '@angular/core';

        @Component({
          template: '<span>{{x}}</span>',
        })
        export class Main {
          @Input({transform: (v: string) => v + 'TRANSFORMED!'})
          x: string = '';
        }
     ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains("inputs: { x: [2, \"x\", \"x\", (v) => v + 'TRANSFORMED!'] }")
                || js_contents
                    .contains("inputs: { x: [2, \"x\", \"x\", (v) => v + \"TRANSFORMED!\"] }"),
            "{js_contents}"
        );
    }

    #[test]
    fn should_not_check_inline_function_param_type() {
        let env = setup();
        env.write(
            "test.ts",
            r"
        import {Component, NgModule, Input} from '@angular/core';

        @Component({
          template: '<span>{{x}}</span>',
        })
        export class Main {
          @Input({transform: v => v + 'TRANSFORMED!'})
          x: string = '';
        }
     ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains("inputs: { x: [2, \"x\", \"x\", v => v + 'TRANSFORMED!'] }")
                || js_contents
                    .contains("inputs: { x: [2, \"x\", \"x\", v => v + \"TRANSFORMED!\"] }")
                || js_contents
                    .contains("inputs: { x: [2, \"x\", \"x\", (v) => v + 'TRANSFORMED!'] }")
                || js_contents
                    .contains("inputs: { x: [2, \"x\", \"x\", (v) => v + \"TRANSFORMED!\"] }"),
            "{js_contents}"
        );
    }
}

mod defer_local {
    use super::*;

    fn setup_defer() -> NgtscTestEnvironment {
        let env = NgtscTestEnvironment::setup(TestEnvOptions::default());
        tsconfig(&env, json!({"onlyExplicitDeferDependencyImports": true}));
        env
    }

    #[test]
    fn should_handle_component_deferred_imports_field() {
        let env = setup_defer();
        env.write(
            "deferred-a.ts",
            r"
          import {Component} from '@angular/core';
          @Component({
            selector: 'deferred-cmp-a',
            template: 'DeferredCmpA contents',
          })
          export class DeferredCmpA {
          }
        ",
        );
        env.write(
            "deferred-b.ts",
            r"
          import {Component} from '@angular/core';
          @Component({
            selector: 'deferred-cmp-b',
            template: 'DeferredCmpB contents',
          })
          export class DeferredCmpB {
          }
        ",
        );
        env.write(
            "test.ts",
            r"
          import {Component} from '@angular/core';
          import {DeferredCmpA} from './deferred-a';
          import {DeferredCmpB} from './deferred-b';
          @Component({
            deferredImports: { block1: [DeferredCmpA], block2: [DeferredCmpB] },
            template: `
              @defer (name block1) {
                <deferred-cmp-a />
              }
              @defer (name block2) {
                <deferred-cmp-b />
              }
            `,
          })
          export class AppCmp {
          }
        ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");
        let flat = clean_newlines(&js_contents);

        assert!(
            flat.contains("const AppCmp_Defer_1_DepsFn = () => [import(\"./deferred-a\").then((m) => m.DeferredCmpA)];")
                || flat.contains("const AppCmp_Defer_1_DepsFn = () => [import(\"./deferred-a\").then(m => m.DeferredCmpA)];")
                || flat.contains("const AppCmp_Defer_1_DepsFn = () => [ /* @ts-ignore */ import(\"./deferred-a\").then((m) => m.DeferredCmpA) ];")
                || flat.contains("const AppCmp_Defer_1_DepsFn = () => [/* @ts-ignore */ import(\"./deferred-a\").then(m => m.DeferredCmpA)];"),
            "{js_contents}"
        );
        assert!(
            flat.contains("const AppCmp_Defer_4_DepsFn = () => [import(\"./deferred-b\").then((m) => m.DeferredCmpB)];")
                || flat.contains("const AppCmp_Defer_4_DepsFn = () => [import(\"./deferred-b\").then(m => m.DeferredCmpB)];")
                || flat.contains("const AppCmp_Defer_4_DepsFn = () => [ /* @ts-ignore */ import(\"./deferred-b\").then((m) => m.DeferredCmpB) ];")
                || flat.contains("const AppCmp_Defer_4_DepsFn = () => [/* @ts-ignore */ import(\"./deferred-b\").then(m => m.DeferredCmpB)];"),
            "{js_contents}"
        );
        assert!(!js_contents.contains("from './deferred-a'") && !js_contents.contains("from \"./deferred-a\""), "{js_contents}");
        assert!(!js_contents.contains("from './deferred-b'") && !js_contents.contains("from \"./deferred-b\""), "{js_contents}");
        assert!(js_contents.contains("ɵɵdefer(1, 0, AppCmp_Defer_1_DepsFn);"), "{js_contents}");
        assert!(js_contents.contains("ɵɵdefer(4, 3, AppCmp_Defer_4_DepsFn);"), "{js_contents}");
        assert!(flat.contains("ɵsetClassMetadataAsync(AppCmp,"), "{js_contents}");
        assert!(flat.contains("(DeferredCmpA, DeferredCmpB) => {"), "{js_contents}");
    }

    #[test]
    fn should_handle_component_imports_field() {
        let env = setup_defer();
        env.write(
            "deferred-a.ts",
            r"
          import {Component} from '@angular/core';
          @Component({
            selector: 'deferred-cmp-a',
            template: 'DeferredCmpA contents',
          })
          export class DeferredCmpA {
          }
        ",
        );
        env.write(
            "test.ts",
            r"
          import {Component} from '@angular/core';
          import {DeferredCmpA} from './deferred-a';
          @Component({
            imports: [DeferredCmpA],
            template: `
              @defer {
                <deferred-cmp-a />
              }
            `,
          })
          export class AppCmp {
          }
        ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains("from './deferred-a'") || js_contents.contains("from \"./deferred-a\""),
            "{js_contents}"
        );
        assert!(js_contents.contains("ɵɵdefer(1, 0);"), "{js_contents}");
        assert!(js_contents.contains("ɵsetClassMetadata(AppCmp,"), "{js_contents}");
    }

    #[test]
    fn should_handle_defer_blocks_that_rely_on_deps_from_deferred_imports_and_imports() {
        let env = setup_defer();
        env.write(
            "eager-a.ts",
            r"
              import {Component} from '@angular/core';
              @Component({
                selector: 'eager-cmp-a',
                template: 'EagerCmpA contents',
              })
              export class EagerCmpA {
              }
            ",
        );
        env.write(
            "deferred-a.ts",
            r"
              import {Component} from '@angular/core';
              @Component({
                selector: 'deferred-cmp-a',
                template: 'DeferredCmpA contents',
              })
              export class DeferredCmpA {
              }
            ",
        );
        env.write(
            "deferred-b.ts",
            r"
              import {Component} from '@angular/core';
              @Component({
                selector: 'deferred-cmp-b',
                template: 'DeferredCmpB contents',
              })
              export class DeferredCmpB {
              }
            ",
        );
        env.write(
            "test.ts",
            r"
              import {Component} from '@angular/core';
              import {DeferredCmpA} from './deferred-a';
              import {DeferredCmpB} from './deferred-b';
              import {EagerCmpA} from './eager-a';
              @Component({
                imports: [EagerCmpA],
                deferredImports: { block1: [DeferredCmpA], block2: [DeferredCmpB] },
                template: `
                  @defer (name block1) {
                    <eager-cmp-a />
                    <deferred-cmp-a />
                  }
                  @defer (name block2) {
                    <eager-cmp-a />
                    <deferred-cmp-b />
                  }
                `,
              })
              export class AppCmp {
              }
            ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");
        let flat = clean_newlines(&js_contents);

        assert!(flat.contains("AppCmp_Defer_1_DepsFn") && flat.contains("import(\"./deferred-a\")"), "{js_contents}");
        assert!(flat.contains("AppCmp_Defer_4_DepsFn") && flat.contains("import(\"./deferred-b\")"), "{js_contents}");
        assert!(!js_contents.contains("from './deferred-a'") && !js_contents.contains("from \"./deferred-a\""), "{js_contents}");
        assert!(!js_contents.contains("from './deferred-b'") && !js_contents.contains("from \"./deferred-b\""), "{js_contents}");
        assert!(js_contents.contains("from './eager-a';") || js_contents.contains("from \"./eager-a\";"), "{js_contents}");
        assert!(js_contents.contains("ɵɵdefer(1, 0, AppCmp_Defer_1_DepsFn);"), "{js_contents}");
        assert!(js_contents.contains("ɵɵdefer(4, 3, AppCmp_Defer_4_DepsFn);"), "{js_contents}");
        assert!(flat.contains("ɵsetClassMetadataAsync(AppCmp,"), "{js_contents}");
    }

    #[test]
    fn should_support_importing_multiple_deferrable_deps_from_a_single_file_and_use_them_within_component_deferrable_imports_field()
    {
        let env = setup_defer();
        env.write(
            "deferred-deps.ts",
            r"
              import {Component} from '@angular/core';

              @Component({
                selector: 'deferred-cmp-a',
                template: 'DeferredCmpA contents',
              })
              export class DeferredCmpA {
              }

              @Component({
                selector: 'deferred-cmp-b',
                template: 'DeferredCmpB contents',
              })
              export class DeferredCmpB {
              }
            ",
        );
        env.write(
            "test.ts",
            r"
              import {Component} from '@angular/core';
              import {DeferredCmpA, DeferredCmpB} from './deferred-deps';

              @Component({
                deferredImports: { block1: [DeferredCmpA] },
                template: `
                  @defer (name block1) {
                    <deferred-cmp-a />
                  }
                `,
              })
              export class AppCmpA {}

              @Component({
                deferredImports: { block1: [DeferredCmpB] },
                template: `
                  @defer (name block1) {
                    <deferred-cmp-b />
                  }
                `,
              })
              export class AppCmpB {}
            ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");
        let flat = clean_newlines(&js_contents);

        assert!(flat.contains("AppCmpA_Defer_1_DepsFn") && flat.contains("m.DeferredCmpA"), "{js_contents}");
        assert!(flat.contains("AppCmpB_Defer_1_DepsFn") && flat.contains("m.DeferredCmpB"), "{js_contents}");
        assert!(!js_contents.contains("from './deferred-deps'") && !js_contents.contains("from \"./deferred-deps\""), "{js_contents}");
        assert!(js_contents.contains("ɵɵdefer(1, 0, AppCmpA_Defer_1_DepsFn)"), "{js_contents}");
        assert!(js_contents.contains("ɵɵdefer(1, 0, AppCmpB_Defer_1_DepsFn)"), "{js_contents}");
        assert!(flat.contains("ɵsetClassMetadataAsync(AppCmpA,"), "{js_contents}");
        assert!(flat.contains("ɵsetClassMetadataAsync(AppCmpB,"), "{js_contents}");
    }

    #[test]
    fn should_produce_a_diagnostic_in_case_imports_with_symbols_used_in_deferred_imports_can_not_be_removed()
    {
        let env = setup_defer();
        env.write(
            "deferred-deps.ts",
            r"
              import {Component} from '@angular/core';

              @Component({
                selector: 'deferred-cmp-a',
                template: 'DeferredCmpA contents',
              })
              export class DeferredCmpA {
              }

              @Component({
                selector: 'deferred-cmp-b',
                template: 'DeferredCmpB contents',
              })
              export class DeferredCmpB {
              }

              export function utilityFn() {}
            ",
        );
        env.write(
            "test.ts",
            r"
              import {Component} from '@angular/core';
              import {DeferredCmpA, DeferredCmpB, utilityFn} from './deferred-deps';

              @Component({
                deferredImports: { block1: [DeferredCmpA] },
                template: `
                  @defer (name block1) {
                    <deferred-cmp-a />
                  }
                `,
              })
              export class AppCmpA {
                ngOnInit() {
                  utilityFn();
                }
              }

              @Component({
                deferredImports: { block1: [DeferredCmpB] },
                template: `
                  @defer (name block1) {
                    <deferred-cmp-b />
                  }
                `,
              })
              export class AppCmpB {}

              @Component({
                template: 'Component without any dependencies'
              })
              export class ComponentWithoutDeps {}
            ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 2, "{diags:?}");
        for d in &diags {
            assert_eq!(
                d.code,
                ng_error_code(ErrorCode::DeferredDependencyImportedEagerly)
            );
            assert!(
                d.flatten_message().contains(
                    "This import contains symbols that are used both inside and outside of the `@Component.deferredImports` fields in the file."
                ),
                "{}",
                d.flatten_message()
            );
        }
    }
}

mod custom_decorator {
    use super::*;

    #[test]
    fn should_produce_diagnostic_for_each_custom_decorator() {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Component} from '@angular/core';
          import {customDecorator1, customDecorator2} from './some-where';

          @customDecorator1('hello')
          @Component({
            template: ExternalString,
          })
          @customDecorator2
          export class Main {
          }
          ",
        );

        let errors = env.drive_diagnostics();
        assert_eq!(errors.len(), 2, "{errors:?}");
        assert_eq!(errors[0].code, ng_error_code(ErrorCode::DecoratorUnexpected));
        assert_eq!(errors[1].code, ng_error_code(ErrorCode::DecoratorUnexpected));
        assert!(
            errors[0]
                .flatten_message()
                .contains("In local compilation mode, Angular does not support custom decorators")
        );
        assert!(
            errors[1]
                .flatten_message()
                .contains("In local compilation mode, Angular does not support custom decorators")
        );
    }
}

mod template_diagnostics {
    use super::*;

    #[test]
    fn should_show_correct_error_message_for_syntactic_template_errors_case_of_inline_template() {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Component} from '@angular/core';

          @Component({
            template: '<span Hello! </span>',
          })
          export class Main {
          }
          ",
        );

        let errors = env.drive_diagnostics();
        assert!(!errors.is_empty(), "Expected template parse error");
        assert_eq!(errors[0].code, ng_error_code(ErrorCode::TemplateParseError));
        assert!(
            errors[0]
                .flatten_message()
                .contains("Opening tag \"span\" not terminated"),
            "{}",
            errors[0].flatten_message()
        );
    }

    #[test]
    fn should_show_correct_error_message_for_syntactic_template_errors_case_of_external_template() {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Component} from '@angular/core';

          @Component({
            templateUrl: 'test.ng.html',
          })
          export class Main {
          }
          ",
        );
        env.write(
            "test.ng.html",
            r"
          <span Hello! </span>
          ",
        );

        let errors = env.drive_diagnostics();
        assert!(!errors.is_empty(), "Expected template parse error");
        assert_eq!(errors[0].code, ng_error_code(ErrorCode::TemplateParseError));
        assert!(
            errors[0]
                .flatten_message()
                .contains("Opening tag \"span\" not terminated"),
            "{}",
            errors[0].flatten_message()
        );
    }
}
