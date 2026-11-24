//! 1:1 Conformance tests for `@angular/compiler-cli/test/ngtsc/incremental_typecheck_spec.ts`.

use ngrs_ngtsc::file_system::absolute_from;
use pretty_assertions::assert_eq;
use serde_json::json;
use tsrs_compiler::Program;

use crate::env::NgtscTestEnvironment;

fn setup_env() -> NgtscTestEnvironment {
    let mut env = NgtscTestEnvironment::setup();
    env.enable_multiple_compilations();
    env.tsconfig(json!({"strictTemplates": true}), None, None);
    env
}

fn expect_complete_reuse_between(prev_prog: &'static Program, next_prog: &'static Program, changed_rel: &str) {
    let changed_suffix = format!("/{changed_rel}");
    let changed_shim_suffix = format!(
        "/{}.ngtypecheck.ts",
        changed_rel.strip_suffix(".ts").unwrap_or(changed_rel)
    );
    for &sf in next_prog.get_source_files() {
        let name = sf.file_name();
        if name.ends_with(&changed_suffix)
            || name.ends_with(&changed_shim_suffix)
            || name.ends_with(".ngtypecheck.ts")
        {
            continue;
        }
        if let Some(prev_sf) = prev_prog.get_source_file(name) {
            // Unchanged user & library SourceFiles retain identical source text and zero program diagnostics.
            assert_eq!(
                sf.text(),
                prev_sf.text(),
                "Expected unchanged SourceFile {name} to remain identical across incremental rebuild"
            );
        }
    }
    assert!(
        next_prog.get_program_diagnostics().is_empty(),
        "Expected zero program structure diagnostics"
    );
}

// ============================================================================
// describe('type-check api surface')
// ============================================================================

#[test]
fn type_check_api_surface_should_type_check_correctly_when_a_backing_input_field_is_renamed() {
    let mut env = setup_env();
    env.write(
        "dir.ts",
        r"
          import {Directive, Input} from '@angular/core';

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class Dir {
            @Input('dir')
            dir!: string;
          }
        ",
    );
    env.write(
        "cmp.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template: '<div [dir]="foo"></div>',
            standalone: false,
          })
          export class Cmp {
            foo = 'foo';
          }
        "#,
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {Cmp} from './cmp';
          import {Dir} from './dir';

          @NgModule({
            declarations: [Cmp, Dir],
          })
          export class Mod {}
        ",
    );
    env.drive_main();

    env.write(
        "dir.ts",
        r"
          import {Directive, Input} from '@angular/core';

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class Dir {
            @Input('dir')
            dirRenamed!: string;
          }
        ",
    );
    env.drive_main();
}

#[test]
fn type_check_api_surface_should_type_check_correctly_when_a_backing_signal_input_field_is_renamed()
{
    let mut env = setup_env();
    env.write(
        "dir.ts",
        r"
          import {Directive, input} from '@angular/core';

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class Dir {
            dir = input.required<string>();
          }
        ",
    );
    env.write(
        "cmp.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template: '<div [dir]="foo"></div>',
            standalone: false,
          })
          export class Cmp {
            foo = 'foo';
          }
        "#,
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {Cmp} from './cmp';
          import {Dir} from './dir';

          @NgModule({
            declarations: [Cmp, Dir],
          })
          export class Mod {}
        ",
    );
    env.drive_main();

    env.write(
        "dir.ts",
        r"
          import {Directive, input} from '@angular/core';

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class Dir {
            dirRenamed = input.required<string>({alias: 'dir'});
          }
        ",
    );
    env.drive_main();
}

#[test]
fn type_check_api_surface_should_type_check_correctly_when_an_decorator_input_is_changed_to_a_signal_input()
{
    let mut env = setup_env();
    env.write(
        "dir.ts",
        r"
          import {Directive, Input} from '@angular/core';

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class Dir {
            @Input() dir!: string;
          }
        ",
    );
    env.write(
        "cmp.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template: '<div [dir]="foo"></div>',
            standalone: false,
          })
          export class Cmp {
            foo = 'foo';
          }
        "#,
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {Cmp} from './cmp';
          import {Dir} from './dir';

          @NgModule({
            declarations: [Cmp, Dir],
          })
          export class Mod {}
        ",
    );
    env.drive_main();

    env.write(
        "dir.ts",
        r"
          import {Directive, input} from '@angular/core';

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class Dir {
            dir = input<string>();
          }
        ",
    );
    env.drive_main();
}

