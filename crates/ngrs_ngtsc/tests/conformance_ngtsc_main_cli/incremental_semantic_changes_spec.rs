//! 1:1 Conformance tests for `@angular/compiler-cli/test/ngtsc/incremental_semantic_changes_spec.ts`.

use std::collections::BTreeSet;

use pretty_assertions::assert_eq;
use serde_json::json;

use crate::env::NgtscTestEnvironment;

fn setup_env() -> NgtscTestEnvironment {
    let mut env = NgtscTestEnvironment::setup();
    env.enable_multiple_compilations();
    env.tsconfig(json!({"strictTemplates": false}), None, None);
    env
}

fn expect_to_have_written(env: &mut NgtscTestEnvironment, files: &[&str]) {
    let set = env.get_files_written_since_last_flush();
    let mut expected_set = BTreeSet::new();
    for &file in files {
        expected_set.insert(file.to_owned());
        if let Some(stem) = file.strip_suffix(".js") {
            expected_set.insert(format!("{stem}.d.ts"));
        }
    }
    assert_eq!(set, expected_set);
    env.flush_written_file_tracking();
}

// ============================================================================
// describe('changes to public api')
// ============================================================================

#[test]
fn changes_to_public_api_should_not_recompile_dependent_components_when_public_api_is_unchanged() {
    let mut env = setup_env();
    env.write(
        "a/dep.ts",
        r"
          import {Component, Input, Output, EventEmitter} from '@angular/core';

          @Component({
            selector: 'a-dep',
            template: 'a-dep',
            standalone: false,
          })
          export class ADep {
            @Input()
            input!: string;

            @Output()
            output = new EventEmitter<string>();
          }
        ",
    );
    env.write(
        "a/cmp.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            selector: 'a-cmp',
            template: '<a-dep></a-dep>',
            standalone: false,
          })
          export class ACmp {}
        ",
    );
    env.write(
        "a/mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {ADep} from './dep';
          import {ACmp} from './cmp';

          @NgModule({
            declarations: [ADep, ACmp],
            exports: [ADep],
          })
          export class AMod {}
        ",
    );
    env.write(
        "b/cmp.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            selector: 'b-cmp',
            template: '<a-dep></a-dep>',
            standalone: false,
          })
          export class BCmp {}
        ",
    );
    env.write(
        "b/mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {BCmp} from './cmp';
          import {AMod} from '../a/mod';

          @NgModule({
            declarations: [BCmp],
            imports: [AMod],
          })
          export class BMod {}
        ",
    );

    env.drive_main();
    env.flush_written_file_tracking();

    env.write(
        "a/dep.ts",
        r"
          import {Component, Input, Output, EventEmitter} from '@angular/core';

          @Component({
            selector: 'a-dep',
            template: 'a-dep',
            standalone: false,
          })
          export class ADep {
            @Input()
            input!: string;

            @Output()
            output = new EventEmitter<number>();
          }
        ",
    );

    env.drive_main();
    expect_to_have_written(&mut env, &["/a/dep.js", "/a/mod.js"]);
}

#[test]
fn changes_to_public_api_should_not_recompile_components_that_do_not_use_a_changed_directive() {
    let mut env = setup_env();
    env.write(
        "a/dep.ts",
        r"
          import {Directive, Input, Output, EventEmitter} from '@angular/core';

          @Directive({
            selector: '[a-dep]',
            standalone: false,
          })
          export class ADep {
            @Input()
            input!: string;

            @Output()
            output = new EventEmitter<string>();
          }
        ",
    );
    env.write(
        "a/cmp.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            selector: 'a-cmp',
            template: 'Does not use a-dep.',
            standalone: false,
          })
          export class ACmp {}
        ",
    );
    env.write(
        "a/mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {ADep} from './dep';
          import {ACmp} from './cmp';

          @NgModule({
            declarations: [ADep, ACmp],
            exports: [ADep],
          })
          export class AMod {}
        ",
    );
    env.write(
        "b/cmp.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            selector: 'b-cmp',
            template: 'Does not use a-dep.',
            standalone: false,
          })
          export class BCmp {}
        ",
    );
    env.write(
        "b/mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {BCmp} from './cmp';
          import {AMod} from '../a/mod';

          @NgModule({
            declarations: [BCmp],
            imports: [AMod],
          })
          export class BMod {}
        ",
    );

    env.drive_main();
    env.flush_written_file_tracking();

    env.write(
        "a/dep.ts",
        r"
          import {Directive, Input, Output, EventEmitter} from '@angular/core';

          @Directive({
            selector: '[a-dep]',
            standalone: false,
          })
          export class ADep {
            @Input()
            input!: string;

            @Output('output-renamed')
            output = new EventEmitter<string>();
          }
        ",
    );

    env.drive_main();
    expect_to_have_written(&mut env, &["/a/dep.js", "/a/mod.js"]);
}

#[test]
fn changes_to_public_api_should_recompile_components_for_which_a_directive_usage_is_introduced() {
    let mut env = setup_env();
    env.write(
        "dep.ts",
        r"
          import {Directive} from '@angular/core';

          @Directive({
            selector: '[does-not-match]',
            standalone: false,
          })
          export class Dep {}
        ",
    );
    env.write(
        "cmp.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            selector: 'cmp',
            template: '<div dep></div>',
            standalone: false,
          })
          export class Cmp {}
        ",
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {Cmp} from './cmp';
          import {Dep} from './dep';

          @NgModule({
            declarations: [Cmp, Dep],
          })
          export class Mod {}
        ",
    );

    env.drive_main();
    env.flush_written_file_tracking();

    env.write(
        "dep.ts",
        r"
          import {Directive} from '@angular/core';

          @Directive({
            selector: '[dep]',
            standalone: false,
          })
          export class Dep {}
        ",
    );
    env.drive_main();

    expect_to_have_written(&mut env, &["/dep.js", "/mod.js", "/cmp.js"]);
}

