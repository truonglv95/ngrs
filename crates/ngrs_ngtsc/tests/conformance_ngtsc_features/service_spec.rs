//! 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/service_spec.ts`.

use pretty_assertions::assert_eq;
use serde_json::json;

use crate::test_env::{NgtscTestEnvironment, TestEnvOptions, extract_message};

fn setup() -> NgtscTestEnvironment {
    let env = NgtscTestEnvironment::setup(TestEnvOptions::default());
    env.tsconfig(json!({}));
    env
}

#[test]
fn should_compile_an_service_class() {
    let env = setup();
    env.write(
        "test.ts",
        r"
          import {Service} from '@angular/core';

          @Service()
          export class TestService {}
        ",
    );
    env.drive_main();

    let js_contents = env.get_contents("test.js");
    let dts_contents = env.get_contents("test.d.ts");
    assert!(!js_contents.contains("__decorate"), "js:\n{js_contents}");
    assert!(
        js_contents.contains("TestService.ɵfac ="),
        "js:\n{js_contents}"
    );
    assert!(
        js_contents.contains("TestService.ɵprov ="),
        "js:\n{js_contents}"
    );
    assert!(
        dts_contents.contains("static ɵfac: i0.ɵɵFactoryDeclaration<TestService, never>;"),
        "dts:\n{dts_contents}"
    );
    assert!(
        dts_contents.contains("static ɵprov: i0.ɵɵInjectableDeclaration<any>;"),
        "dts:\n{dts_contents}"
    );
}

#[test]
fn should_report_if_an_service_class_has_another_angular_decorator() {
    let env = setup();
    env.write(
        "test.ts",
        r"
          import {Service, Pipe} from '@angular/core';

          @Service()
          @Pipe({name: 'foo'})
          export class TestService {}
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert_eq!(
        extract_message(&diags[0]),
        "Cannot apply more than one Angular decorator on an @Service class."
    );
}

#[test]
fn should_report_if_an_service_class_uses_constructor_based_di_from_its_own_constructor() {
    let env = setup();
    env.write(
        "test.ts",
        r"
          import {Service, ApplicationRef} from '@angular/core';

          @Service()
          export class TestService {
            constructor(appRef: ApplicationRef) {}
          }
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert_eq!(
        extract_message(&diags[0]),
        "@Service class cannot use constructor dependency injection. Use the `inject` function instead."
    );
}

#[test]
fn should_report_if_an_service_class_uses_constructor_based_di_from_an_inherited_constructor() {
    let env = setup();
    env.write(
        "grandparent.ts",
        r"
          import {Injectable, ApplicationRef} from '@angular/core';

          @Injectable()
          export class GrandparentService {
            constructor(appRef: ApplicationRef) {}
          }
        ",
    );
    env.write(
        "parent.ts",
        r"
          import {Injectable} from '@angular/core';
          import {GrandparentService} from './grandparent';

          @Injectable()
          export class ParentService extends GrandparentService {}
        ",
    );
    env.write(
        "test.ts",
        r"
          import {Service} from '@angular/core';
          import {ParentService} from './parent';

          @Service()
          export class TestService extends ParentService {}
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert_eq!(
        extract_message(&diags[0]),
        "@Service class cannot use constructor dependency injection. Use the `inject` function instead."
    );
}
