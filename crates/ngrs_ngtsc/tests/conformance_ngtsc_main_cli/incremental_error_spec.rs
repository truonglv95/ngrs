//! 1:1 Conformance tests for `@angular/compiler-cli/test/ngtsc/incremental_error_spec.ts` (all 10 `it` cases).

use std::collections::BTreeSet;

use pretty_assertions::assert_eq;

use crate::env::NgtscTestEnvironment;

fn setup_error_env() -> NgtscTestEnvironment {
    let mut env = NgtscTestEnvironment::setup();
    env.enable_multiple_compilations();
    env.tsconfig_default();
    env.write("unrelated.ts", "export class Unrelated {}");
    env
}

fn expect_to_have_written(env: &mut NgtscTestEnvironment, files: &[&str]) {
    let actual = env.get_files_written_since_last_flush();
    let mut expected = BTreeSet::new();
    for &file in files {
        expected.insert(file.to_owned());
        if let Some(stem) = file.strip_suffix(".js") {
            expected.insert(format!("{stem}.d.ts"));
        }
    }
    assert_eq!(actual, expected);
    env.flush_written_file_tracking();
}

fn write_two_component_system(env: &mut NgtscTestEnvironment) {
    env.write("a.html", "This is the template for CmpA");
    env.write(
        "a.ts",
        r"
    import {Component} from '@angular/core';

    @Component({
      selector: 'a-cmp',
      templateUrl: './a.html',
      standalone: false,
    })
    export class ACmp {}
  ",
    );
    env.write(
        "b.ts",
        r"
    import {Component} from '@angular/core';

    @Component({
      selector: 'b-cmp',
      template: '<a-cmp></a-cmp>',
      standalone: false,
    })
    export class BCmp {}
  ",
    );
    env.write(
        "module.ts",
        r"
    import {NgModule} from '@angular/core';
    import {ACmp} from './a';
    import {BCmp} from './b';

    @NgModule({
      declarations: [ACmp, BCmp],
    })
    export class Module {}
",
    );
}

fn write_random_file(env: &mut NgtscTestEnvironment, name: &str, error: bool) {
    let braces = if error { "" } else { "{}" };
    env.write(name, &format!("export class Other {braces}\n"));
}

#[test]
fn should_handle_an_error_in_an_unrelated_file() {
    let mut env = setup_error_env();
    env.write(
        "cmp.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test-cmp',
          template: '...',
          standalone: false,
        })
        export class TestCmp {}
      ",
    );
    env.write("other.ts", "export class Other {}");

    env.drive_main();
    env.flush_written_file_tracking();

    env.write("other.ts", "export class Other // missing braces\n");
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].file.unwrap().file_name(), "/other.ts");
    expect_to_have_written(&mut env, &[]);

    env.write("other.ts", "export class Other {}");
    env.drive_main();

    expect_to_have_written(&mut env, &["/other.js"]);
}

#[test]
fn should_emit_all_files_after_an_error_on_the_initial_build() {
    let mut env = setup_error_env();
    env.write(
        "cmp.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test-cmp',
          template: '...',
          standalone: false,
        })
        export class TestCmp {}
      ",
    );
    env.write("other.ts", "export class Other // missing braces\n");

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].file.unwrap().file_name(), "/other.ts");
    expect_to_have_written(&mut env, &[]);

    env.write("other.ts", "export class Other {}");
    env.drive_main();

    expect_to_have_written(&mut env, &["/cmp.js", "/other.js", "/unrelated.js"]);
}

#[test]
fn should_emit_files_introduced_at_the_same_time_as_an_unrelated_error() {
    let mut env = setup_error_env();
    env.write(
        "other.ts",
        r"
        import '@angular/core';
        export class Other {}
      ",
    );

    env.drive_main();
    env.flush_written_file_tracking();

    env.write(
        "cmp.ts",
        r"
        import {Component} from '@angular/core';

        @Component({selector: 'test-cmp', template: '...'})
        export class TestCmp {}
      ",
    );
    env.write("other.ts", "export class Other // missing braces\n");

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].file.unwrap().file_name(), "/other.ts");
    expect_to_have_written(&mut env, &[]);

    env.write("other.ts", "export class Other {}");
    env.drive_main();

    expect_to_have_written(&mut env, &["/cmp.js", "/other.js"]);
}

