//! 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/imports_spec.ts`.

use pretty_assertions::assert_eq;
use serde_json::json;

use crate::test_env::{NgtscTestEnvironment, TestEnvOptions, get_diagnostic_source_code};

fn setup() -> NgtscTestEnvironment {
    let env = NgtscTestEnvironment::setup(TestEnvOptions::default());
    let tsconfig = json!({
        "extends": "../tsconfig-base.json",
        "compilerOptions": {
            "rootDirs": ["/app"]
        },
        "angularCompilerOptions": {}
    });
    env.write(
        "tsconfig.json",
        &serde_json::to_string_pretty(&tsconfig).unwrap(),
    );
    env
}

#[test]
fn should_report_an_error_when_using_a_directive_outside_of_root_dirs() {
    let env = setup();
    env.write(
        "/app/module.ts",
        r"
        import {NgModule} from '@angular/core';
        import {ExternalDir} from '../lib/dir';
        import {MyComponent} from './comp';

        @NgModule({
          declarations: [ExternalDir, MyComponent],
        })
        export class MyModule {}
      ",
    );
    env.write(
        "/app/comp.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          template: '<div external></div>',
        })
        export class MyComponent {}
      ",
    );
    env.write(
        "/lib/dir.ts",
        r"
        import {Directive} from '@angular/core';

        @Directive({selector: '[external]'})
        export class ExternalDir {}
      ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert_eq!(
        diags[0].flatten_message(),
        "Unable to import class ExternalDir.\n  The file /lib/dir.ts is outside of the configured 'rootDir'."
    );
    assert_eq!(diags[0].file.unwrap().file_name(), "/app/module.ts");
    assert_eq!(get_diagnostic_source_code(&diags[0]), "ExternalDir");
}

#[test]
fn should_report_an_error_when_a_library_entry_point_does_not_export_the_symbol() {
    let env = setup();
    env.write(
        "/app/module.ts",
        r"
        import {NgModule} from '@angular/core';
        import {ExternalModule} from 'lib';
        import {MyComponent} from './comp';

        @NgModule({
          imports: [ExternalModule],
          declarations: [MyComponent],
        })
        export class MyModule {}
      ",
    );
    env.write(
        "/app/comp.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          template: '<div external></div>',
          standalone: false,
        })
        export class MyComponent {}
      ",
    );
    env.write(
        "/node_modules/lib/index.d.ts",
        r"
        import {ɵɵNgModuleDeclaration} from '@angular/core';
        import {ExternalDir} from './dir';

        export class ExternalModule {
          static ɵmod: ɵɵNgModuleDeclaration<ExternalModule, [typeof ExternalDir], never, [typeof ExternalDir]>;
        }
      ",
    );
    env.write(
        "/node_modules/lib/dir.d.ts",
        r"
        import {ɵɵDirectiveDeclaration} from '@angular/core';

        export class ExternalDir {
          static ɵdir: ɵɵDirectiveDeclaration<ExternalDir, '[external]', never, never, never, never>;
        }
      ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert_eq!(
        diags[0].flatten_message(),
        "Unable to import directive ExternalDir.\n  The symbol is not exported from /node_modules/lib/index.d.ts (module 'lib')."
    );
    assert_eq!(diags[0].file.unwrap().file_name(), "/app/comp.ts");
    assert_eq!(get_diagnostic_source_code(&diags[0]), "MyComponent");
}

#[test]
fn should_be_possible_to_use_a_directive_outside_of_root_dir_when_no_root_dirs_are_set() {
    let env = setup();
    let tsconfig = json!({
        "extends": "./tsconfig-base.json",
        "compilerOptions": { "rootDir": "./app" }
    });
    env.write(
        "tsconfig.json",
        &serde_json::to_string_pretty(&tsconfig).unwrap(),
    );
    env.write(
        "/app/module.ts",
        r"
          import {NgModule} from '@angular/core';
          import {ExternalDir} from '../lib/dir';

          @NgModule({
            imports: [ExternalDir],
          })
          export class MyModule {}
    ",
    );
    env.write(
        "/lib/dir.d.ts",
        r"
          import {ɵɵDirectiveDeclaration} from '@angular/core';

          export class ExternalDir {
            static ɵdir: ɵɵDirectiveDeclaration<ExternalDir, '[external]', never, never, never, never, never, true>;
          }
    ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0, "Unexpected diagnostics: {diags:#?}");
}