#[test]
fn changes_to_public_api_should_recompile_components_for_which_a_directive_usage_is_removed() {
    let mut env = setup_env();
    env.write(
        "dep.ts",
        r"
          import {Directive} from '@angular/core';

          @Directive({
            selector: '[dep]',
            standalone: false,
          })
          export class Dep {}
        ",
    );
    env.write(
        "cmp.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            selector: 'cmp',
            template: '<div dep></div>',
            standalone: false,
          })
          export class Cmp {}
        ",
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {Cmp} from './cmp';
          import {Dep} from './dep';

          @NgModule({
            declarations: [Cmp, Dep],
          })
          export class Mod {}
        ",
    );

    env.drive_main();
    env.flush_written_file_tracking();

    env.write(
        "dep.ts",
        r"
          import {Directive} from '@angular/core';

          @Directive({
            selector: '[does-not-match]',
            standalone: false,
          })
          export class Dep {}
        ",
    );
    env.drive_main();

    expect_to_have_written(&mut env, &["/dep.js", "/mod.js", "/cmp.js"]);
}

#[test]
fn changes_to_public_api_should_recompile_dependent_components_when_an_input_is_added() {
    let mut env = setup_env();
    env.write(
        "dep.ts",
        r"
          import {Directive} from '@angular/core';

          @Directive({
            selector: '[dep]',
            standalone: false,
          })
          export class Dep {}
        ",
    );
    env.write(
        "cmp.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            selector: 'cmp',
            template: '<div dep></div>',
            standalone: false,
          })
          export class Cmp {}
        ",
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {Cmp} from './cmp';
          import {Dep} from './dep';

          @NgModule({
            declarations: [Cmp, Dep],
          })
          export class Mod {}
        ",
    );

    env.drive_main();
    env.flush_written_file_tracking();

    env.write(
        "dep.ts",
        r"
          import {Directive, Input} from '@angular/core';

          @Directive({
            selector: '[dep]',
            standalone: false,
          })
          export class Dep {
            @Input() input!: string;
          }
        ",
    );
    env.drive_main();

    expect_to_have_written(&mut env, &["/dep.js", "/mod.js", "/cmp.js"]);
}

#[test]
fn changes_to_public_api_should_recompile_dependent_components_when_an_input_is_renamed() {
    let mut env = setup_env();
    env.write(
        "dep.ts",
        r"
          import {Directive, Input} from '@angular/core';

          @Directive({
            selector: '[dep]',
            standalone: false,
          })
          export class Dep {
            @Input() input!: string;
          }
        ",
    );
    env.write(
        "cmp.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            selector: 'cmp',
            template: '<div dep></div>',
            standalone: false,
          })
          export class Cmp {}
        ",
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {Cmp} from './cmp';
          import {Dep} from './dep';

          @NgModule({
            declarations: [Cmp, Dep],
          })
          export class Mod {}
        ",
    );

    env.drive_main();
    env.flush_written_file_tracking();

    env.write(
        "dep.ts",
        r"
          import {Directive, Input} from '@angular/core';

          @Directive({
            selector: '[dep]',
            standalone: false,
          })
          export class Dep {
            @Input('renamed') input!: string;
          }
        ",
    );
    env.drive_main();

    expect_to_have_written(&mut env, &["/dep.js", "/mod.js", "/cmp.js"]);
}

#[test]
fn changes_to_public_api_should_recompile_dependent_components_when_an_input_is_removed() {
    let mut env = setup_env();
    env.write(
        "dep.ts",
        r"
          import {Directive, Input} from '@angular/core';

          @Directive({
            selector: '[dep]',
            standalone: false,
          })
          export class Dep {
            @Input() input!: string;
          }
        ",
    );
    env.write(
        "cmp.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            selector: 'cmp',
            template: '<div dep></div>',
            standalone: false,
          })
          export class Cmp {}
        ",
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {Cmp} from './cmp';
          import {Dep} from './dep';

          @NgModule({
            declarations: [Cmp, Dep],
          })
          export class Mod {}
        ",
    );

    env.drive_main();
    env.flush_written_file_tracking();

    env.write(
        "dep.ts",
        r"
          import {Directive} from '@angular/core';

          @Directive({
            selector: '[dep]',
            standalone: false,
          })
          export class Dep {}
        ",
    );
    env.drive_main();

    expect_to_have_written(&mut env, &["/dep.js", "/mod.js", "/cmp.js"]);
}

#[test]
fn changes_to_public_api_should_recompile_dependent_components_when_an_output_is_added() {
    let mut env = setup_env();
    env.write(
        "dep.ts",
        r"
          import {Directive} from '@angular/core';

          @Directive({
            selector: '[dep]',
            standalone: false,
          })
          export class Dep {}
        ",
    );
    env.write(
        "cmp.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            selector: 'cmp',
            template: '<div dep></div>',
            standalone: false,
          })
          export class Cmp {}
        ",
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {Cmp} from './cmp';
          import {Dep} from './dep';

          @NgModule({
            declarations: [Cmp, Dep],
          })
          export class Mod {}
        ",
    );

    env.drive_main();
    env.flush_written_file_tracking();

    env.write(
        "dep.ts",
        r"
          import {Directive, Output, EventEmitter} from '@angular/core';

          @Directive({
            selector: '[dep]',
            standalone: false,
          })
          export class Dep {
            @Output()
            output = new EventEmitter<string>();
          }
        ",
    );
    env.drive_main();

    expect_to_have_written(&mut env, &["/dep.js", "/mod.js", "/cmp.js"]);
}

