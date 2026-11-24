//! 1:1 Conformance tests for `@angular/compiler-cli/test/ngtsc/incremental_spec.ts` (all 27 `it` cases).

use ngrs_ngtsc::diagnostics::{ErrorCode, ng_error_code};
use pretty_assertions::assert_eq;
use serde_json::json;

use crate::env::NgtscTestEnvironment;

fn setup_incremental_env() -> NgtscTestEnvironment {
    let mut env = NgtscTestEnvironment::setup();
    env.enable_multiple_compilations();
    env.tsconfig_default();
    env
}

fn setup_foo_bar_program(env: &mut NgtscTestEnvironment) {
    env.write(
        "foo_component.ts",
        r"
    import {Component} from '@angular/core';
    import {fooSelector} from './foo_selector';

    @Component({
      selector: fooSelector,
      template: '{{ 1 | foo }}',
      standalone: false,
    })
    export class FooCmp {}
  ",
    );
    env.write(
        "foo_pipe.ts",
        r"
    import {Pipe} from '@angular/core';

    @Pipe({
      name: 'foo',
      standalone: false,
    })
    export class FooPipe {
      transform(arg: unknown) {}
    }
  ",
    );
    env.write(
        "foo_module.ts",
        r"
    import {NgModule} from '@angular/core';
    import {FooCmp} from './foo_component';
    import {FooPipe} from './foo_pipe';
    import {BarModule} from './bar_module';
    @NgModule({
      declarations: [FooCmp, FooPipe],
      imports: [BarModule],
    })
    export class FooModule {}
  ",
    );
    env.write(
        "bar_component.ts",
        r"
    import {Component} from '@angular/core';

    @Component({
      selector: 'bar',
      templateUrl: './bar_component.html',
      standalone: false,
    })
    export class BarCmp {}
  ",
    );
    env.write("bar_component.html", "<div bar></div>");
    env.write(
        "bar_directive.ts",
        r"
    import {Directive} from '@angular/core';

    @Directive({
      selector: '[bar]',
      standalone: false,
    })
    export class BarDir {}
  ",
    );
    env.write(
        "bar_pipe.ts",
        r"
    import {Pipe} from '@angular/core';

    @Pipe({
      name: 'foo',
      standalone: false,
    })
    export class BarPipe {
      transform(arg: unknown) {}
    }
  ",
    );
    env.write(
        "bar_module.ts",
        r"
    import {NgModule} from '@angular/core';
    import {BarCmp} from './bar_component';
    import {BarDir} from './bar_directive';
    import {BarPipe} from './bar_pipe';
    @NgModule({
      declarations: [BarCmp, BarDir, BarPipe],
      exports: [BarCmp, BarPipe],
    })
    export class BarModule {}
  ",
    );
    env.write(
        "foo_selector.d.ts",
        r"
    export const fooSelector = 'foo';
  ",
    );
    env.drive_main();
    env.flush_written_file_tracking();
}

#[test]
fn should_not_crash_if_cli_does_not_provide_get_modified_resource_files() {
    let mut env = setup_incremental_env();
    env.write(
        "component1.ts",
        r"
      import {Component} from '@angular/core';

      @Component({selector: 'cmp', templateUrl: './component1.template.html'})
      export class Cmp1 {}
    ",
    );
    env.write("component1.template.html", "cmp1");
    env.drive_main();

    env.flush_written_file_tracking();
    env.invalidate_cached_file("component1.html");
    env.simulate_legacy_cli_compiler_host();
    env.drive_main();
}

#[test]
fn should_skip_unchanged_services() {
    let mut env = setup_incremental_env();
    env.write(
        "service.ts",
        r"
      import {Injectable} from '@angular/core';

      @Injectable()
      export class Service {}
    ",
    );
    env.write(
        "test.ts",
        r"
      import {Component} from '@angular/core';
      import {Service} from './service';

      @Component({selector: 'cmp', template: 'cmp'})
      export class Cmp {
        constructor(service: Service) {}
      }
    ",
    );
    env.drive_main();
    env.flush_written_file_tracking();

    env.invalidate_cached_file("test.ts");
    env.drive_main();
    let written = env.get_files_written_since_last_flush();

    assert!(written.contains("/test.js"), "written: {written:?}");
    assert!(!written.contains("/service.js"), "written: {written:?}");
}

