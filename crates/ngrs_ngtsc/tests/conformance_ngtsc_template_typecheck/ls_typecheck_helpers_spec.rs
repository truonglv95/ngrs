// 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/ls_typecheck_helpers_spec.ts`.

use serde_json::json;

use super::test_support::{NgtscTestEnvironment, get_class, node_get_text};

fn setup_env() -> NgtscTestEnvironment {
    let env = NgtscTestEnvironment::setup();
    env.tsconfig(
        json!({
            "strictTemplates": true,
            "_enableTemplateTypeChecker": true
        }),
        None,
        None,
    );
    env
}

// ============================================================================
// describe('full type checking', () => describe('supports `getPrimaryAngularDecorator()` '))
// ============================================================================

#[test]
fn get_primary_angular_decorator_for_components() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test-cmp',
          template: '<div></div>',
        })
        export class TestCmp {}
        ",
    );
    let mut driven = env.drive_template_type_checker();
    let sf = driven
        .program
        .get_source_file("/test.ts")
        .expect("expected /test.ts");
    let decorator = driven
        .compiler
        .get_template_type_checker()
        .get_primary_angular_decorator(&get_class(sf, "TestCmp"))
        .expect("expected @Component decorator");
    assert!(
        node_get_text(sf, decorator).contains("selector: 'test-cmp'"),
        "Expected decorator text to contain `selector: 'test-cmp'`, got: {}",
        node_get_text(sf, decorator)
    );
}

#[test]
fn get_primary_angular_decorator_for_pipes() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Pipe, PipeTransform} from '@angular/core';

        @Pipe({name: 'expPipe'})
        export class ExpPipe implements PipeTransform {
          transform(value: number, exponent = 1): number {
            return Math.pow(value, exponent);
          }
        }
        ",
    );
    let mut driven = env.drive_template_type_checker();
    let sf = driven
        .program
        .get_source_file("/test.ts")
        .expect("expected /test.ts");
    let decorator = driven
        .compiler
        .get_template_type_checker()
        .get_primary_angular_decorator(&get_class(sf, "ExpPipe"))
        .expect("expected @Pipe decorator");
    assert!(
        node_get_text(sf, decorator).contains("name: 'expPipe'"),
        "Expected decorator text to contain `name: 'expPipe'`, got: {}",
        node_get_text(sf, decorator)
    );
}

#[test]
fn get_primary_angular_decorator_for_ng_modules() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {NgModule} from '@angular/core';

        @NgModule({
          declarations: [],
          imports: [],
          providers: [],
          bootstrap: []
        })
        export class AppModule {}
        ",
    );
    let mut driven = env.drive_template_type_checker();
    let sf = driven
        .program
        .get_source_file("/test.ts")
        .expect("expected /test.ts");
    let decorator = driven
        .compiler
        .get_template_type_checker()
        .get_primary_angular_decorator(&get_class(sf, "AppModule"))
        .expect("expected @NgModule decorator");
    assert!(
        node_get_text(sf, decorator).contains("declarations: []"),
        "Expected decorator text to contain `declarations: []`, got: {}",
        node_get_text(sf, decorator)
    );
}

// ============================================================================
// describe('supports `getOwningNgModule()` ')
// ============================================================================

#[test]
fn get_owning_ng_module_for_components() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component, NgModule} from '@angular/core';

        @NgModule({
          declarations: [AppCmp],
          imports: [],
          providers: [],
          bootstrap: [AppCmp]
        })
        export class AppModule {}

        @Component({
          selector: 'app-cmp',
          template: '<div></div>',
          standalone: false,
        })
        export class AppCmp {}
        ",
    );
    let mut driven = env.drive_template_type_checker();
    let sf = driven
        .program
        .get_source_file("/test.ts")
        .expect("expected /test.ts");
    let ng_module_known = get_class(sf, "AppModule");
    let ng_module_retrieved = driven
        .compiler
        .get_template_type_checker()
        .get_owning_ng_module(&get_class(sf, "AppCmp"));
    assert_eq!(ng_module_retrieved, Some(ng_module_known));
}

#[test]
fn get_owning_ng_module_for_standalone_components_which_should_be_null() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component, NgModule} from '@angular/core';

        @NgModule({
          declarations: [AppCmp],
          imports: [],
          providers: [],
          bootstrap: [AppCmp]
        })
        export class AppModule {}

        @Component({
          selector: 'app-cmp',
          template: '<div></div>',
        })
        export class AppCmp {}
        ",
    );
    let mut driven = env.drive_template_type_checker();
    let sf = driven
        .program
        .get_source_file("/test.ts")
        .expect("expected /test.ts");
    let _ng_module_known = get_class(sf, "AppModule");
    let ng_module_retrieved = driven
        .compiler
        .get_template_type_checker()
        .get_owning_ng_module(&get_class(sf, "AppCmp"));
    assert_eq!(ng_module_retrieved, None);
}

#[test]
fn get_owning_ng_module_for_pipes() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component, NgModule, Pipe, PipeTransform} from '@angular/core';

        @NgModule({
          declarations: [ExpPipe],
          imports: [],
          providers: [],
        })
        export class PipeModule {}

        @Pipe({name: 'expPipe'})
        export class ExpPipe implements PipeTransform {
          transform(value: number, exponent = 1): number {
            return Math.pow(value, exponent);
          }
        }
        ",
    );
    let mut driven = env.drive_template_type_checker();
    let sf = driven
        .program
        .get_source_file("/test.ts")
        .expect("expected /test.ts");
    let ng_module_known = get_class(sf, "PipeModule");
    let ng_module_retrieved = driven
        .compiler
        .get_template_type_checker()
        .get_owning_ng_module(&get_class(sf, "ExpPipe"));
    assert_eq!(ng_module_retrieved, Some(ng_module_known));
}

// ============================================================================
// describe('can retrieve candidate pipes` ')
// ============================================================================

#[test]
fn can_retrieve_candidate_pipes_which_are_out_of_scope() {
    let env = setup_env();
    env.write(
        "one.ts",
        r"
        import {Pipe} from '@angular/core';

        @Pipe({name: 'foo-pipe'})
        export class OnePipe {}
        ",
    );
    env.write(
        "two.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          selector: 'two-cmp',
          template: '<div></div>',
        })
        export class TwoCmp {}
        ",
    );
    let mut driven = env.drive_template_type_checker();
    let sf = driven
        .program
        .get_source_file("/one.ts")
        .expect("expected /one.ts");
    let pipes = driven
        .compiler
        .get_template_type_checker()
        .get_potential_pipes(&get_class(sf, "OnePipe"));
    let names: Vec<Option<&str>> = pipes.iter().map(|p| p.name.as_deref()).collect();
    assert!(
        names.contains(&Some("foo-pipe")),
        "Expected candidate pipes to include 'foo-pipe', got: {names:?}"
    );
}
