//! 1:1 Conformance tests for `@angular/compiler-cli/test/ngtsc/incremental_semantic_changes_spec.ts`
//! (Part 1: `changes to public api`, `external declarations`, and first 2 `symbol identity` cases).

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