#[test]
fn should_rebuild_components_that_have_changed() {
    let mut env = setup_incremental_env();
    env.tsconfig(json!({"strictTemplates": true}), None, None);
    env.write(
        "component1.ts",
        r"
      import {Component} from '@angular/core';

      @Component({selector: 'cmp', template: 'cmp'})
      export class Cmp1 {}
    ",
    );
    env.write(
        "component2.ts",
        r"
      import {Component} from '@angular/core';

      @Component({selector: 'cmp2', template: 'cmp'})
      export class Cmp2 {}
    ",
    );
    env.drive_main();

    env.flush_written_file_tracking();
    env.invalidate_cached_file("component1.ts");
    env.drive_main();
    let written = env.get_files_written_since_last_flush();
    assert!(written.contains("/component1.js"), "written: {written:?}");
    assert!(!written.contains("/component2.js"), "written: {written:?}");
}

#[test]
fn should_rebuild_components_whose_templates_have_changed() {
    let mut env = setup_incremental_env();
    env.write(
        "component1.ts",
        r"
      import {Component} from '@angular/core';

      @Component({selector: 'cmp', templateUrl: './component1.template.html'})
      export class Cmp1 {}
    ",
    );
    env.write("component1.template.html", "cmp1");
    env.write(
        "component2.ts",
        r"
      import {Component} from '@angular/core';

      @Component({selector: 'cmp2', templateUrl: './component2.template.html'})
      export class Cmp2 {}
    ",
    );
    env.write("component2.template.html", "cmp2");

    env.drive_main();

    env.flush_written_file_tracking();
    env.write("component1.template.html", "changed");
    env.drive_main();
    let written = env.get_files_written_since_last_flush();
    assert!(written.contains("/component1.js"), "written: {written:?}");
    assert!(!written.contains("/component2.js"), "written: {written:?}");
}

#[test]
fn should_rebuild_components_whose_partial_evaluation_dependencies_have_changed() {
    let mut env = setup_incremental_env();
    env.write(
        "component1.ts",
        r"
      import {Component} from '@angular/core';

      @Component({selector: 'cmp', template: 'cmp'})
      export class Cmp1 {}
    ",
    );
    env.write(
        "component2.ts",
        r"
      import {Component} from '@angular/core';
      import {SELECTOR} from './constants';

      @Component({selector: SELECTOR, template: 'cmp'})
      export class Cmp2 {}
    ",
    );
    env.write(
        "constants.ts",
        r"
      export const SELECTOR = 'cmp';
    ",
    );
    env.drive_main();

    env.flush_written_file_tracking();
    env.invalidate_cached_file("constants.ts");
    env.drive_main();
    let written = env.get_files_written_since_last_flush();
    assert!(written.contains("/constants.js"), "written: {written:?}");
    assert!(!written.contains("/component1.js"), "written: {written:?}");
    assert!(written.contains("/component2.js"), "written: {written:?}");
}

#[test]
fn should_rebuild_components_whose_imported_dependencies_have_changed() {
    let mut env = setup_incremental_env();
    setup_foo_bar_program(&mut env);

    env.write(
        "bar_directive.ts",
        r"
        import {Directive} from '@angular/core';

        @Directive({
          selector: '[barr]',
          standalone: false,
        })
        export class BarDir {}
      ",
    );
    env.drive_main();

    let written = env.get_files_written_since_last_flush();
    assert!(written.contains("/bar_directive.js"), "written: {written:?}");
    assert!(written.contains("/bar_component.js"), "written: {written:?}");
    assert!(written.contains("/bar_module.js"), "written: {written:?}");
    assert!(!written.contains("/foo_component.js"), "written: {written:?}");
    assert!(!written.contains("/foo_pipe.js"), "written: {written:?}");
    assert!(!written.contains("/foo_module.js"), "written: {written:?}");
}