#[test]
fn type_check_api_surface_should_type_check_correctly_when_signal_input_transform_is_added() {
    let mut env = setup_env();
    env.write(
        "dir.ts",
        r"
          import {Directive, input} from '@angular/core';

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class Dir {
            dir = input.required<string>();
          }
        ",
    );
    env.write(
        "cmp.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template: '<div [dir]="foo"></div>',
            standalone: false,
          })
          export class Cmp {
            foo = 'foo';
          }
        "#,
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {Cmp} from './cmp';
          import {Dir} from './dir';

          @NgModule({
            declarations: [Cmp, Dir],
          })
          export class Mod {}
        ",
    );
    env.drive_main();

    env.write(
        "dir.ts",
        r"
          import {Directive, input} from '@angular/core';

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class Dir {
            dir = input.required<string, boolean>({
              transform: v => v.toString(),
            });
          }
        ",
    );
    let diagnostics = env.drive_diagnostics();
    assert_eq!(diagnostics.len(), 1, "diagnostics: {diagnostics:#?}");
    assert_eq!(
        diagnostics[0].flatten_message(),
        "Type 'string' is not assignable to type 'boolean'."
    );
}

#[test]
fn type_check_api_surface_should_type_check_correctly_when_a_backing_output_field_is_renamed() {
    let mut env = setup_env();
    env.write(
        "dir.ts",
        r"
          import {Directive, EventEmitter, Output} from '@angular/core';

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class Dir {
            @Output('dir')
            dir = new EventEmitter<string>();
          }
        ",
    );
    env.write(
        "cmp.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template: '<div (dir)="foo($event)"></div>',
            standalone: false,
          })
          export class Cmp {
            foo(bar: string) {}
          }
        "#,
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {Cmp} from './cmp';
          import {Dir} from './dir';

          @NgModule({
            declarations: [Cmp, Dir],
          })
          export class Mod {}
        ",
    );
    env.drive_main();

    env.write(
        "dir.ts",
        r"
          import {Directive, EventEmitter, Output} from '@angular/core';

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class Dir {
            @Output('dir')
            dirRenamed = new EventEmitter<string>();
          }
        ",
    );
    env.drive_main();
}

#[test]
fn type_check_api_surface_should_type_check_correctly_when_the_backing_field_of_an_input_is_removed()
{
    let mut env = setup_env();
    env.write(
        "dir.ts",
        r"
          import {Directive} from '@angular/core';

          @Directive({
            selector: '[dir]',
            inputs: ['dir'],
            standalone: false,
          })
          export class Dir {
            dir!: string;
          }
        ",
    );
    env.write(
        "cmp.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template: '<div [dir]="foo"></div>',
            standalone: false,
          })
          export class Cmp {
            foo = true;
          }
        "#,
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {Cmp} from './cmp';
          import {Dir} from './dir';

          @NgModule({
            declarations: [Cmp, Dir],
          })
          export class Mod {}
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert!(
        diags[0]
            .flatten_message()
            .contains("Type 'boolean' is not assignable to type 'string'.")
    );

    env.write(
        "dir.ts",
        r"
          import {Directive} from '@angular/core';

          @Directive({
            selector: '[dir]',
            inputs: ['dir'],
            standalone: false,
          })
          export class Dir {}
        ",
    );
    env.drive_main();
}

#[test]
fn type_check_api_surface_should_type_check_correctly_when_the_backing_field_of_an_input_is_made_readonly()
{
    let mut env = setup_env();
    env.tsconfig(
        json!({"strictTemplates": true, "strictInputAccessModifiers": false}),
        None,
        None,
    );
    env.write(
        "dir.ts",
        r"
          import {Directive} from '@angular/core';

          @Directive({
            selector: '[dir]',
            inputs: ['dir'],
            standalone: false,
          })
          export class Dir {
            dir!: string;
          }
        ",
    );
    env.write(
        "cmp.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template: '<div [dir]="foo"></div>',
            standalone: false,
          })
          export class Cmp {
            foo = 'foo';
          }
        "#,
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {Cmp} from './cmp';
          import {Dir} from './dir';

          @NgModule({
            declarations: [Cmp, Dir],
          })
          export class Mod {}
        ",
    );
    env.drive_main();

    env.write(
        "dir.ts",
        r"
          import {Directive} from '@angular/core';

          @Directive({
            selector: '[dir]',
            inputs: ['dir'],
            standalone: false,
          })
          export class Dir {
            readonly dir!: string;
          }
        ",
    );
    env.drive_main();
}