#[test]
fn changes_to_public_api_should_recompile_dependent_components_when_an_output_is_renamed() {
    let mut env = setup_env();
    env.write(
        "dep.ts",
        r"
          import {Directive, Output, EventEmitter} from '@angular/core';

          @Directive({
            selector: '[dep]',
            standalone: false,
          })
          export class Dep {
            @Output() output = new EventEmitter<string>();
          }
        ",
    );
    env.write(
        "cmp.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            selector: 'cmp',
            template: '<div dep></div>',
            standalone: false,
          })
          export class Cmp {}
        ",
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {Cmp} from './cmp';
          import {Dep} from './dep';

          @NgModule({
            declarations: [Cmp, Dep],
          })
          export class Mod {}
        ",
    );

    env.drive_main();
    env.flush_written_file_tracking();

    env.write(
        "dep.ts",
        r"
          import {Directive, Output, EventEmitter} from '@angular/core';

          @Directive({
            selector: '[dep]',
            standalone: false,
          })
          export class Dep {
            @Output('renamed') output = new EventEmitter<string>();
          }
        ",
    );
    env.drive_main();

    expect_to_have_written(&mut env, &["/dep.js", "/mod.js", "/cmp.js"]);
}

#[test]
fn changes_to_public_api_should_recompile_dependent_components_when_an_output_is_removed() {
    let mut env = setup_env();
    env.write(
        "dep.ts",
        r"
          import {Directive, Output, EventEmitter} from '@angular/core';

          @Directive({
            selector: '[dep]',
            standalone: false,
          })
          export class Dep {
            @Output() output = new EventEmitter<string>();
          }
        ",
    );
    env.write(
        "cmp.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            selector: 'cmp',
            template: '<div dep></div>',
            standalone: false,
          })
          export class Cmp {}
        ",
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {Cmp} from './cmp';
          import {Dep} from './dep';

          @NgModule({
            declarations: [Cmp, Dep],
          })
          export class Mod {}
        ",
    );

    env.drive_main();
    env.flush_written_file_tracking();

    env.write(
        "dep.ts",
        r"
          import {Directive} from '@angular/core';

          @Directive({
            selector: '[dep]',
            standalone: false,
          })
          export class Dep {}
        ",
    );
    env.drive_main();

    expect_to_have_written(&mut env, &["/dep.js", "/mod.js", "/cmp.js"]);
}

#[test]
fn changes_to_public_api_should_recompile_dependent_components_when_export_as_clause_changes() {
    let mut env = setup_env();
    env.write(
        "dep.ts",
        r"
          import {Directive} from '@angular/core';

          @Directive({
            selector: '[dep]',
            exportAs: 'depExport1',
            standalone: false,
          })
          export class Dep {}
        ",
    );
    env.write(
        "cmp.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            selector: 'cmp',
            template: '<div dep></div>',
            standalone: false,
          })
          export class Cmp {}
        ",
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {Cmp} from './cmp';
          import {Dep} from './dep';

          @NgModule({
            declarations: [Cmp, Dep],
          })
          export class Mod {}
        ",
    );

    env.drive_main();
    env.flush_written_file_tracking();

    env.write(
        "dep.ts",
        r"
          import {Directive} from '@angular/core';

          @Directive({
            selector: '[dep]',
            exportAs: 'depExport2',
            standalone: false,
          })
          export class Dep {}
        ",
    );
    env.drive_main();

    expect_to_have_written(&mut env, &["/dep.js", "/mod.js", "/cmp.js"]);
}

#[test]
fn changes_to_public_api_should_recompile_components_when_a_pipe_is_newly_matched_because_it_was_renamed()
{
    let mut env = setup_env();
    env.write(
        "pipes.ts",
        r"
          import {Pipe} from '@angular/core';

          @Pipe({
            name: 'pipeA',
            standalone: false,
          })
          export class PipeA {
            transform(value: any): any { return value; }
          }

          @Pipe({
            name: 'pipeB',
            standalone: false,
          })
          export class PipeB {
            transform(value: any): any { return value; }
          }
        ",
    );
    env.write(
        "cmp.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            selector: 'cmp',
            template: '{{ value | pipeA }} {{ value | pipeB }}',
            standalone: false,
          })
          export class Cmp {
            value!: string;
          }
        ",
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {PipeA, PipeB} from './pipes';
          import {Cmp} from './cmp';

          @NgModule({
            declarations: [Cmp, PipeA, PipeB],
          })
          export class Mod {}
        ",
    );

    env.drive_main();
    env.flush_written_file_tracking();

    env.write(
        "pipes.ts",
        r"
          import {Pipe} from '@angular/core';

          @Pipe({
            name: 'pipeB',
            standalone: false,
          })
          export class PipeA {
            transform(value: any): any { return value; }
          }

          @Pipe({
            name: 'pipeA',
            standalone: false,
          })
          export class PipeB {
            transform(value: any): any { return value; }
          }
        ",
    );

    env.drive_main();
    expect_to_have_written(&mut env, &["/pipes.js", "/mod.js", "/cmp.js"]);
}

