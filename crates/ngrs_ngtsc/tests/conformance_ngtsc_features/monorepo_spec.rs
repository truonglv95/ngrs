//! 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/monorepo_spec.ts`.

use serde_json::json;

use crate::test_env::{NgtscTestEnvironment, TestEnvOptions};

fn setup() -> NgtscTestEnvironment {
    let env = NgtscTestEnvironment::setup_in(TestEnvOptions::default(), "/app");
    env.tsconfig(json!({}));
    env.write(
        "/app/tsconfig-base.json",
        &serde_json::to_string(&json!({ "extends": "../tsconfig-base.json" })).unwrap(),
    );
    env
}

#[test]
fn should_compile_a_project_with_a_reference_above_the_current_dir() {
    let env = setup();
    env.write(
        "/app/index.ts",
        r"
        import {Component, NgModule} from '@angular/core';
        import {LibModule} from '../lib/module';

        @Component({
          selector: 'app-cmp',
          template: '<lib-cmp></lib-cmp>',
          standalone: false,
        })
        export class AppCmp {}

        @NgModule({
          declarations: [AppCmp],
          imports: [LibModule],
        })
        export class AppModule {}
      ",
    );
    env.write(
        "/lib/module.ts",
        r"
        import {NgModule} from '@angular/core';
        import {LibCmp} from './cmp';

        @NgModule({
          declarations: [LibCmp],
          exports: [LibCmp],
        })
        export class LibModule {}
      ",
    );
    env.write(
        "/lib/cmp.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          selector: 'lib-cmp',
          template: '...',
          standalone: false,
        })
        export class LibCmp {}
      ",
    );

    env.drive_main();

    let js_contents = env.get_contents("app/index.js");
    assert!(
        js_contents.contains(r#"import * as i1 from "../lib/cmp";"#),
        "js:\n{js_contents}"
    );
}

#[test]
fn should_compile_a_project_with_a_reference_into_the_same_dir() {
    let env = setup();
    env.write(
        "/app/index.ts",
        r"
        import {Component, NgModule} from '@angular/core';
        import {TargetModule} from './target';

        @Component({
          selector: 'app-cmp',
          template: '<target-cmp></target-cmp>',
          standalone: false,
        })
        export class AppCmp {}

        @NgModule({
          declarations: [AppCmp],
          imports: [TargetModule],
        })
        export class AppModule {}
      ",
    );
    env.write(
        "/app/target.ts",
        r"
        import {Component, NgModule} from '@angular/core';

        @Component({
          selector: 'target-cmp',
          template: '...',
          standalone: false,
        })
        export class TargetCmp {}

        @NgModule({
          declarations: [TargetCmp],
          exports: [TargetCmp],
        })
        export class TargetModule {}
      ",
    );

    env.drive_main();

    let js_contents = env.get_contents("app/index.js");
    assert!(
        js_contents.contains(r#"import * as i1 from "./target";"#),
        "js:\n{js_contents}"
    );
}
