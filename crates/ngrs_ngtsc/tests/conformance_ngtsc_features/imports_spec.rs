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

#[test]
fn should_emit_package_specifier_instead_of_relative_node_modules_dts_when_reexported_via_local_wrapper()
{
    let env = NgtscTestEnvironment::setup(TestEnvOptions::default());
    let tsconfig = json!({
        "extends": "../tsconfig-base.json",
        "compilerOptions": {
            "moduleResolution": "node",
            "typeRoots": ["/node_modules/@types"],
            "types": ["@angular/localize"]
        }
    });
    env.write(
        "tsconfig.json",
        &serde_json::to_string_pretty(&tsconfig).unwrap(),
    );
    env.write(
        "/node_modules/@types/dummy/index.d.ts",
        "declare const __DUMMY__: string;",
    );
    env.write(
        "/node_modules/@angular/localize/package.json",
        r#"{"name":"@angular/localize","typings":"./types/localize.d.ts"}"#,
    );
    env.write(
        "/node_modules/@angular/localize/types/localize.d.ts",
        "declare global { const $localize: any; } export {};",
    );
    env.write(
        "/node_modules/ngx-bootstrap/package.json",
        r#"{
          "name": "ngx-bootstrap",
          "exports": {
            "./datepicker": {
              "types": "./datepicker/types/ngx-bootstrap-datepicker.d.ts",
              "default": "./datepicker/fesm2022/ngx-bootstrap-datepicker.mjs"
            }
          }
        }"#,
    );
    env.write(
        "/node_modules/ngx-bootstrap/datepicker/types/ngx-bootstrap-datepicker.d.ts",
        r"
        import * as i0 from '@angular/core';
        declare class BsDatepickerConfig {
          static ɵfac: i0.ɵɵFactoryDeclaration<BsDatepickerConfig, never>;
          static ɵprov: i0.ɵɵInjectableDeclaration<BsDatepickerConfig>;
        }
        declare class BsDatepickerDirective {
          bsConfig?: Partial<BsDatepickerConfig>;
          static ɵdir: i0.ɵɵDirectiveDeclaration<BsDatepickerDirective, '[bsDatepicker]', never, { 'bsConfig': { 'alias': 'bsConfig'; 'required': false; } }, {}, never, never, true, never>;
        }
        declare class BsDatepickerModule {
          static ɵmod: i0.ɵɵNgModuleDeclaration<BsDatepickerModule, never, [typeof BsDatepickerDirective], [typeof BsDatepickerDirective]>;
        }
        export { BsDatepickerConfig, BsDatepickerDirective, BsDatepickerModule };
      ",
    );
    env.write(
        "wrapper.ts",
        "export { BsDatepickerModule, BsDatepickerConfig } from 'ngx-bootstrap/datepicker';",
    );
    env.write(
        "cmp.ts",
        r#"
        import {Component, Input} from '@angular/core';
        import {BsDatepickerConfig} from './wrapper';

        @Component({
          selector: 'app-dp',
          standalone: false,
          template: '<input bsDatepicker [bsConfig]="bsConfig" />',
        })
        export class AppDpCmp {
          @Input() bsConfig: Partial<BsDatepickerConfig> = new BsDatepickerConfig();
        }
      "#,
    );
    env.write(
        "mod.ts",
        r"
        import {NgModule} from '@angular/core';
        import {BsDatepickerModule} from './wrapper';
        import {AppDpCmp} from './cmp';

        @NgModule({
          declarations: [AppDpCmp],
          imports: [BsDatepickerModule],
          exports: [AppDpCmp, BsDatepickerModule],
        })
        export class AppDpModule {}
      ",
    );

    env.drive_main();
    let cmp_js = env.get_contents("cmp.js");
    assert!(
        cmp_js.contains("\"ngx-bootstrap/datepicker\"")
            || cmp_js.contains("'ngx-bootstrap/datepicker'"),
        "Expected package specifier 'ngx-bootstrap/datepicker' in emitted JS, got:\n{cmp_js}"
    );
    assert!(
        !cmp_js.contains("node_modules/ngx-bootstrap"),
        "Must never emit relative path into node_modules/.../*.d.ts:\n{cmp_js}"
    );
}