#[test]
fn changes_to_public_api_should_recompile_dependent_components_when_an_input_becomes_required() {
    let mut env = setup_env();
    env.write(
        "dep.ts",
        r"
          import {Directive, Input} from '@angular/core';

          @Directive({
            selector: '[dep]',
            standalone: false,
          })
          export class Dep {
            @Input() input!: string;
          }
        ",
    );
    env.write(
        "cmp.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'cmp',
            template: '<div dep input="hello"></div>',
            standalone: false,
          })
          export class Cmp {}
        "#,
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {Cmp} from './cmp';
          import {Dep} from './dep';

          @NgModule({
            declarations: [Cmp, Dep],
          })
          export class Mod {}
        ",
    );

    env.drive_main();
    env.flush_written_file_tracking();

    env.write(
        "dep.ts",
        r"
          import {Directive, Input} from '@angular/core';

          @Directive({
            selector: '[dep]',
            standalone: false,
          })
          export class Dep {
            @Input({required: true}) input!: string;
          }
        ",
    );
    env.drive_main();

    expect_to_have_written(&mut env, &["/dep.js", "/dep.d.ts", "/mod.js", "/mod.d.ts"]);
}

// ============================================================================
// describe('external declarations')
// ============================================================================

#[test]
fn external_declarations_should_not_recompile_components_that_use_external_declarations_that_are_not_changed()
{
    let mut env = setup_env();
    env.write(
        "node_modules/external/index.d.ts",
        r#"
             import * as ng from '@angular/core';

             export declare class ExternalDir {
               static ɵdir: ng.ɵɵDirectiveDefWithMeta<ExternalDir, "[external]", never, {}, {}, never>;
             }

             export declare class ExternalMod {
               static ɵmod: ng.ɵɵNgModuleDefWithMeta<ExternalMod, [typeof ExternalDir], never, [typeof ExternalDir]>;
             }
           "#,
    );
    env.write(
        "cmp-a.ts",
        r"
             import {Component} from '@angular/core';

             @Component({
               template: '<div external></div>',
               standalone: false,
             })
             export class MyCmpA {}
           ",
    );
    env.write(
        "cmp-b.ts",
        r"
             import {Component} from '@angular/core';

             @Component({
               template: '<div external></div>',
               standalone: false,
             })
             export class MyCmpB {}
           ",
    );
    env.write(
        "mod.ts",
        r"
             import {NgModule} from '@angular/core';
             import {ExternalMod} from 'external';
             import {MyCmpA} from './cmp-a';
             import {MyCmpB} from './cmp-b';

             @NgModule({
               declarations: [MyCmpA, MyCmpB],
               imports: [ExternalMod],
             })
             export class MyMod {}
           ",
    );
    env.drive_main();
    env.flush_written_file_tracking();

    env.invalidate_cached_file("cmp-a.ts");

    env.drive_main();
    expect_to_have_written(&mut env, &["/mod.js", "/cmp-a.js"]);
}

#[test]
fn external_declarations_should_recompile_components_once_an_external_declaration_is_changed() {
    let mut env = setup_env();
    env.write(
        "node_modules/external/index.d.ts",
        r#"
          import * as ng from '@angular/core';

          export declare class ExternalDir {
            static ɵdir: ng.ɵɵDirectiveDefWithMeta<ExternalDir, "[external]", never, {}, {}, never>;
          }

          export declare class ExternalMod {
            static ɵmod: ng.ɵɵNgModuleDefWithMeta<ExternalMod, [typeof ExternalDir], never, [typeof ExternalDir]>;
          }
        "#,
    );
    env.write(
        "cmp-a.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: '<div external></div>',
            standalone: false,
          })
          export class MyCmpA {}
        ",
    );
    env.write(
        "cmp-b.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            template: '<div external></div>',
            standalone: false,
          })
          export class MyCmpB {}
        ",
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {ExternalMod} from 'external';
          import {MyCmpA} from './cmp-a';
          import {MyCmpB} from './cmp-b';

          @NgModule({
            declarations: [MyCmpA, MyCmpB],
            imports: [ExternalMod],
          })
          export class MyMod {}
        ",
    );
    env.drive_main();
    env.flush_written_file_tracking();

    env.invalidate_cached_file("node_modules/external/index.d.ts");
    env.drive_main();

    expect_to_have_written(&mut env, &["/mod.js", "/cmp-a.js", "/cmp-b.js"]);
}

// ============================================================================
// describe('symbol identity')
// ============================================================================

#[test]
fn symbol_identity_should_recompile_components_when_their_declaration_name_changes() {
    let mut env = setup_env();
    env.write(
        "cmp.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            selector: 'cmp',
            template: '<dep></dep>',
            standalone: false,
          })
          export class Cmp {}
        ",
    );
    env.write(
        "dep.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            selector: 'dep',
            template: 'Dep',
            standalone: false,
          })
          export class Dep {}
        ",
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {Cmp} from './cmp';
          import {Dep} from './dep';

          @NgModule({
            declarations: [Cmp, Dep]
          })
          export class Mod {}
        ",
    );

    env.drive_main();

    env.write(
        "dep.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            selector: 'dep',
            template: 'Dep',
            standalone: false,
          })
          export class ChangedDep {}
        ",
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';

          import {Cmp} from './cmp';
          import {ChangedDep} from './dep';

          @NgModule({
            declarations: [Cmp, ChangedDep]
          })
          export class Mod {}
        ",
    );

    env.flush_written_file_tracking();
    env.drive_main();

    expect_to_have_written(&mut env, &["/dep.js", "/mod.js", "/cmp.js"]);
}

#[test]
fn symbol_identity_should_not_recompile_components_that_use_a_local_directive() {
    let mut env = setup_env();
    env.write(
        "cmp.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            selector: 'dep',
            template: 'Dep',
            standalone: false,
          })
          export class Dep {}

          @Component({
            selector: 'cmp',
            template: '<dep></dep>',
            standalone: false,
          })
          export class Cmp {}
        ",
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {Cmp, Dep} from './cmp';

          @NgModule({
            declarations: [Cmp, Dep]
          })
          export class Mod {}
        ",
    );

    env.drive_main();

    env.invalidate_cached_file("mod.ts");

    env.flush_written_file_tracking();
    env.drive_main();

    expect_to_have_written(&mut env, &["/mod.js"]);
}