#[test]
fn should_rebuild_full_ng_module_scope_when_a_dependency_of_a_declaration_has_changed() {
    let mut env = setup_incremental_env();
    env.write(
        "component1.ts",
        r"
        import {Component} from '@angular/core';
        import {SELECTOR} from './dep';

        @Component({
          selector: SELECTOR,
          template: 'cmp',
          standalone: false,
        })
        export class Cmp1 {}
      ",
    );
    env.write(
        "component2.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          selector: 'cmp2',
          template: '<cmp></cmp>',
          standalone: false,
        })
        export class Cmp2 {}
      ",
    );
    env.write("dep.ts", "export const SELECTOR = 'cmp';");
    env.write(
        "directive.ts",
        r"
        import {Directive} from '@angular/core';

        @Directive({
          selector: 'dir',
          standalone: false,
        })
        export class Dir {}
      ",
    );
    env.write(
        "pipe.ts",
        r"
        import {Pipe} from '@angular/core';

        @Pipe({
          name: 'myPipe',
          standalone: false,
        })
        export class MyPipe {
          transform() {}
        }
      ",
    );
    env.write(
        "module.ts",
        r"
        import {NgModule, NO_ERRORS_SCHEMA} from '@angular/core';
        import {Cmp1} from './component1';
        import {Cmp2} from './component2';
        import {Dir} from './directive';
        import {MyPipe} from './pipe';

        @NgModule({declarations: [Cmp1, Cmp2, Dir, MyPipe], schemas: [NO_ERRORS_SCHEMA]})
        export class Mod {}
      ",
    );
    env.drive_main();

    env.flush_written_file_tracking();
    env.write("dep.ts", "export const SELECTOR = 'cmp_updated';");
    env.drive_main();
    let written = env.get_files_written_since_last_flush();
    assert!(!written.contains("/directive.js"), "written: {written:?}");
    assert!(!written.contains("/pipe.js"), "written: {written:?}");
    assert!(!written.contains("/module.js"), "written: {written:?}");
    assert!(written.contains("/component1.js"), "written: {written:?}");
    assert!(written.contains("/component2.js"), "written: {written:?}");
    assert!(written.contains("/dep.js"), "written: {written:?}");
}

#[test]
fn should_rebuild_components_where_their_ng_module_declared_dependencies_have_changed() {
    let mut env = setup_incremental_env();
    setup_foo_bar_program(&mut env);

    env.write(
        "foo_pipe.ts",
        r"
        import {Pipe} from '@angular/core';

        @Pipe({name: 'foo_changed', standalone: false})
        export class FooPipe {
          transform() {}
        }
      ",
    );
    env.drive_main();
    let written = env.get_files_written_since_last_flush();
    assert!(!written.contains("/bar_directive.js"), "written: {written:?}");
    assert!(!written.contains("/bar_component.js"), "written: {written:?}");
    assert!(!written.contains("/bar_module.js"), "written: {written:?}");
    assert!(written.contains("/foo_component.js"), "written: {written:?}");
    assert!(written.contains("/foo_pipe.js"), "written: {written:?}");
    assert!(written.contains("/foo_module.js"), "written: {written:?}");
}

#[test]
fn should_rebuild_components_where_their_ng_module_has_changed() {
    let mut env = setup_incremental_env();
    setup_foo_bar_program(&mut env);

    env.write(
        "foo_module.ts",
        r"
        import {NgModule} from '@angular/core';
        import {FooCmp} from './foo_component';
        import {FooPipe} from './foo_pipe';
        import {BarModule} from './bar_module';
        @NgModule({
          declarations: [FooCmp],
          imports: [BarModule],
        })
        export class FooModule {}
      ",
    );
    env.drive_main();
    let written = env.get_files_written_since_last_flush();
    assert!(!written.contains("/bar_directive.js"), "written: {written:?}");
    assert!(!written.contains("/bar_component.js"), "written: {written:?}");
    assert!(!written.contains("/bar_module.js"), "written: {written:?}");
    assert!(!written.contains("/foo_pipe.js"), "written: {written:?}");
    assert!(written.contains("/foo_component.js"), "written: {written:?}");
    assert!(written.contains("/foo_module.js"), "written: {written:?}");
}