#[test]
fn should_emit_dependent_files_even_in_the_face_of_an_error() {
    let mut env = setup_error_env();
    env.write(
        "cmp.ts",
        r"
        import {Component} from '@angular/core';
        import {SELECTOR} from './selector';

        @Component({selector: SELECTOR, template: '...'})
        export class TestCmp {}
      ",
    );
    env.write("selector.ts", "export const SELECTOR = 'test-cmp';");
    env.write(
        "other.ts",
        r"
        import '@angular/core';
        export class Other {}
      ",
    );

    env.drive_main();
    env.flush_written_file_tracking();

    env.write(
        "cmp.ts",
        r"
        import {Component} from '@angular/core';

        @Component({selector: 'test-cmp', template: '...'})
        export class TestCmp {}
      ",
    );
    env.write("other.ts", "export class Other // missing braces\n");

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].file.unwrap().file_name(), "/other.ts");
    expect_to_have_written(&mut env, &[]);

    env.write("other.ts", "export class Other {}");
    env.drive_main();

    expect_to_have_written(&mut env, &["/cmp.js", "/other.js"]);
}

#[test]
fn should_recover_from_an_error_in_a_components_metadata() {
    let mut env = setup_error_env();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        @Component({selector: 'test-cmp', template: '...'})
        export class TestCmp {}
      ",
    );

    env.drive_main();
    env.flush_written_file_tracking();

    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        @Component({selector: 'test-cmp', template: ...})
        export class TestCmp {}
      ",
    );
    let diags = env.drive_diagnostics();
    assert!(!diags.is_empty());
    expect_to_have_written(&mut env, &[]);

    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        @Component({selector: 'test-cmp', template: '...'})
        export class TestCmp {}
      ",
    );

    env.drive_main();
    expect_to_have_written(&mut env, &["/test.js"]);
}

#[test]
fn should_recover_from_an_error_in_a_component_that_is_part_of_a_module() {
    let mut env = setup_error_env();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test-cmp',
          template: '...',
          standalone: false,
        })
        export class TestCmp {}
      ",
    );
    env.write(
        "target.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          selector: 'target-cmp',
          template: '<test-cmp></test-cmp>',
          standalone: false,
        })
        export class TargetCmp {}
      ",
    );
    env.write(
        "module.ts",
        r"
        import {NgModule, NO_ERRORS_SCHEMA} from '@angular/core';
        import {TargetCmp} from './target';
        import {TestCmp} from './test';

        @NgModule({
          declarations: [TestCmp, TargetCmp],
          schemas: [NO_ERRORS_SCHEMA],
        })
        export class Module {}
      ",
    );

    env.drive_main();
    env.flush_written_file_tracking();

    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          selector: ...,
          template: '...',
          standalone: false,
        })
        export class TestCmp {}
      ",
    );
    let diags = env.drive_diagnostics();
    assert!(!diags.is_empty());
    expect_to_have_written(&mut env, &[]);

    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test-cmp-fixed',
          template: '...',
          standalone: false,
        })
        export class TestCmp {}
      ",
    );

    env.drive_main();

    expect_to_have_written(&mut env, &["/test.js", "/module.js", "/target.js"]);
}

#[test]
fn should_recover_from_an_error_in_an_external_template() {
    let mut env = setup_error_env();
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
    env.write("cmp.html", r#"{{ error = "true" }} "#);
    env.write(
        "cmp.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          templateUrl: './cmp.html',
          selector: 'some-cmp',
          standalone: false,
        })
        export class Cmp {
          error = 'false';
        }
      ",
    );

    assert!(!env.drive_diagnostics().is_empty());

    env.write("cmp.html", "{{ error }} ");
    env.drive_main();
}