#[test]
fn symbol_identity_should_recompile_components_when_the_name_by_which_they_are_exported_changes() {
    let mut env = setup_env();
    env.write(
        "cmp.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            selector: 'cmp',
            template: '<dep></dep>',
            standalone: false,
          })
          export class Cmp {}
        ",
    );
    env.write(
        "dep.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            selector: 'dep',
            template: 'Dep',
            standalone: false,
          })
          export class Dep {}
        ",
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {Cmp} from './cmp';
          import {Dep} from './dep';

          @NgModule({
            declarations: [Cmp, Dep]
          })
          export class Mod {}
        ",
    );

    env.drive_main();

    env.write(
        "dep.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            selector: 'dep',
            template: 'Dep',
            standalone: false,
          })
          class Dep {}
          export {Dep as ChangedDep};
        ",
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';

          import {Cmp} from './cmp';
          import {ChangedDep} from './dep';

          @NgModule({
            declarations: [Cmp, ChangedDep]
          })
          export class Mod {}
        ",
    );

    env.flush_written_file_tracking();
    env.drive_main();

    expect_to_have_written(&mut env, &["/dep.js", "/mod.js", "/cmp.js"]);
}

#[test]
fn symbol_identity_should_recompile_components_when_a_re_export_is_renamed() {
    let mut env = setup_env();
    env.write(
        "cmp-user.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            selector: 'cmp-user',
            template: '<cmp-dep></cmp-dep>',
            standalone: false,
          })
          export class CmpUser {}
        ",
    );
    env.write(
        "cmp-dep.ts",
        r"
          import {Component} from '@angular/core';

          export {CmpDep as CmpDepExport};

          @Component({
            selector: 'cmp-dep',
            template: 'Dep',
            standalone: false,
          })
          class CmpDep {}
        ",
    );
    env.write(
        "module.ts",
        r"
          import {NgModule} from '@angular/core';
          import {CmpUser} from './cmp-user';
          import {CmpDepExport} from './cmp-dep';

          @NgModule({
            declarations: [CmpUser, CmpDepExport]
          })
          export class Module {}
        ",
    );

    env.drive_main();

    let user_cmp_js = env.get_contents("cmp-user.js");
    assert!(user_cmp_js.contains("CmpDepExport"), "got: {user_cmp_js}");

    env.write(
        "cmp-dep.ts",
        r"
          import {Component} from '@angular/core';

          export {CmpDep as CmpDepExport2};

          @Component({
            selector: 'cmp-dep',
            template: 'Dep',
            standalone: false,
          })
          class CmpDep {}
        ",
    );
    env.write(
        "module.ts",
        r"
          import {NgModule} from '@angular/core';
          import {CmpUser} from './cmp-user';
          import {CmpDepExport2} from './cmp-dep';

          @NgModule({
            declarations: [CmpUser, CmpDepExport2]
          })
          export class Module {}
        ",
    );

    env.flush_written_file_tracking();
    env.drive_main();

    expect_to_have_written(&mut env, &["/cmp-dep.js", "/module.js", "/cmp-user.js"]);

    let user_cmp2_js = env.get_contents("cmp-user.js");
    assert!(user_cmp2_js.contains("CmpDepExport2"), "got: {user_cmp2_js}");
}

#[test]
fn symbol_identity_should_not_recompile_components_when_a_directive_is_changed_into_a_component() {
    let mut env = setup_env();
    env.write(
        "cmp-user.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            selector: 'cmp-user',
            template: '<div dep></div>',
            standalone: false,
          })
          export class CmpUser {}
        ",
    );
    env.write(
        "dep.ts",
        r"
          import {Directive} from '@angular/core';

          @Directive({
            selector: '[dep]',
            standalone: false,
          })
          export class Dep {}
        ",
    );
    env.write(
        "module.ts",
        r"
          import {NgModule} from '@angular/core';
          import {CmpUser} from './cmp-user';
          import {Dep} from './dep';

          @NgModule({
            declarations: [CmpUser, Dep]
          })
          export class Module {}
        ",
    );

    env.drive_main();
    env.write(
        "dep.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            selector: '[dep]',
            template: 'Dep',
            standalone: false,
          })
          export class Dep {}
        ",
    );

    env.flush_written_file_tracking();
    env.drive_main();

    expect_to_have_written(&mut env, &["/dep.js", "/module.js"]);
}

#[test]
fn symbol_identity_should_recompile_components_when_a_directive_and_pipe_are_swapped() {
    let mut env = setup_env();
    env.write(
        "cmp-user.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            selector: 'cmp-user',
            template: '<dep>{{1 | dep}}</dep>',
            standalone: false,
          })
          export class CmpUser {}
        ",
    );
    env.write(
        "dep.ts",
        r"
          import {Directive, Pipe} from '@angular/core';

          @Directive({
            selector: 'dep',
            standalone: false,
          })
          export class DepA {}

          @Pipe({
            name: 'dep',
            standalone: false,
          })
          export class DepB {
            transform() {}
          }
        ",
    );
    env.write(
        "module.ts",
        r"
          import {NgModule} from '@angular/core';
          import {CmpUser} from './cmp-user';
          import {DepA, DepB} from './dep';

          @NgModule({
            declarations: [CmpUser, DepA, DepB],
          })
          export class Module {}
        ",
    );

    env.drive_main();

    env.write(
        "dep.ts",
        r"
          import {Directive, Pipe} from '@angular/core';

          @Pipe({
            name: 'dep',
            standalone: false,
          })
          export class DepA {
            transform() {}
          }

          @Directive({
            selector: 'dep',
            standalone: false,
          })
          export class DepB {}
        ",
    );

    env.flush_written_file_tracking();
    env.drive_main();

    expect_to_have_written(&mut env, &["/dep.js", "/module.js", "/cmp-user.js"]);
}