#[test]
fn should_rebuild_a_component_if_one_of_its_deep_ng_module_dependencies_changes() {
    let mut env = setup_incremental_env();
    env.write(
        "entry.ts",
        r"
        import {Component, NgModule} from '@angular/core';
        import {MiddleAModule} from './middle-a';

        @Component({
          selector: 'test-cmp',
          template: '<div dir>',
          standalone: false,
        })
        export class TestCmp {}

        @NgModule({
          declarations: [TestCmp],
          imports: [MiddleAModule],
        })
        export class EntryModule {}
      ",
    );
    env.write(
        "middle-a.ts",
        r"
        import {NgModule} from '@angular/core';
        import {MiddleBModule} from './middle-b';

        @NgModule({
          exports: [MiddleBModule],
        })
        export class MiddleAModule {}
      ",
    );
    env.write(
        "middle-b.ts",
        r"
        import {NgModule} from '@angular/core';

        @NgModule({})
        export class MiddleBModule {}
      ",
    );
    env.write(
        "dir_module.ts",
        r"
        import {NgModule} from '@angular/core';
        import {Dir} from './dir';

        @NgModule({
          declarations: [Dir],
          exports: [Dir],
        })
        export class DirModule {}
      ",
    );
    env.write(
        "dir.ts",
        r"
        import {Directive} from '@angular/core';

        @Directive({
          selector: '[dir]',
          standalone: false,
        })
        export class Dir {}
      ",
    );

    env.drive_main();
    assert!(!env.get_contents("entry.js").contains("Dir"));

    env.write(
        "middle-b.ts",
        r"
        import {NgModule} from '@angular/core';
        import {DirModule} from './dir_module';

        @NgModule({
          exports: [DirModule],
        })
        export class MiddleBModule {}
      ",
    );

    env.drive_main();
    assert!(env.get_contents("entry.js").contains("Dir"));
}

#[test]
fn should_rebuild_a_component_if_removed_from_an_ng_module() {
    let mut env = setup_incremental_env();
    env.write(
        "dep.ts",
        r"
        import {Directive, NgModule} from '@angular/core';

        @Directive({
          selector: '[dep]',
          standalone: false,
        })
        export class DepDir {}

        @NgModule({
          declarations: [DepDir],
          exports: [DepDir],
        })
        export class DepModule {}
      ",
    );
    env.write(
        "cmp.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test-cmp',
          template: '<div dep></div>',
          standalone: false,
        })
        export class Cmp {}
      ",
    );
    env.write(
        "module.ts",
        r"
        import {NgModule} from '@angular/core';
        import {Cmp} from './cmp';
        import {DepModule} from './dep';

        @NgModule({
          declarations: [Cmp],
          imports: [DepModule],
        })
        export class Module {}
      ",
    );

    env.drive_main();
    env.flush_written_file_tracking();

    env.write(
        "module.ts",
        r"
        import {NgModule} from '@angular/core';
        import {DepModule} from './dep';

        @NgModule({
          declarations: [],
          imports: [DepModule],
        })
        export class Module {}
      ",
    );

    env.drive_main();

    assert!(env.get_files_written_since_last_flush().contains("/cmp.js"));
    assert!(!env.get_contents("cmp.js").contains("DepDir"));
}

#[test]
fn should_rebuild_only_a_component_but_with_the_correct_compilation_scope_if_its_template_has_changed()
{
    let mut env = setup_incremental_env();
    setup_foo_bar_program(&mut env);

    env.write("bar_component.html", "<div bar>changed</div>");

    env.drive_main();
    let written = env.get_files_written_since_last_flush();
    assert!(!written.contains("/bar_directive.js"), "written: {written:?}");
    assert!(written.contains("/bar_component.js"), "written: {written:?}");
    assert!(!written.contains("/bar_module.js"), "written: {written:?}");
    assert!(!written.contains("/foo_component.js"), "written: {written:?}");
    assert!(!written.contains("/foo_pipe.js"), "written: {written:?}");
    assert!(!written.contains("/foo_module.js"), "written: {written:?}");
    let js = env.get_contents("/built/bar_component.js");
    assert!(
        js.contains(".BarDir]") && js.contains("dependencies:"),
        "expected dependencies: [iX.BarDir], got: {js}"
    );
}