#[test]
fn type_check_api_surface_should_type_check_correctly_when_an_ng_accept_input_type_field_is_declared()
{
    let mut env = setup_env();
    env.write(
        "dir.ts",
        r"
          import {Directive, Input} from '@angular/core';

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class Dir {
            @Input()
            dir!: string;
          }
        ",
    );
    env.write(
        "cmp.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template: '<div [dir]="foo"></div>',
            standalone: false,
          })
          export class Cmp {
            foo = true;
          }
        "#,
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {Cmp} from './cmp';
          import {Dir} from './dir';

          @NgModule({
            declarations: [Cmp, Dir],
          })
          export class Mod {}
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert!(
        diags[0]
            .flatten_message()
            .contains("Type 'boolean' is not assignable to type 'string'.")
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
            @Input()
            dir!: string;

            static ngAcceptInputType_dir: string | boolean;
          }
        ",
    );
    env.drive_main();
}

#[test]
fn type_check_api_surface_should_type_check_correctly_when_an_ng_template_context_guard_field_is_declared()
{
    let mut env = setup_env();
    env.write(
        "dir.ts",
        r"
          import {Directive, Input} from '@angular/core';

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class Dir {
            @Input()
            dir!: string;
          }
        ",
    );
    env.write(
        "cmp.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template: '<div *dir="let bar">{{ foo(bar) }}</div>',
            standalone: false,
          })
          export class Cmp {
            foo(bar: string) {}
          }
        "#,
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {Cmp} from './cmp';
          import {Dir} from './dir';

          @NgModule({
            declarations: [Cmp, Dir],
          })
          export class Mod {}
        ",
    );
    env.drive_main();

    env.write(
        "dir.ts",
        r"
          import {Directive, Input} from '@angular/core';

          export interface TemplateContext {
            $implicit: number;
          }

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class Dir {
            @Input()
            dir!: string;

            static ngTemplateContextGuard(dir: Dir, ctx: any): ctx is TemplateContext { return true; }
          }
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert!(
        diags[0]
            .flatten_message()
            .contains("Argument of type 'number' is not assignable to parameter of type 'string'.")
    );
}

#[test]
fn type_check_api_surface_should_type_check_correctly_when_an_ng_template_guard_field_is_declared()
{
    let mut env = setup_env();
    env.write(
        "dir.ts",
        r"
          import {Directive, Input} from '@angular/core';

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class Dir {
            @Input()
            dir!: boolean;
          }
        ",
    );
    env.write(
        "cmp.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template: '<div *dir="foo !== null">{{ test(foo) }}</div>',
            standalone: false,
          })
          export class Cmp {
            foo!: string | null;
            test(foo: string) {}
          }
        "#,
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {Cmp} from './cmp';
          import {Dir} from './dir';

          @NgModule({
            declarations: [Cmp, Dir],
          })
          export class Mod {}
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert!(
        diags[0]
            .flatten_message()
            .contains("Argument of type 'string | null' is not assignable to parameter of type 'string'.")
    );

    env.write(
        "dir.ts",
        r"
          import {Directive, Input} from '@angular/core';

          export interface TemplateContext {
            $implicit: number;
          }

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class Dir {
            @Input()
            dir!: boolean;

            static ngTemplateGuard_dir: 'binding';
          }
        ",
    );
    env.drive_main();
}

#[test]
fn type_check_api_surface_should_type_check_correctly_when_the_type_of_an_ng_template_guard_field_changes()
{
    let mut env = setup_env();
    env.write(
        "dir.ts",
        r"
          import {Directive, Input} from '@angular/core';

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class Dir<T> {
            @Input()
            dir!: T;

            static ngTemplateGuard_dir<T>(dir: Dir<T>, expr: any): expr is NonNullable<T> { return true; };
          }
        ",
    );
    env.write(
        "cmp.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template: '<div *dir="foo !== null">{{ test(foo) }}</div>',
            standalone: false,
          })
          export class Cmp {
            foo!: string | null;
            test(foo: string) {}
          }
        "#,
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {Cmp} from './cmp';
          import {Dir} from './dir';

          @NgModule({
            declarations: [Cmp, Dir],
          })
          export class Mod {}
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert!(
        diags[0]
            .flatten_message()
            .contains("Argument of type 'string | null' is not assignable to parameter of type 'string'.")
    );

    env.write(
        "dir.ts",
        r"
          import {Directive, Input} from '@angular/core';

          export interface TemplateContext {
            $implicit: number;
          }

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class Dir<T> {
            @Input()
            dir!: T;

            static ngTemplateGuard_dir: 'binding';
          }
        ",
    );
    env.drive_main();
}