#[test]
fn symbol_identity_should_not_recompile_components_when_a_component_is_changed_into_a_directive() {
    let mut env = setup_env();
    env.write(
        "cmp-user.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            selector: 'cmp-user',
            template: '<div dep></div>',
            standalone: false,
          })
          export class CmpUser {}
        ",
    );
    env.write(
        "dep.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            selector: '[dep]',
            template: 'Dep',
            standalone: false,
          })
          export class Dep {}
        ",
    );
    env.write(
        "module.ts",
        r"
          import {NgModule} from '@angular/core';
          import {CmpUser} from './cmp-user';
          import {Dep} from './dep';

          @NgModule({
            declarations: [CmpUser, Dep]
          })
          export class Module {}
        ",
    );

    env.drive_main();

    env.write(
        "dep.ts",
        r"
          import {Directive} from '@angular/core';

          @Directive({
            selector: '[dep]',
            standalone: false,
          })
          export class Dep {}
        ",
    );

    env.flush_written_file_tracking();
    env.drive_main();

    expect_to_have_written(&mut env, &["/dep.js", "/module.js"]);
}

// ============================================================================
// describe('remote scoping')
// ============================================================================

#[test]
fn remote_scoping_should_not_recompile_an_ng_module_nor_component_when_remote_scoping_is_unaffected()
{
    let mut env = setup_env();
    env.write("cmp-a-template.html", "<cmp-b><cmp-b>");
    env.write(
        "cmp-a.ts",
        r"
             import {Component} from '@angular/core';

             @Component({
               selector: 'cmp-a',
               templateUrl: './cmp-a-template.html',
               standalone: false,
             })
             export class MyCmpA {}
           ",
    );
    env.write("cmp-b-template.html", "<cmp-a><cmp-a>");
    env.write(
        "cmp-b.ts",
        r"
             import {Component} from '@angular/core';

             @Component({
               selector: 'cmp-b',
               templateUrl: './cmp-b-template.html',
               standalone: false,
             })
             export class MyCmpB {}
           ",
    );
    env.write(
        "mod.ts",
        r"
             import {NgModule} from '@angular/core';
             import {MyCmpA} from './cmp-a';
             import {MyCmpB} from './cmp-b';

             @NgModule({
               declarations: [MyCmpA, MyCmpB],
             })
             export class MyMod {}
           ",
    );
    env.drive_main();
    env.flush_written_file_tracking();

    env.write("cmp-b-template.html", "<cmp-a>Update</cmp-a>");
    env.drive_main();
    expect_to_have_written(&mut env, &["/cmp-b.js"]);
}

#[test]
fn remote_scoping_should_recompile_an_ng_module_and_component_when_an_import_cycle_is_introduced() {
    let mut env = setup_env();
    env.write("cmp-a-template.html", "");
    env.write(
        "cmp-a.ts",
        r"
             import {Component} from '@angular/core';

             @Component({
               selector: 'cmp-a',
               templateUrl: './cmp-a-template.html',
               standalone: false,
             })
             export class MyCmpA {}
           ",
    );
    env.write("cmp-b-template.html", "<cmp-a><cmp-a>");
    env.write(
        "cmp-b.ts",
        r"
             import {Component} from '@angular/core';

             @Component({
               selector: 'cmp-b',
               templateUrl: './cmp-b-template.html',
               standalone: false,
             })
             export class MyCmpB {}
           ",
    );
    env.write(
        "mod.ts",
        r"
             import {NgModule} from '@angular/core';
             import {MyCmpA} from './cmp-a';
             import {MyCmpB} from './cmp-b';

             @NgModule({
               declarations: [MyCmpA, MyCmpB],
             })
             export class MyMod {}
           ",
    );
    env.drive_main();
    env.flush_written_file_tracking();

    env.write("cmp-a-template.html", "<cmp-b><cmp-b>");
    env.drive_main();
    expect_to_have_written(&mut env, &["/mod.js", "/cmp-a.js", "/cmp-b.js"]);

    let module_js = env.get_contents("mod.js");
    assert!(!module_js.contains("setComponentScope(MyCmpA,"), "got: {module_js}");
    assert!(module_js.contains("setComponentScope(MyCmpB,"), "got: {module_js}");
}

#[test]
fn remote_scoping_should_recompile_an_ng_module_and_component_when_an_import_cycle_is_removed() {
    let mut env = setup_env();
    env.write("cmp-a-template.html", "<cmp-b><cmp-b>");
    env.write(
        "cmp-a.ts",
        r"
             import {Component} from '@angular/core';

             @Component({
               selector: 'cmp-a',
               templateUrl: './cmp-a-template.html',
               standalone: false,
             })
             export class MyCmpA {}
           ",
    );
    env.write("cmp-b-template.html", "<cmp-a><cmp-a>");
    env.write(
        "cmp-b.ts",
        r"
             import {Component} from '@angular/core';

             @Component({
               selector: 'cmp-b',
               templateUrl: './cmp-b-template.html',
               standalone: false,
             })
             export class MyCmpB {}
           ",
    );
    env.write(
        "mod.ts",
        r"
             import {NgModule} from '@angular/core';
             import {MyCmpA} from './cmp-a';
             import {MyCmpB} from './cmp-b';

             @NgModule({
               declarations: [MyCmpA, MyCmpB],
             })
             export class MyMod {}
           ",
    );
    env.drive_main();

    let module_js = env.get_contents("mod.js");
    assert!(!module_js.contains("setComponentScope(MyCmpA,"), "got: {module_js}");
    assert!(module_js.contains("setComponentScope(MyCmpB,"), "got: {module_js}");

    env.flush_written_file_tracking();
    env.write("cmp-a-template.html", "");

    env.drive_main();
    expect_to_have_written(&mut env, &["/mod.js", "/cmp-a.js", "/cmp-b.js"]);
}