#[test]
fn should_rebuild_everything_if_a_typings_file_changes() {
    let mut env = setup_incremental_env();
    setup_foo_bar_program(&mut env);

    env.invalidate_cached_file("foo_selector.d.ts");
    env.drive_main();
    let written = env.get_files_written_since_last_flush();
    assert!(written.contains("/bar_directive.js"), "written: {written:?}");
    assert!(written.contains("/bar_component.js"), "written: {written:?}");
    assert!(written.contains("/bar_module.js"), "written: {written:?}");
    assert!(written.contains("/foo_component.js"), "written: {written:?}");
    assert!(written.contains("/foo_pipe.js"), "written: {written:?}");
    assert!(written.contains("/foo_module.js"), "written: {written:?}");
}

#[test]
fn should_re_emit_an_ng_module_when_the_provider_status_of_its_imports_changes() {
    let mut env = setup_incremental_env();
    env.write(
        "provider-dep.ts",
        r"
        import {Injectable, NgModule} from '@angular/core';

        @Injectable()
        export class Service {}

        @NgModule({
          providers: [Service],
        })
        export class DepModule {}
      ",
    );
    env.write(
        "standalone-cmp.ts",
        r"
        import {Component} from '@angular/core';
        import {DepModule} from './provider-dep';

        @Component({
          template: '',
          imports: [DepModule],
        })
        export class Cmp {}
      ",
    );
    env.write(
        "module.ts",
        r"
        import {NgModule} from '@angular/core';
        import {Cmp} from './standalone-cmp';

        @NgModule({
          imports: [Cmp],
        })
        export class Module {}
      ",
    );

    env.drive_main();

    env.write(
        "provider-dep.ts",
        r"
        import {Injectable, NgModule} from '@angular/core';

        @NgModule({})
        export class DepModule {}
      ",
    );

    env.flush_written_file_tracking();
    env.drive_main();
    let written = env.get_files_written_since_last_flush();
    assert!(written.contains("/module.js"), "written: {written:?}");
}

#[test]
fn should_compile_incrementally_with_template_type_checking_turned_on() {
    let mut env = setup_incremental_env();
    env.tsconfig(json!({"strictTemplates": true}), None, None);
    env.write(
        "main.ts",
        r"
        import {Component} from '@angular/core';

        @Component({template: ''})
        export class MyComponent {}
      ",
    );
    env.drive_main();
    env.invalidate_cached_file("main.ts");
    env.drive_main();
}

#[test]
fn should_retain_ambient_types_provided_by_auto_discovered_at_types() {
    let mut env = setup_incremental_env();
    env.tsconfig(
        json!({"strictTemplates": true}),
        Some(json!({"types": ["node"]})),
        None,
    );
    env.write(
        "node_modules/@types/node/index.d.ts",
        "declare var require: any;",
    );
    env.write(
        "main.ts",
        r"
        import {Component} from '@angular/core';

        require('path');

        @Component({template: ''})
        export class MyComponent {}
      ",
    );
    env.drive_main();
    env.invalidate_cached_file("main.ts");
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0, "unexpected diags: {diags:#?}");
}