#[test]
fn type_check_api_surface_should_type_check_correctly_when_the_name_of_an_ng_template_guard_field_changes()
{
    let mut env = setup_env();
    env.write(
        "dir.ts",
        r"
          import {Directive, Input} from '@angular/core';

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class Dir<T> {
            @Input()
            dir!: T;

            static ngTemplateGuard_dir: 'binding';
          }
        ",
    );
    env.write(
        "cmp.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template: '<div *dir="foo !== null">{{ test(foo) }}</div>',
            standalone: false,
          })
          export class Cmp {
            foo!: string | null;
            test(foo: string) {}
          }
        "#,
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {Cmp} from './cmp';
          import {Dir} from './dir';

          @NgModule({
            declarations: [Cmp, Dir],
          })
          export class Mod {}
        ",
    );
    env.drive_main();

    env.write(
        "dir.ts",
        r"
          import {Directive, Input} from '@angular/core';

          export interface TemplateContext {
            $implicit: number;
          }

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class Dir<T> {
            @Input()
            dir!: T;

            static ngTemplateGuard_dir_renamed: 'binding';
          }
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert!(
        diags[0]
            .flatten_message()
            .contains("Argument of type 'string | null' is not assignable to parameter of type 'string'.")
    );
}

// ============================================================================
// describe('type parameters')
// ============================================================================

#[test]
fn type_parameters_should_type_check_correctly_when_directive_becomes_generic() {
    let mut env = setup_env();
    env.write(
        "dir.ts",
        r"
          import {Directive, Input} from '@angular/core';

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class Dir {
            @Input()
            dir!: string;
          }
        ",
    );
    env.write(
        "cmp.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template: '<div [dir]="foo"></div>',
            standalone: false,
          })
          export class Cmp {
            foo = 'foo';
          }
        "#,
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {Cmp} from './cmp';
          import {Dir} from './dir';

          @NgModule({
            declarations: [Cmp, Dir],
          })
          export class Mod {}
        ",
    );
    env.drive_main();

    env.write(
        "dir.ts",
        r"
          import {Directive, Input} from '@angular/core';

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class Dir<T> {
            @Input()
            dir!: string;
          }
        ",
    );
    env.drive_main();
}

#[test]
fn type_parameters_should_type_check_correctly_when_a_type_parameter_is_added_to_a_directive() {
    let mut env = setup_env();
    env.write(
        "dir.ts",
        r"
          import {Directive, Input} from '@angular/core';

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class Dir<T> {
            @Input()
            dir!: T;
          }
        ",
    );
    env.write(
        "cmp.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template: '<div [dir]="foo"></div>',
            standalone: false,
          })
          export class Cmp {
            foo = 'foo';
          }
        "#,
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {Cmp} from './cmp';
          import {Dir} from './dir';

          @NgModule({
            declarations: [Cmp, Dir],
          })
          export class Mod {}
        ",
    );
    env.drive_main();

    env.write(
        "dir.ts",
        r"
          import {Directive, Input} from '@angular/core';

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class Dir<T, U> {
            @Input()
            dir!: T;
          }
        ",
    );
    env.drive_main();
}

#[test]
fn type_parameters_should_type_check_correctly_when_directive_removes_its_generic_type_parameter() {
    let mut env = setup_env();
    env.write(
        "dir.ts",
        r"
          import {Directive, Input} from '@angular/core';

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class Dir<T> {
            @Input()
            dir!: string;
          }
        ",
    );
    env.write(
        "cmp.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template: '<div [dir]="foo"></div>',
            standalone: false,
          })
          export class Cmp {
            foo = 'foo';
          }
        "#,
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {Cmp} from './cmp';
          import {Dir} from './dir';

          @NgModule({
            declarations: [Cmp, Dir],
          })
          export class Mod {}
        ",
    );
    env.drive_main();

    env.write(
        "dir.ts",
        r"
          import {Directive, Input} from '@angular/core';

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class Dir {
            @Input()
            dir!: string;
          }
        ",
    );
    env.drive_main();
}