#[test]
fn remote_scoping_should_recompile_an_ng_module_when_a_remotely_scoped_components_scope_is_changed()
{
    let mut env = setup_env();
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
    env.write("cmp-a-template.html", "<cmp-b><cmp-b>");
    env.write(
        "cmp-a.ts",
        r"
               import {Component} from '@angular/core';

               @Component({
                 selector: 'cmp-a',
                 templateUrl: './cmp-a-template.html',
                 standalone: false,
               })
               export class MyCmpA {}
             ",
    );
    env.write("cmp-b-template.html", "<cmp-a><cmp-a>");
    env.write(
        "cmp-b.ts",
        r"
               import {Component} from '@angular/core';

               @Component({
                 selector: 'cmp-b',
                 templateUrl: './cmp-b-template.html',
                 standalone: false,
               })
               export class MyCmpB {}
             ",
    );
    env.write(
        "mod.ts",
        r"
               import {NgModule} from '@angular/core';
               import {MyCmpA} from './cmp-a';
               import {MyCmpB} from './cmp-b';
               import {Dir} from './dir';

               @NgModule({
                 declarations: [MyCmpA, MyCmpB, Dir],
               })
               export class MyMod {}
             ",
    );
    env.drive_main();
    env.flush_written_file_tracking();

    let module_js = env.get_contents("mod.js");
    assert!(!module_js.contains("setComponentScope(MyCmpA,"), "got: {module_js}");
    assert!(module_js.contains("setComponentScope(MyCmpB,"), "got: {module_js}");

    env.write("cmp-b-template.html", "<cmp-a dir>Update</cmp-a>");

    env.drive_main();
    expect_to_have_written(&mut env, &["/cmp-b.js", "/mod.js"]);
}

#[test]
fn remote_scoping_should_recompile_an_ng_module_when_its_set_of_remotely_scoped_components_changes()
{
    let mut env = setup_env();
    env.write("cmp-a-template.html", "<cmp-b><cmp-b> <cmp-c></cmp-c>");
    env.write(
        "cmp-a.ts",
        r"
           import {Component} from '@angular/core';

           @Component({
             selector: 'cmp-a',
             templateUrl: './cmp-a-template.html',
             standalone: false,
           })
           export class MyCmpA {}
         ",
    );
    env.write("cmp-b-template.html", "<cmp-a><cmp-a>");
    env.write(
        "cmp-b.ts",
        r"
           import {Component} from '@angular/core';

           @Component({
             selector: 'cmp-b',
             templateUrl: './cmp-b-template.html',
             standalone: false,
           })
           export class MyCmpB {}
         ",
    );
    env.write("cmp-c-template.html", "");
    env.write(
        "cmp-c.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          selector: 'cmp-c',
          templateUrl: './cmp-c-template.html',
          standalone: false,
        })
        export class MyCmpC {}
      ",
    );
    env.write(
        "mod.ts",
        r"
           import {NgModule} from '@angular/core';
           import {MyCmpA} from './cmp-a';
           import {MyCmpB} from './cmp-b';
           import {MyCmpC} from './cmp-c';

           @NgModule({
             declarations: [MyCmpA, MyCmpB, MyCmpC],
           })
           export class MyMod {}
         ",
    );
    env.drive_main();
    env.flush_written_file_tracking();

    let module_js_before = env.get_contents("mod.js");
    assert!(!module_js_before.contains("setComponentScope(MyCmpA,"));
    assert!(module_js_before.contains("setComponentScope(MyCmpB,"));
    assert!(!module_js_before.contains("setComponentScope(MyCmpC,"));

    env.write("cmp-c-template.html", "<cmp-a>Update</cmp-a>");
    env.drive_main();

    let module_js_after = env.get_contents("mod.js");
    assert!(!module_js_after.contains("setComponentScope(MyCmpA,"));
    assert!(module_js_after.contains("setComponentScope(MyCmpB,"));
    assert!(module_js_after.contains("setComponentScope(MyCmpC,"));

    expect_to_have_written(&mut env, &["/cmp-c.js", "/mod.js"]);
}

// ============================================================================
// describe('NgModule declarations') & describe('error recovery')
// ============================================================================

#[test]
fn ng_module_declarations_should_recompile_components_when_a_matching_directive_is_added_in_the_direct_scope()
{
    let mut env = setup_env();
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
    env.write(
        "cmp.ts",
        r"
             import {Component} from '@angular/core';

             @Component({
               selector: 'test-cmp',
               template: '<div dir></div>',
               standalone: false,
             })
             export class Cmp {}
           ",
    );
    env.write(
        "mod.ts",
        r"
             import {NgModule} from '@angular/core';
             import {Cmp} from './cmp';

             @NgModule({
               declarations: [Cmp],
             })
             export class Mod {}
           ",
    );

    env.drive_main();
    env.flush_written_file_tracking();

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
    expect_to_have_written(&mut env, &["/mod.js", "/cmp.js"]);
}