#[test]
fn should_handle_redirected_source_files() {
    let mut env = setup_incremental_env();
    env.tsconfig(json!({"strictTemplates": true}), None, None);

    env.write("node_modules/a/index.js", "export class ServiceA {}");
    env.write("node_modules/a/index.d.ts", "export declare class ServiceA {}");
    env.write("node_modules/a/package.json", r#"{"name": "a", "version": "1.0"}"#);
    env.write(
        "node_modules/b/node_modules/a/index.js",
        "export class ServiceA {}",
    );
    env.write(
        "node_modules/b/node_modules/a/index.d.ts",
        "export declare class ServiceA {}",
    );
    env.write(
        "node_modules/b/node_modules/a/package.json",
        r#"{"name": "a", "version": "1.0"}"#,
    );
    env.write(
        "node_modules/b/index.js",
        "export {ServiceA as ServiceB} from 'a';",
    );
    env.write(
        "node_modules/b/index.d.ts",
        "export {ServiceA as ServiceB} from 'a';",
    );
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';
        import {ServiceA} from 'a';
        import {ServiceB} from 'b';

        @Component({template: ''})
        export class MyComponent {}
      ",
    );
    env.drive_main();
    env.flush_written_file_tracking();

    env.invalidate_cached_file("test.ts");
    env.drive_main();
}

#[test]
fn should_allow_incremental_compilation_with_redirected_source_files() {
    let mut env = setup_incremental_env();
    env.tsconfig(json!({"strictTemplates": true}), None, None);

    env.write("node_modules/a/index.js", "export class ServiceA {}");
    env.write("node_modules/a/index.d.ts", "export declare class ServiceA {}");
    env.write("node_modules/a/package.json", r#"{"name": "a", "version": "1.0"}"#);
    env.write(
        "node_modules/b/node_modules/a/index.js",
        "export class ServiceA {}",
    );
    env.write(
        "node_modules/b/node_modules/a/index.d.ts",
        "export declare class ServiceA {}",
    );
    env.write(
        "node_modules/b/node_modules/a/package.json",
        r#"{"name": "a", "version": "1.0"}"#,
    );
    env.write(
        "node_modules/b/index.js",
        "export {ServiceA as ServiceB} from 'a';",
    );
    env.write(
        "node_modules/b/index.d.ts",
        "export {ServiceA as ServiceB} from 'a';",
    );
    env.write(
        "component1.ts",
        r"
        import {Component} from '@angular/core';
        import {ServiceA} from 'a';
        import {ServiceB} from 'b';

        @Component({selector: 'cmp', template: 'cmp'})
        export class Cmp1 {}
      ",
    );
    env.write(
        "component2.ts",
        r"
        import {Component} from '@angular/core';
        import {ServiceA} from 'a';
        import {ServiceB} from 'b';

        @Component({selector: 'cmp2', template: 'cmp'})
        export class Cmp2 {}
      ",
    );
    env.drive_main();
    env.flush_written_file_tracking();

    env.write(
        "component1.ts",
        r"
        import {Component} from '@angular/core';
        import {ServiceA} from 'a';

        @Component({selector: 'cmp', template: 'cmp'})
        export class Cmp1 {}
      ",
    );
    env.drive_main();

    let written = env.get_files_written_since_last_flush();
    assert!(written.contains("/component1.js"), "written: {written:?}");
    assert!(!written.contains("/component2.js"), "written: {written:?}");
}

#[test]
fn template_typecheck_should_repeat_type_errors_across_rebuilds_even_if_nothing_has_changed() {
    let mut env = setup_incremental_env();
    env.tsconfig(json!({"strictTemplates": true}), None, None);
    env.write(
        "component.ts",
        r#"
          import {Component} from '@angular/core';
          @Component({
            selector: 'test-cmp',
            template: `
              {{notAProperty}}
              <not-a-component></not-a-component>
              <div [notMatched]="1"></div>
            `,
          })
          export class TestCmp {}
        "#,
    );

    let mut diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 3, "diags: {diags:#?}");

    diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 3, "diags: {diags:#?}");

    diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 3, "diags: {diags:#?}");
}

#[test]
fn template_typecheck_should_pick_up_errors_caused_by_changing_an_unrelated_interface() {
    let mut env = setup_incremental_env();
    env.tsconfig(json!({"strictTemplates": true}), None, None);
    env.write(
        "iface.ts",
        r"
          export interface SomeType {
            field: string;
          }
        ",
    );
    env.write(
        "component.ts",
        r"
          import {Component} from '@angular/core';
          import {SomeType} from './iface';

          @Component({
            selector: 'test-cmp',
            template: '{{ doSomething(value.field) }}',
          })
          export class TestCmp {
            value!: SomeType;
            doSomething(param: string): string {
              return param;
            }
          }
        ",
    );

    assert_eq!(env.drive_diagnostics().len(), 0);
    env.flush_written_file_tracking();

    env.write(
        "iface.ts",
        r"
          export interface SomeType {
            field: number;
          }
        ",
    );

    assert_eq!(env.drive_diagnostics().len(), 1);
}