#[test]
fn should_recover_from_an_error_even_across_multiple_ng_modules() {
    let mut env = setup_error_env();
    env.write(
        "a.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test-cmp',
          template: '<div dir></div>',
          standalone: false,
        })
        export class CmpA {}
      ",
    );
    env.write(
        "b.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          selector: 'target-cmp',
          template: '...',
          standalone: false,
        })
        export class CmpB {}
      ",
    );
    env.write(
        "module.ts",
        r"
        import {NgModule} from '@angular/core';
        import {LibModule} from './lib';
        import {CmpA} from './a';
        import {CmpB} from './b';

        @NgModule({
          imports: [LibModule],
          exports: [LibModule],
        })
        export class IndirectModule {}

        @NgModule({
          declarations: [CmpA, CmpB],
          imports: [IndirectModule],
        })
        export class Module {}
      ",
    );
    env.write(
        "lib.ts",
        r"
        import {Directive, NgModule} from '@angular/core';

        @Directive({
          selector: '[dir]',
          standalone: false,
        })
        export class LibDir {}

        @NgModule({
          declarations: [LibDir],
          exports: [LibDir],
        })
        export class LibModule {}
      ",
    );

    env.drive_main();
    env.flush_written_file_tracking();

    env.write(
        "lib.ts",
        r"
      import {Directive, NgModule} from '@angular/core';

      @Directive({
        selector: '[dir]',
        standalone: false,
      })
      export class LibDir {}

      @Directive({
        selector: '[dir]',
        standalone: false,
      })
      export class NewDir {}

      @NgModule({
        declarations: [NewDir],
      })
      export class NewModule {}

      @NgModule({
        declarations: [LibDir],
        imports: [NewModule],
        exports: [LibDir, NewModule],
      })
      export class LibModule // missing braces
      ",
    );
    let diags = env.drive_diagnostics();
    assert!(!diags.is_empty());
    expect_to_have_written(&mut env, &[]);

    env.write(
        "lib.ts",
        r"
      import {Component, NgModule} from '@angular/core';

      @Component({
        selector: 'lib-cmp',
        template: '...',
        standalone: false,
      })
      export class LibCmp {}

      @NgModule({})
      export class NewModule {}

      @NgModule({
        declarations: [LibCmp],
        imports: [NewModule],
        exports: [LibCmp, NewModule],
      })
      export class LibModule {}
      ",
    );

    env.drive_main();

    expect_to_have_written(&mut env, &["/a.js", "/module.js", "/lib.js"]);
}

#[test]
fn chained_errors_should_remember_a_change_to_a_ts_file_across_broken_builds() {
    let mut env = setup_error_env();
    write_two_component_system(&mut env);
    write_random_file(&mut env, "other.ts", false);

    env.drive_main();
    env.flush_written_file_tracking();

    env.write(
        "a.ts",
        r"
          import {Component} from '@angular/core';

          @Component({
            selector: 'a-cmp',
            template: 'new template',
            standalone: false,
          })
          export class ACmp {}
       ",
    );
    write_random_file(&mut env, "other.ts", true);

    let diags = env.drive_diagnostics();
    assert!(!diags.is_empty());
    expect_to_have_written(&mut env, &[]);

    write_random_file(&mut env, "other.ts", false);
    env.drive_main();

    expect_to_have_written(&mut env, &["/other.js", "/a.js", "/module.js"]);
}

#[test]
fn chained_errors_should_remember_a_change_to_a_template_file_across_broken_builds() {
    let mut env = setup_error_env();
    write_two_component_system(&mut env);
    write_random_file(&mut env, "other.ts", false);

    env.drive_main();
    env.flush_written_file_tracking();

    env.write("a.html", "Changed template");
    write_random_file(&mut env, "other.ts", true);

    let diags = env.drive_diagnostics();
    assert!(!diags.is_empty());
    expect_to_have_written(&mut env, &[]);

    write_random_file(&mut env, "other.ts", false);
    env.flush_written_file_tracking();
    env.drive_main();

    expect_to_have_written(&mut env, &["/other.js", "/a.js"]);
}