#[test]
fn should_handle_star_and_import_export_reexport_chains_classic_secondary_package_json_and_hoisted_monorepo_types()
{
    let env = NgtscTestEnvironment::setup(TestEnvOptions::default());

    // Sub-application `/app/sub/tsconfig.json` specifies local `"typeRoots": ["./node_modules/@types"]`
    // while both `@types/dummy` and `@angular/localize` are hoisted at root `/node_modules/...`,
    // plus `.d.ts` `paths` override and `@tcb/barrel` workspace alias!
    let tsconfig = json!({
        "extends": "../tsconfig-base.json",
        "compilerOptions": {
            "baseUrl": "/",
            "moduleResolution": "node",
            "typeRoots": ["/app/sub/node_modules/@types"],
            "types": ["dummy", "@angular/localize"],
            "paths": {
                "@legacy/ui/modal": ["/node_modules/@legacy/ui/modal/modal.d.ts"],
                "@tcb/barrel": ["/libs/barrel/index.ts"]
            }
        }
    });
    env.write(
        "tsconfig.json",
        &serde_json::to_string_pretty(&tsconfig).unwrap(),
    );
    env.write(
        "/node_modules/@types/dummy/index.d.ts",
        "declare const __HOISTED_DUMMY__: number;",
    );
    env.write(
        "/node_modules/@angular/localize/package.json",
        r#"{"name":"@angular/localize","types":"./types/localize.d.ts"}"#,
    );
    env.write(
        "/node_modules/@angular/localize/types/localize.d.ts",
        "declare global { const $localize: (parts: TemplateStringsArray, ...vals: any[]) => string; } export {};",
    );

    // Classic APF v12/v13 secondary `<sub_dir>/package.json` layout (no `exports` field in root `package.json`)
    env.write(
        "/node_modules/@legacy/ui/package.json",
        r#"{"name":"@legacy/ui","typings":"./index.d.ts"}"#,
    );
    env.write(
        "/node_modules/@legacy/ui/modal/package.json",
        r#"{"name":"@legacy/ui/modal","typings":"./modal.d.ts"}"#,
    );
    env.write(
        "/node_modules/@legacy/ui/modal/modal.d.ts",
        r"
        import * as i0 from '@angular/core';
        export declare class LegacyModalDirective {
          static ɵdir: i0.ɵɵDirectiveDeclaration<LegacyModalDirective, '[legacyModal]', never, never, never, never, never, true, never>;
        }
        export declare class LegacyModalModule {
          static ɵmod: i0.ɵɵNgModuleDeclaration<LegacyModalModule, never, [typeof LegacyModalDirective], [typeof LegacyModalDirective]>;
        }
      ",
    );

    // Multi-hop workspace barrel: `star.ts` (`export * from`) -> `index.ts` (`import ...; export { ... }`)
    env.write(
        "/libs/barrel/star.ts",
        "export * from '@legacy/ui/modal';",
    );
    env.write(
        "/libs/barrel/index.ts",
        r"
        import { LegacyModalModule } from './star';
        export { LegacyModalModule };
      ",
    );

    env.write(
        "cmp.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'app-modal-host',
          standalone: false,
          template: '<div legacyModal></div>',
        })
        export class ModalHostCmp {
          msg = $localize`Hello`;
          num = __HOISTED_DUMMY__;
        }
      "#,
    );
    env.write(
        "mod.ts",
        r"
        import {NgModule} from '@angular/core';
        import {LegacyModalModule} from '@tcb/barrel';
        import {ModalHostCmp} from './cmp';

        @NgModule({
          declarations: [ModalHostCmp],
          imports: [LegacyModalModule],
        })
        export class ModalHostModule {}
      ",
    );

    env.drive_main();
    let cmp_js = env.get_contents("cmp.js");
    assert!(
        cmp_js.contains("\"@legacy/ui/modal\"") || cmp_js.contains("'@legacy/ui/modal'"),
        "Expected '@legacy/ui/modal' specifier in emitted JS, got:\n{cmp_js}"
    );
    assert!(
        !cmp_js.contains("node_modules/@legacy/ui"),
        "Must never emit relative path into node_modules/.../*.d.ts:\n{cmp_js}"
    );
}