#[test]
fn template_typecheck_should_retain_default_imports_that_have_been_converted_into_a_value_expression()
{
    let mut env = setup_incremental_env();
    env.tsconfig(json!({"strictTemplates": true}), None, None);
    env.write(
        "service.ts",
        r"
          import {Injectable} from '@angular/core';

          @Injectable({ providedIn: 'root' })
          export default class DefaultService {}
        ",
    );
    env.write(
        "cmp.ts",
        r"
          import {Component, Directive} from '@angular/core';
          import DefaultService from './service';

          @Component({
            template: '<div dir></div>',
            standalone: false,
          })
          export class TestCmp {
            constructor(service: DefaultService) {}
          }
        ",
    );
    env.write(
        "dir.ts",
        r"
          import {Directive} from '@angular/core';

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class TestDir {}
        ",
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {TestDir} from './dir';
          import {TestCmp} from './cmp';

          @NgModule({ declarations: [TestDir, TestCmp] })
          export class TestMod {}
        ",
    );

    env.drive_main();
    env.flush_written_file_tracking();

    env.write(
        "dir.ts",
        r"
          import {Directive} from '@angular/core';

          @Directive({
            selector: '[dir]',
            inputs: ['added'],
            standalone: false,
          })
          export class TestDir {}
        ",
    );
    env.drive_main();

    let written = env.get_files_written_since_last_flush();
    assert!(written.contains("/dir.js"), "written: {written:?}");
    assert!(written.contains("/cmp.js"), "written: {written:?}");

    let content = env.get_contents("cmp.js");
    assert!(
        content.contains("import DefaultService from './service';")
            || content.contains("import DefaultService from \"./service\";"),
        "expected retained default import in cmp.js, got: {content}"
    );
}

#[test]
fn template_typecheck_should_recompile_when_a_remote_change_happens_to_a_scope() {
    let mut env = setup_incremental_env();
    env.tsconfig(json!({"strictTemplates": true}), None, None);
    env.write(
        "cmp.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template: '<div dir [someInput]="1"></div>',
            standalone: false,
          })
          export class Cmp {}
        "#,
    );
    env.write(
        "module-a.ts",
        r"
          import {NgModule} from '@angular/core';
          import {Cmp} from './cmp';
          import {ModuleB} from './module-b';

          @NgModule({
            declarations: [Cmp],
            imports: [ModuleB],
          })
          export class ModuleA {}
        ",
    );
    env.write(
        "module-b.ts",
        r"
          import {NgModule} from '@angular/core';
          import {Dir} from './dir';

          @NgModule({
            declarations: [Dir],
          })
          export class ModuleB {}
        ",
    );
    env.write(
        "dir.ts",
        r"
          import {Directive, Input} from '@angular/core';

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class Dir {
            @Input() someInput!: any;
          }
        ",
    );

    let mut diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");

    diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");

    env.write(
        "module-b.ts",
        r"
          import {NgModule} from '@angular/core';
          import {Dir} from './dir';

          @NgModule({
            declarations: [Dir],
            exports: [Dir],
          })
          export class ModuleB {}
        ",
    );

    diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0, "diags: {diags:#?}");
}