#[test]
fn ng_module_declarations_should_recompile_components_when_a_matching_directive_is_removed_from_the_direct_scope()
{
    let mut env = setup_env();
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
    env.write(
        "cmp.ts",
        r"
            import {Component} from '@angular/core';

            @Component({
              selector: 'test-cmp',
              template: '<div dir></div>',
              standalone: false,
            })
            export class Cmp {}
          ",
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
    env.flush_written_file_tracking();

    env.write(
        "mod.ts",
        r"
            import {NgModule} from '@angular/core';
            import {Cmp} from './cmp';

            @NgModule({
              declarations: [Cmp],
            })
            export class Mod {}
          ",
    );

    env.drive_main();
    expect_to_have_written(&mut env, &["/mod.js", "/cmp.js"]);
}

#[test]
fn ng_module_declarations_should_recompile_components_when_a_matching_directive_is_added_in_the_transitive_scope()
{
    let mut env = setup_env();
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
    env.write(
        "cmp.ts",
        r"
            import {Component} from '@angular/core';

            @Component({
              selector: 'test-cmp',
              template: '<div dir></div>',
              standalone: false,
            })
            export class Cmp {}
          ",
    );
    env.write(
        "deep.ts",
        r"
            import {NgModule} from '@angular/core';

            @NgModule({
              declarations: [],
              exports: [],
            })
            export class Deep {}
          ",
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {Cmp} from './cmp';
          import {Deep} from './deep';

          @NgModule({
            declarations: [Cmp],
            imports: [Deep],
          })
          export class Mod {}
        ",
    );

    env.drive_main();
    env.flush_written_file_tracking();

    env.write(
        "deep.ts",
        r"
            import {NgModule} from '@angular/core';
            import {Dir} from './dir';

            @NgModule({
              declarations: [Dir],
              exports: [Dir],
            })
            export class Deep {}
          ",
    );

    env.drive_main();
    expect_to_have_written(&mut env, &["/deep.js", "/mod.js", "/cmp.js"]);
}

#[test]
fn ng_module_declarations_should_recompile_components_when_a_matching_directive_is_removed_from_the_transitive_scope()
{
    let mut env = setup_env();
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
    env.write(
        "cmp.ts",
        r"
            import {Component} from '@angular/core';

            @Component({
              selector: 'test-cmp',
              template: '<div dir></div>',
              standalone: false,
            })
            export class Cmp {}
          ",
    );
    env.write(
        "deep.ts",
        r"
            import {NgModule} from '@angular/core';
            import {Dir} from './dir';

            @NgModule({
              declarations: [Dir],
              exports: [Dir],
            })
            export class Deep {}
          ",
    );
    env.write(
        "mod.ts",
        r"
            import {NgModule} from '@angular/core';
            import {Cmp} from './cmp';
            import {Deep} from './deep';

            @NgModule({
              declarations: [Cmp],
              imports: [Deep],
            })
            export class Mod {}
          ",
    );

    env.drive_main();
    env.flush_written_file_tracking();

    env.write(
        "deep.ts",
        r"
            import {NgModule} from '@angular/core';

            @NgModule({
              declarations: [],
              exports: [],
            })
            export class Deep {}
          ",
    );

    env.drive_main();
    expect_to_have_written(&mut env, &["/deep.js", "/mod.js", "/cmp.js"]);
}

#[test]
fn ng_module_declarations_should_not_recompile_components_when_a_non_matching_directive_is_added_in_scope()
{
    let mut env = setup_env();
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
    env.write(
        "cmp.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template: '<div></div>',
            standalone: false,
          })
          export class Cmp {}
        ",
    );
    env.write(
        "mod.ts",
        r"
          import {NgModule} from '@angular/core';
          import {Cmp} from './cmp';

          @NgModule({
            declarations: [Cmp],
          })
          export class Mod {}
        ",
    );

    env.drive_main();
    env.flush_written_file_tracking();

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
    expect_to_have_written(&mut env, &["/mod.js"]);
}

#[test]
fn error_recovery_should_recompile_a_component_when_a_matching_directive_is_added_that_first_contains_an_error()
{
    let mut env = setup_env();
    env.write(
        "cmp.ts",
        r"
            import {Component} from '@angular/core';

            @Component({
              selector: 'test-cmp',
              template: '<div dir></div>',
              standalone: false,
            })
            export class Cmp {}
          ",
    );
    env.write(
        "mod.ts",
        r"
            import {NgModule} from '@angular/core';
            import {Cmp} from './cmp';

            @NgModule({
              declarations: [Cmp],
            })
            export class Mod {}
          ",
    );

    env.drive_main();
    env.flush_written_file_tracking();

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

    assert!(!env.drive_diagnostics().is_empty());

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

    env.flush_written_file_tracking();
    env.drive_main();

    expect_to_have_written(&mut env, &["/mod.js", "/dir.js", "/cmp.js"]);
}

#[test]
fn should_correctly_emit_components_when_public_api_changes_during_a_broken_program() {
    let mut env = setup_env();
    env.write("other.ts", "export const FOO = true;\n");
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
          dirIn!: string;
        }
      ",
    );
    env.write(
        "cmp.ts",
        r"
        import {Component} from '@angular/core';
        import './other';

        @Component({
          selector: 'test-cmp',
          template: '<div dir></div>',
          standalone: false,
        })
        export class Cmp {}
      ",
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

    env.flush_written_file_tracking();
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
        dirIn_changed!: string;
      }
    ",
    );
    env.write("other.ts", "export const FOO = ;\n");
    assert!(!env.drive_diagnostics().is_empty());

    env.flush_written_file_tracking();
    env.write("other.ts", "export const FOO = false;\n");

    env.drive_main();
    expect_to_have_written(&mut env, &["/mod.js", "/dir.js", "/other.js", "/cmp.js"]);
}