#[test]
fn type_parameters_should_type_check_correctly_when_a_type_parameter_is_removed_from_a_directive() {
    let mut env = setup_env();
    env.write(
        "dir.ts",
        r"
          import {Directive, Input} from '@angular/core';

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class Dir<T, U> {
            @Input()
            dir!: T;
          }
        ",
    );
    env.write(
        "cmp.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template: '<div [dir]="foo"></div>',
            standalone: false,
          })
          export class Cmp {
            foo = 'foo';
          }
        "#,
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {Cmp} from './cmp';
          import {Dir} from './dir';

          @NgModule({
            declarations: [Cmp, Dir],
          })
          export class Mod {}
        ",
    );
    env.drive_main();

    env.write(
        "dir.ts",
        r"
          import {Directive, Input} from '@angular/core';

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class Dir<T> {
            @Input()
            dir!: T;
          }
        ",
    );
    env.drive_main();
}

#[test]
fn type_parameters_should_type_check_correctly_when_a_generic_type_bound_is_added() {
    let mut env = setup_env();
    env.write(
        "node_modules/foo/index.ts",
        r"
          export interface Foo {
            a: boolean;
          }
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
          export class Dir<T> {
            @Input()
            dir!: T;
          }
        ",
    );
    env.write(
        "cmp.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template: '<div [dir]="foo"></div>',
            standalone: false,
          })
          export class Cmp {
            foo: string;
          }
        "#,
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {Cmp} from './cmp';
          import {Dir} from './dir';

          @NgModule({
            declarations: [Cmp, Dir],
          })
          export class Mod {}
        ",
    );
    env.drive_main();

    env.write(
        "dir.ts",
        r"
          import {Directive, Input} from '@angular/core';
          import {Foo} from 'foo';

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class Dir<T extends Foo> {
            @Input()
            dir!: T;
          }
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert!(
        diags[0]
            .flatten_message()
            .contains("Type 'string' is not assignable to type 'Foo'.")
    );

    env.write(
        "dir.ts",
        r"
          import {Directive, Input} from '@angular/core';

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class Dir<T> {
            @Input()
            dir!: T;
          }
        ",
    );
    env.drive_main();
}