#[test]
fn inline_ops_should_still_pick_up_on_errors_from_inlined_type_check_blocks() {
    let mut env = setup_incremental_env();
    env.tsconfig(json!({"strictTemplates": true}), None, None);
    env.write(
        "cmp.ts",
        r"
            import {Component} from '@angular/core';

            @Component({
              selector: 'test-cmp',
              template: '{{test}}',
            })
            class Cmp {}
          ",
    );

    let mut diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);

    diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);

    env.write(
        "cmp.ts",
        r"
            import {Component} from '@angular/core';

            @Component({
              selector: 'test-cmp',
              template: '{{test}}',
            })
            class Cmp {
              test!: string;
            }
          ",
    );

    env.drive_main();

    diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn inline_ops_should_still_pick_up_on_errors_caused_by_inlined_type_constructors() {
    let mut env = setup_incremental_env();
    env.tsconfig(json!({"strictTemplates": true}), None, None);
    env.write(
        "dir.ts",
        r"
            import {Directive, Input} from '@angular/core';
            export interface Keys {
              alpha: string;
              beta: string;
            }
            @Directive({
              selector: '[dir]',
              standalone: false,
            })
            export class Dir<T extends keyof Keys> {
              @Input() dir: T;
            }
          ",
    );
    env.write(
        "cmp.ts",
        r#"
            import {Component, NgModule} from '@angular/core';
            import {Dir} from './dir';
            @Component({
              selector: 'test-cmp',
              template: '<div dir="gamma"></div>',
              standalone: false,
            })
            export class Cmp {}
            @NgModule({
              declarations: [Cmp, Dir],
            })
            export class Module {}
          "#,
    );

    let mut diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert!(
        diags[0]
            .flatten_message()
            .contains("Type '\"gamma\"' is not assignable to type 'keyof Keys'."),
        "got: {}",
        diags[0].flatten_message()
    );

    diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert!(
        diags[0]
            .flatten_message()
            .contains("Type '\"gamma\"' is not assignable to type 'keyof Keys'."),
        "got: {}",
        diags[0].flatten_message()
    );
}

#[test]
fn inline_ops_should_not_re_emit_files_that_need_inline_type_constructors() {
    let mut env = setup_incremental_env();
    env.tsconfig(json!({"strictTemplates": true}), None, None);
    env.write(
        "dir.ts",
        r"
            import {Directive, Input} from '@angular/core';
            interface Keys {
              alpha: string;
              beta: string;
            }
            @Directive({
              selector: '[dir]',
              standalone: false,
            })
            export class Dir<T extends keyof Keys> {
              @Input() dir: T;
            }
          ",
    );
    env.write(
        "cmp.ts",
        r#"
            import {Component, NgModule} from '@angular/core';
            import {Dir} from './dir';
            @Component({
              selector: 'test-cmp',
              template: '<div dir="alpha"></div>',
              standalone: false,
            })
            export class Cmp {}
            @NgModule({
              declarations: [Cmp, Dir],
            })
            export class Module {}
          "#,
    );
    env.drive_main();

    env.invalidate_cached_file("cmp.ts");

    env.flush_written_file_tracking();
    env.drive_main();

    let written = env.get_files_written_since_last_flush();
    assert!(written.contains("/cmp.js"), "written: {written:?}");
    assert!(!written.contains("/dir.js"), "written: {written:?}");
}

#[test]
fn missing_resource_should_re_analyze_a_component_if_a_template_file_becomes_available_later() {
    let mut env = setup_incremental_env();
    env.write(
        "app.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          selector: 'app',
          templateUrl: './some-template.html',
        })
        export class AppComponent {}
      ",
    );

    let first_diags = env.drive_diagnostics();
    assert_eq!(first_diags.len(), 1);
    assert_eq!(
        first_diags[0].code,
        ng_error_code(ErrorCode::ComponentResourceNotFound)
    );

    env.write("some-template.html", "<span>Test</span>");
    env.drive_main();
}

#[test]
fn missing_resource_should_re_analyze_if_component_style_file_becomes_available_later() {
    let mut env = setup_incremental_env();
    env.write(
        "app.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          selector: 'app',
          template: 'Works',
          styleUrls: ['./some-style.css'],
        })
        export class AppComponent {}
      ",
    );

    let first_diags = env.drive_diagnostics();
    assert_eq!(first_diags.len(), 1);
    assert_eq!(
        first_diags[0].code,
        ng_error_code(ErrorCode::ComponentResourceNotFound)
    );

    env.write("some-style.css", "body {}");
    env.drive_main();
}