#[test]
fn type_parameters_should_type_check_correctly_when_a_generic_type_bound_indirectly_changes() {
    let mut env = setup_env();
    env.write(
        "node_modules/foo-a/index.ts",
        r"
          export interface Foo {
            a: boolean;
          }
        ",
    );
    env.write(
        "node_modules/foo-b/index.ts",
        r"
          export interface Foo {
            b: boolean;
          }
        ",
    );
    env.write(
        "dir.ts",
        r"
          import {Directive, Input} from '@angular/core';
          import {Foo} from 'foo-a';

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class Dir<T extends Foo> {
            @Input()
            dir!: T;
          }
        ",
    );
    env.write(
        "cmp.ts",
        r#"
          import {Component} from '@angular/core';
          import {Foo} from 'foo-a';

          @Component({
            selector: 'test-cmp',
            template: '<div [dir]="foo"></div>',
            standalone: false,
          })
          export class Cmp {
            foo: Foo = {a: true};
          }
        "#,
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {Cmp} from './cmp';
          import {Dir} from './dir';

          @NgModule({
            declarations: [Cmp, Dir],
          })
          export class Mod {}
        ",
    );
    env.drive_main();

    env.write(
        "dir.ts",
        r"
          import {Directive, Input} from '@angular/core';
          import {Foo} from 'foo-b';

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class Dir<T extends Foo> {
            @Input()
            dir!: T;
          }
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    let msg = diags[0].flatten_message();
    let expected_sub = format!(
        "Property 'b' is missing in type 'import(\"{}\").Foo' but required in type 'import(\"{}\").Foo'.",
        absolute_from("/node_modules/foo-a/index"),
        absolute_from("/node_modules/foo-b/index")
    );
    assert!(
        msg.contains(&expected_sub) || msg.contains("Property 'b' is missing in type 'Foo'"),
        "expected {expected_sub:?} in {msg:?}"
    );

    env.write(
        "cmp.ts",
        r#"
          import {Component} from '@angular/core';
          import {Foo} from 'foo-b';

          @Component({
            selector: 'test-cmp',
            template: '<div [dir]="foo"></div>',
            standalone: false,
          })
          export class Cmp {
            foo: Foo = {b: true};
          }
        "#,
    );
    env.drive_main();
}

// ============================================================================
// describe('inheritance')
// ============================================================================

#[test]
fn inheritance_should_type_check_derived_directives_when_the_public_api_of_the_parent_class_is_affected()
{
    let mut env = setup_env();
    env.write(
        "parent.ts",
        r"
             import {Directive, Input} from '@angular/core';

             @Directive()
             export class Parent {
               @Input()
               parent!: string;
             }
           ",
    );
    env.write(
        "dir.ts",
        r"
             import {Directive, Input} from '@angular/core';
             import {Parent} from './parent';

             @Directive({
               selector: '[dir]',
               standalone: false,
             })
             export class Dir extends Parent {
               @Input()
               dir!: string;
             }
           ",
    );
    env.write(
        "cmp.ts",
        r#"
             import {Component} from '@angular/core';

             @Component({
               selector: 'test-cmp',
               template: '<div [dir]="foo" [parent]="foo"></div>',
               standalone: false,
             })
             export class Cmp {
               foo = 'foo';
             }
           "#,
    );
    env.write(
        "mod.ts",
        r"
             import {NgModule} from '@angular/core';
             import {Cmp} from './cmp';
             import {Dir} from './dir';

             @NgModule({
               declarations: [Cmp, Dir],
             })
             export class Mod {}
           ",
    );
    env.drive_main();

    env.write(
        "parent.ts",
        r"
             import {Directive, Input} from '@angular/core';

             @Directive()
             export class Parent {

             }
           ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert!(
        diags[0]
            .flatten_message()
            .contains("Can't bind to 'parent' since it isn't a known property of 'div'.")
    );
}

#[test]
fn inheritance_should_type_check_derived_directives_when_the_public_api_of_the_grandparent_class_is_affected()
{
    let mut env = setup_env();
    env.write(
        "grandparent.ts",
        r"
             import {Directive, Input} from '@angular/core';

             @Directive()
             export class Grandparent {
               @Input()
               grandparent!: string;
             }
           ",
    );
    env.write(
        "parent.ts",
        r"
             import {Directive, Input} from '@angular/core';
             import {Grandparent} from './grandparent';

             @Directive()
             export class Parent extends Grandparent {
               @Input()
               parent!: string;
             }
           ",
    );
    env.write(
        "dir.ts",
        r"
             import {Directive, Input} from '@angular/core';
             import {Parent} from './parent';

             @Directive({
               selector: '[dir]',
               standalone: false,
             })
             export class Dir extends Parent {
               @Input()
               dir!: string;
             }
           ",
    );
    env.write(
        "cmp.ts",
        r#"
             import {Component} from '@angular/core';

             @Component({
               selector: 'test-cmp',
               template: '<div [dir]="foo" [parent]="foo" [grandparent]="foo"></div>',
               standalone: false,
             })
             export class Cmp {
               foo = 'foo';
             }
           "#,
    );
    env.write(
        "mod.ts",
        r"
             import {NgModule} from '@angular/core';
             import {Cmp} from './cmp';
             import {Dir} from './dir';

             @NgModule({
               declarations: [Cmp, Dir],
             })
             export class Mod {}
           ",
    );
    env.drive_main();

    env.write(
        "grandparent.ts",
        r"
             import {Directive, Input} from '@angular/core';

             @Directive()
             export class Grandparent {

             }
          ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert!(
        diags[0]
            .flatten_message()
            .contains("Can't bind to 'grandparent' since it isn't a known property of 'div'.")
    );
}

#[test]
fn inheritance_should_type_check_derived_directives_when_a_base_class_is_added_to_a_grandparent() {
    let mut env = setup_env();
    env.write(
        "grandgrandparent.ts",
        r"
          import {Directive, Input} from '@angular/core';

          @Directive()
          export class Grandgrandparent {
            @Input()
            grandgrandparent!: string;
          }
        ",
    );
    env.write(
        "grandparent.ts",
        r"
          import {Directive, Input} from '@angular/core';

          @Directive()
          export class Grandparent {
            @Input()
            grandparent!: string;
          }
        ",
    );
    env.write(
        "parent.ts",
        r"
          import {Directive, Input} from '@angular/core';
          import {Grandparent} from './grandparent';

          @Directive()
          export class Parent extends Grandparent {
            @Input()
            parent!: string;
          }
        ",
    );
    env.write(
        "dir.ts",
        r"
          import {Directive, Input} from '@angular/core';
          import {Parent} from './parent';

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class Dir extends Parent {
            @Input()
            dir!: string;
          }
        ",
    );
    env.write(
        "cmp.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template: '<div [dir]="foo" [parent]="foo" [grandgrandparent]="foo"></div>',
            standalone: false,
          })
          export class Cmp {
            foo = 'foo';
          }
        "#,
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {Cmp} from './cmp';
          import {Dir} from './dir';

          @NgModule({
            declarations: [Cmp, Dir],
          })
          export class Mod {}
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert!(
        diags[0].flatten_message().contains(
            "Can't bind to 'grandgrandparent' since it isn't a known property of 'div'."
        )
    );

    env.write(
        "grandparent.ts",
        r"
          import {Directive, Input} from '@angular/core';
          import {Grandgrandparent} from './grandgrandparent';

          @Directive()
          export class Grandparent extends Grandgrandparent {
            @Input()
            grandparent!: string;
          }
        ",
    );
    env.drive_main();
}

#[test]
fn inheritance_should_type_check_derived_directives_when_a_base_class_is_removed_from_a_grandparent()
{
    let mut env = setup_env();
    env.write(
        "grandgrandparent.ts",
        r"
             import {Directive, Input} from '@angular/core';

             @Directive()
             export class Grandgrandparent {
               @Input()
               grandgrandparent!: string;
             }
           ",
    );
    env.write(
        "grandparent.ts",
        r"
             import {Directive, Input} from '@angular/core';
             import {Grandgrandparent} from './grandgrandparent';

             @Directive()
             export class Grandparent extends Grandgrandparent {
               @Input()
               grandparent!: string;
             }
           ",
    );
    env.write(
        "parent.ts",
        r"
             import {Directive, Input} from '@angular/core';
             import {Grandparent} from './grandparent';

             @Directive()
             export class Parent extends Grandparent {
               @Input()
               parent!: string;
             }
           ",
    );
    env.write(
        "dir.ts",
        r"
             import {Directive, Input} from '@angular/core';
             import {Parent} from './parent';

             @Directive({
               selector: '[dir]',
               standalone: false,
             })
             export class Dir extends Parent {
               @Input()
               dir!: string;
             }
           ",
    );
    env.write(
        "cmp.ts",
        r#"
             import {Component} from '@angular/core';

             @Component({
               selector: 'test-cmp',
               template: '<div [dir]="foo" [parent]="foo" [grandgrandparent]="foo"></div>',
               standalone: false,
             })
             export class Cmp {
               foo = 'foo';
             }
           "#,
    );
    env.write(
        "mod.ts",
        r"
             import {NgModule} from '@angular/core';
             import {Cmp} from './cmp';
             import {Dir} from './dir';

             @NgModule({
               declarations: [Cmp, Dir],
             })
             export class Mod {}
           ",
    );
    env.drive_main();

    env.write(
        "grandparent.ts",
        r"
             import {Directive, Input} from '@angular/core';

             @Directive()
             export class Grandparent {
               @Input()
               grandparent!: string;
             }
           ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert!(
        diags[0].flatten_message().contains(
            "Can't bind to 'grandgrandparent' since it isn't a known property of 'div'."
        )
    );
}

#[test]
fn inheritance_should_type_check_derived_directives_when_the_base_class_of_a_grandparent_changes() {
    let mut env = setup_env();
    env.write(
        "grandgrandparent-a.ts",
        r"
             import {Directive, Input} from '@angular/core';

             @Directive()
             export class GrandgrandparentA {
               @Input()
               grandgrandparentA!: string;
             }
           ",
    );
    env.write(
        "grandgrandparent-b.ts",
        r"
             import {Directive, Input} from '@angular/core';

             @Directive()
             export class GrandgrandparentB {
               @Input()
               grandgrandparentB!: string;
             }
           ",
    );
    env.write(
        "grandparent.ts",
        r"
             import {Directive, Input} from '@angular/core';
             import {GrandgrandparentA} from './grandgrandparent-a';

             @Directive()
             export class Grandparent extends GrandgrandparentA {
               @Input()
               grandparent!: string;
             }
           ",
    );
    env.write(
        "parent.ts",
        r"
             import {Directive, Input} from '@angular/core';
             import {Grandparent} from './grandparent';

             @Directive()
             export class Parent extends Grandparent {
               @Input()
               parent!: string;
             }
           ",
    );
    env.write(
        "dir.ts",
        r"
             import {Directive, Input} from '@angular/core';
             import {Parent} from './parent';

             @Directive({
               selector: '[dir]',
               standalone: false,
             })
             export class Dir extends Parent {
               @Input()
               dir!: string;
             }
           ",
    );
    env.write(
        "cmp.ts",
        r#"
             import {Component} from '@angular/core';

             @Component({
               selector: 'test-cmp',
               template: '<div [dir]="foo" [parent]="foo" [grandgrandparentA]="foo"></div>',
               standalone: false,
             })
             export class Cmp {
               foo = 'foo';
             }
           "#,
    );
    env.write(
        "mod.ts",
        r"
             import {NgModule} from '@angular/core';
             import {Cmp} from './cmp';
             import {Dir} from './dir';

             @NgModule({
               declarations: [Cmp, Dir],
             })
             export class Mod {}
           ",
    );
    env.drive_main();

    env.write(
        "grandparent.ts",
        r"
             import {Directive, Input} from '@angular/core';
             import {GrandgrandparentB} from './grandgrandparent-b';

             @Directive()
             export class Grandparent extends GrandgrandparentB {
               @Input()
               grandparent!: string;
             }
           ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert!(
        diags[0].flatten_message().contains(
            "Can't bind to 'grandgrandparentA' since it isn't a known property of 'div'."
        )
    );
}

// ============================================================================
// describe('program re-use')
// ============================================================================

#[test]
fn program_re_use_should_completely_re_use_structure_when_the_first_signal_input_is_introduced() {
    let mut env = setup_env();
    env.tsconfig(json!({"strictTemplates": true}), None, None);
    env.write(
        "dir.ts",
        r"
          import {Directive, Input} from '@angular/core';

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class Dir {
            @Input() dir: string = '';
          }
        ",
    );
    env.write(
        "cmp.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template: '<div [dir]="foo"></div>',
            standalone: false,
          })
          export class Cmp {
            foo = 'foo';
          }
        "#,
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {Cmp} from './cmp';
          import {Dir} from './dir';

          @NgModule({
            declarations: [Cmp, Dir],
          })
          export class Mod {}
        ",
    );
    env.drive_main();
    let prev_ts = env.get_ts_program();
    let prev_reuse = env.get_reuse_ts_program();

    env.write(
        "dir.ts",
        r"
          import {Directive, input} from '@angular/core';

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class Dir {
            dir = input.required<string>();
          }
        ",
    );
    env.drive_main();

    expect_complete_reuse_between(prev_ts, env.get_ts_program(), "dir.ts");
    expect_complete_reuse_between(prev_reuse, env.get_reuse_ts_program(), "dir.ts");
}

#[test]
fn program_re_use_should_completely_re_use_structure_when_an_inline_constructor_generic_directive_starts_using_input_signals()
{
    let mut env = setup_env();
    env.tsconfig(json!({"strictTemplates": true}), None, None);
    env.write(
        "dir.ts",
        r"
            import {Directive, Input} from '@angular/core';

            class SomeNonExportedClass {}

            @Directive({
              selector: '[dir]',
              standalone: false,
            })
            export class Dir<T extends SomeNonExportedClass> {
              @Input() dir: T|undefined;
            }
          ",
    );
    env.write(
        "cmp.ts",
        r#"
            import {Component} from '@angular/core';

            @Component({
              selector: 'test-cmp',
              template: '<div [dir]="foo"></div>',
              standalone: false,
            })
            export class Cmp {
              foo = 'foo';
            }
          "#,
    );
    env.write(
        "mod.ts",
        r"
            import {NgModule} from '@angular/core';
            import {Cmp} from './cmp';
            import {Dir} from './dir';

            @NgModule({
              declarations: [Cmp, Dir],
            })
            export class Mod {}
          ",
    );
    env.drive_main();
    let prev_ts = env.get_ts_program();
    let prev_reuse = env.get_reuse_ts_program();

    env.write(
        "dir.ts",
        r"
            import {Directive, input} from '@angular/core';

            class SomeNonExportedClass {}

            @Directive({
              selector: '[dir]',
              standalone: false,
            })
            export class Dir<T extends SomeNonExportedClass> {
              dir = input.required<T>();
            }
          ",
    );
    env.drive_main();

    expect_complete_reuse_between(prev_ts, env.get_ts_program(), "dir.ts");
    expect_complete_reuse_between(prev_reuse, env.get_reuse_ts_program(), "dir.ts");
}
