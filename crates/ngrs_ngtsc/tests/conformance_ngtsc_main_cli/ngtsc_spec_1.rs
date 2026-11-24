//! 1:1 port of `@angular/compiler-cli/test/ngtsc/ngtsc_spec.ts` (Part 1: lines 67-2463).

use ngrs_ngtsc::diagnostics::{ErrorCode, NgDiagnosticCategory, ng_error_code};
use serde_json::json;

use crate::env::{NgtscTestEnvironment, get_diagnostic_source_code, trim, Regex};

fn setup_env() -> NgtscTestEnvironment {
    let mut env = NgtscTestEnvironment::setup();
    env.tsconfig_default();
    env
}

#[test]
fn should_accept_relative_file_paths_as_command_line_argument() {
    let mut env = setup_env();
    env.add_command_line_args(&["--rootDir", "./rootDir"]);
    env.write("rootDir/test.html", "<p>Hello World</p>");
    env.write(
        "rootDir/test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test-cmp',
          templateUrl: 'test.html',
          standalone: false,
        })
        export class TestCmp {}
    "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(js_contents.contains("Hello World"), "{js_contents}");
}

#[test]
fn should_compile_injectables_without_errors() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Injectable} from '@angular/core';

        @Injectable()
        export class Dep {}

        @Injectable()
        export class Service {
          constructor(dep: Dep) {}
        }
    "#,
    );
    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(js_contents.contains("Dep.ɵprov ="), "{js_contents}");
    assert!(js_contents.contains("Service.ɵprov ="), "{js_contents}");
    assert!(!js_contents.contains("__decorate"), "{js_contents}");
    let dts_contents = env.get_contents("test.d.ts");
    assert!(
        dts_contents.contains("static ɵprov: i0.ɵɵInjectableDeclaration<any>;"),
        "{dts_contents}"
    );
    assert!(
        dts_contents.contains("static ɵfac: i0.ɵɵFactoryDeclaration<Dep, never>;"),
        "{dts_contents}"
    );
    assert!(
        dts_contents.contains("static ɵfac: i0.ɵɵFactoryDeclaration<Service, never>;"),
        "{dts_contents}"
    );
}

#[test]
fn should_compile_injectables_with_a_generic_service() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Injectable} from '@angular/core';

        @Injectable()
        export class Store<T> {}
    "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(js_contents.contains("Store.ɵprov ="), "{js_contents}");
    let dts_contents = env.get_contents("test.d.ts");
    assert!(
        dts_contents.contains("static ɵfac: i0.ɵɵFactoryDeclaration<Store<any>, never>;"),
        "{dts_contents}"
    );
    assert!(
        dts_contents.contains("static ɵprov: i0.ɵɵInjectableDeclaration<any>;"),
        "{dts_contents}"
    );
}

#[test]
fn should_compile_injectables_with_provided_in_without_errors() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Injectable} from '@angular/core';

        @Injectable()
        export class Dep {}

        @Injectable({ providedIn: 'root' })
        export class Service {
          constructor(dep: Dep) {}
        }
    "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(js_contents.contains("Dep.ɵprov ="), "{js_contents}");
    assert!(js_contents.contains("Service.ɵprov ="), "{js_contents}");
    let fac_re = Regex::new(
        r"Service\.ɵfac = function Service_Factory\(__ngFactoryType__\) \{ (?:/\* @ts-ignore \*/\s*)?return new \(__ngFactoryType__ \|\| Service\)\(i0\.ɵɵinject\(Dep\)\); \};",
    )
    .unwrap();
    assert!(fac_re.is_match(&js_contents), "{js_contents}");
    let prov_re = Regex::new(r#"providedIn: ['"]root['"] \}\)"#).unwrap();
    assert!(prov_re.is_match(&js_contents), "{js_contents}");
    assert!(!js_contents.contains("__decorate"), "{js_contents}");
    let dts_contents = env.get_contents("test.d.ts");
    assert!(dts_contents.contains("static ɵprov: i0.ɵɵInjectableDeclaration<any>;"));
    assert!(dts_contents.contains("static ɵfac: i0.ɵɵFactoryDeclaration<Dep, never>;"));
    assert!(dts_contents.contains("static ɵfac: i0.ɵɵFactoryDeclaration<Service, never>;"));
}

#[test]
fn should_compile_injectables_with_provided_in_and_factory_without_errors() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Injectable} from '@angular/core';

        @Injectable({ providedIn: 'root', useFactory: () => new Service() })
        export class Service {
          constructor() {}
        }
    "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(js_contents.contains("Service.ɵprov ="), "{js_contents}");
    assert!(
        js_contents.contains("factory: () => (() => new Service())()"),
        "{js_contents}"
    );
    assert!(
        js_contents.contains(
            "Service_Factory(__ngFactoryType__) { return new (__ngFactoryType__ || Service)(); }"
        ),
        "{js_contents}"
    );
    let prov_re = Regex::new(r#", providedIn: ['"]root['"] \}\);"#).unwrap();
    assert!(prov_re.is_match(&js_contents), "{js_contents}");
    assert!(!js_contents.contains("__decorate"), "{js_contents}");
    let dts_contents = env.get_contents("test.d.ts");
    assert!(dts_contents.contains("static ɵprov: i0.ɵɵInjectableDeclaration<any>;"));
    assert!(dts_contents.contains("static ɵfac: i0.ɵɵFactoryDeclaration<Service, never>;"));
}

#[test]
fn animate_enter_should_compile_event_bindings_with_a_function_call() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, signal, ViewChild, ElementRef} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template:
              '<div>@if (show()) {<p (animate.enter)="animateFn($event)">I should slide in</p>}</div>',
          })
          class TestComponent {
            show = signal(false);
            animateFn = (event: any) => {
              event.target.classList.add('slide-in');
            };
          }
        "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    let re = Regex::new(
        r"i0\.ɵɵanimateEnterListener\(function TestComponent_Conditional_1_Template_p_animateenter_0_listener\(\$event\) \{\s*i0\.ɵɵrestoreView\(_r1\);\s*const ctx_r1 = i0\.ɵɵnextContext\(\);\s*return i0\.ɵɵresetView\(ctx_r1\.animateFn\(\$event\)\);\s*\}\);",
    )
    .unwrap();
    assert!(re.is_match(&js_contents), "{js_contents}");
    assert_eq!(js_contents.matches("ɵɵanimateEnter").count(), 1);
}

#[test]
fn animate_enter_should_compile_bindings_with_a_class_string() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, signal, ViewChild, ElementRef} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template:
              '<div>@if (show()) {<p [animate.enter]="fade()">I should slide in</p>}</div>',
          })
          class TestComponent {
            show = signal(false);
            fade = signal('fadein');
          }
        "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    let re = Regex::new(
        r"i0\.ɵɵanimateEnter\(function TestComponent_Conditional_1_Template_animateenter_cb\(\) \{\s*i0\.ɵɵrestoreView\(_r1\);\s*const ctx_r1 = i0\.ɵɵnextContext\(\);\s*return i0\.ɵɵresetView\(ctx_r1\.fade\(\)\);\s*\}\);",
    )
    .unwrap();
    assert!(re.is_match(&js_contents), "{js_contents}");
    assert_eq!(js_contents.matches("ɵɵanimateEnter").count(), 1);
}

#[test]
fn animate_enter_should_compile_bindings_with_a_string_array() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, signal, ViewChild, ElementRef} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template:
              '<div>@if (show()) {<p [animate.enter]="classList">I should slide in</p>}</div>',
          })
          class TestComponent {
            show = signal(false);
            classList = ['fadein', 'stuff'];
          }
        "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    let re = Regex::new(
        r"i0\.ɵɵanimateEnter\(function TestComponent_Conditional_1_Template_animateenter_cb\(\) \{\s*i0\.ɵɵrestoreView\(_r1\);\s*const ctx_r1 = i0\.ɵɵnextContext\(\);\s*return i0\.ɵɵresetView\(ctx_r1\.classList\);\s*\}\);",
    )
    .unwrap();
    assert!(re.is_match(&js_contents), "{js_contents}");
    assert_eq!(js_contents.matches("ɵɵanimateEnter").count(), 1);
}

#[test]
fn animate_enter_should_compile_with_a_string() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, signal, ViewChild, ElementRef} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template:
              '<div>@if (show()) {<p animate.enter="fade">I should slide in</p>}</div>',
          })
          class TestComponent {
            show = signal(false);
          }
        "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(
        js_contents.contains(r#"i0.ɵɵanimateEnter("fade");"#),
        "{js_contents}"
    );
    assert_eq!(js_contents.matches("ɵɵanimateEnter(").count(), 1);
}

#[test]
fn animate_enter_should_throw_an_error_when_legacy_animations_are_used_with_animate_enter() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template: '<div animate.enter="some-class"></div>',
            animations: [],
          })
          class TestComponent {}
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "{diags:#?}");
    assert!(
        diags[0].flatten_message().contains(
            "A component cannot have both the '@Component.animations' property (legacy animations) and use 'animate.enter' or 'animate.leave' in the template."
        ),
        "{diags:#?}"
    );
}

#[test]
fn animate_enter_should_throw_an_error_when_legacy_animations_are_used_with_animate_leave() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template: '<div animate.leave="some-class"></div>',
            animations: [],
          })
          class TestComponent {}
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "{diags:#?}");
    assert!(
        diags[0].flatten_message().contains(
            "A component cannot have both the '@Component.animations' property (legacy animations) and use 'animate.enter' or 'animate.leave' in the template."
        ),
        "{diags:#?}"
    );
}

#[test]
fn animate_leave_should_compile_event_bindings_with_a_function_call() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, signal, ViewChild, ElementRef} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template:
              '<div>@if (show()) {<p (animate.leave)="animateFn($event)">I should slide out</p>}</div>',
          })
          class TestComponent {
            show = signal(true);
            animateFn = (event: any) => {
              event.target.classList.add('slide-in');
            };
          }
        "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    let re = Regex::new(
        r"i0\.ɵɵanimateLeaveListener\(function TestComponent_Conditional_1_Template_p_animateleave_0_listener\(\$event\) \{\s*i0\.ɵɵrestoreView\(_r1\);\s*const ctx_r1 = i0\.ɵɵnextContext\(\);\s*return i0\.ɵɵresetView\(ctx_r1\.animateFn\(\$event\)\);\s*\}\);",
    )
    .unwrap();
    assert!(re.is_match(&js_contents), "{js_contents}");
    assert_eq!(js_contents.matches("ɵɵanimateLeave").count(), 1);
}

#[test]
fn animate_leave_should_compile_bindings_with_a_class_string() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, signal, ViewChild, ElementRef} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template:
              '<div>@if (show()) {<p [animate.leave]="fade()">I should slide out</p>}</div>',
          })
          class TestComponent {
            show = signal(true);
            fade = signal('fadeout');
          }
        "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    let re = Regex::new(
        r"i0\.ɵɵanimateLeave\(function TestComponent_Conditional_1_Template_animateleave_cb\(\) \{\s*i0\.ɵɵrestoreView\(_r1\);\s*const ctx_r1 = i0\.ɵɵnextContext\(\);\s*return i0\.ɵɵresetView\(ctx_r1\.fade\(\)\);\s*\}\);",
    )
    .unwrap();
    assert!(re.is_match(&js_contents), "{js_contents}");
    assert_eq!(js_contents.matches("ɵɵanimateLeave").count(), 1);
}

#[test]
fn animate_leave_should_compile_bindings_with_a_string_array() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, signal, ViewChild, ElementRef} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template:
              '<div>@if (show()) {<p [animate.leave]="classList">I should slide out</p>}</div>',
          })
          class TestComponent {
            show = signal(true);
            classList = ['fadeout', 'stuff'];
          }
        "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    let re = Regex::new(
        r"i0\.ɵɵanimateLeave\(function TestComponent_Conditional_1_Template_animateleave_cb\(\) \{\s*i0\.ɵɵrestoreView\(_r1\);\s*const ctx_r1 = i0\.ɵɵnextContext\(\);\s*return i0\.ɵɵresetView\(ctx_r1\.classList\);\s*\}\);",
    )
    .unwrap();
    assert!(re.is_match(&js_contents), "{js_contents}");
    assert_eq!(js_contents.matches("ɵɵanimateLeave").count(), 1);
}

#[test]
fn animate_leave_should_compile_with_a_string() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, signal, ViewChild, ElementRef} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template:
              '<div>@if (show()) {<p animate.leave="fade">I should slide out</p>}</div>',
          })
          class TestComponent {
            show = signal(true);
          }
        "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(
        js_contents.contains(r#"i0.ɵɵanimateLeave("fade");"#),
        "{js_contents}"
    );
    assert_eq!(js_contents.matches("ɵɵanimateLeave(").count(), 1);
}

#[test]
fn should_compile_injectables_with_provided_in_and_factory_with_deps_without_errors() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Injectable} from '@angular/core';

        @Injectable()
        export class Dep {}

        @Injectable({ providedIn: 'root', useFactory: (dep: Dep) => new Service(dep), deps: [Dep] })
        export class Service {
          constructor(dep: Dep) {}
        }
    "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(js_contents.contains("Service.ɵprov ="), "{js_contents}");
    assert!(
        Regex::new(r"factory: function Service_Factory\(__ngFactoryType__\) \{\s*let __ngConditionalFactory__ = null;\s*if \(__ngFactoryType__\) \{")
            .unwrap()
            .is_match(&js_contents),
        "{js_contents}"
    );
    assert!(
        Regex::new(r"(?:/\* @ts-ignore \*/\s*)?return new \(__ngFactoryType__ \|\| Service\)\(i0\.ɵɵinject\(Dep\)\);")
            .unwrap()
            .is_match(&js_contents),
        "{js_contents}"
    );
    assert!(
        Regex::new(r"__ngConditionalFactory__ = \(\(dep\) => new Service\(dep\)\)\(i0\.ɵɵinject\(Dep\)\)\)?;")
            .unwrap()
            .is_match(&js_contents),
        "{js_contents}"
    );
    assert!(
        Regex::new(r#"return __ngConditionalFactory__;\s*\},\s*providedIn: ['"]root['"] \}\);"#)
            .unwrap()
            .is_match(&js_contents),
        "{js_contents}"
    );
    assert!(!js_contents.contains("__decorate"), "{js_contents}");
    let dts_contents = env.get_contents("test.d.ts");
    assert!(dts_contents.contains("static ɵprov: i0.ɵɵInjectableDeclaration<any>;"));
    assert!(dts_contents.contains("static ɵfac: i0.ɵɵFactoryDeclaration<Service, never>;"));
}

#[test]
fn should_compile_injectables_with_provided_in_and_factory_with_deps_with_array_literal_tokens() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Injectable, Optional, Self} from '@angular/core';

        @Injectable()
        export class Dep {}

        @Injectable({
          providedIn: 'root',
          useFactory: (dep: Dep) => new Service(dep),
          deps: [[new Optional(), new Self(), Dep]],
        })
        export class Service {
          constructor(dep: Dep) {}
        }
    "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(js_contents.contains("Service.ɵprov ="), "{js_contents}");
    assert!(
        Regex::new(r"__ngConditionalFactory__ = \(\(dep\) => new Service\(dep\)\)\(i0\.ɵɵinject\(Dep, 10\)\)\)?;")
            .unwrap()
            .is_match(&js_contents),
        "{js_contents}"
    );
    assert!(!js_contents.contains("__decorate"), "{js_contents}");
    let dts_contents = env.get_contents("test.d.ts");
    assert!(dts_contents.contains("static ɵprov: i0.ɵɵInjectableDeclaration<any>;"));
    assert!(dts_contents.contains("static ɵfac: i0.ɵɵFactoryDeclaration<Service, never>;"));
}

#[test]
fn should_compile_injectables_with_provided_in_using_forward_ref_without_errors() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Injectable, NgModule, forwardRef} from '@angular/core';

        @Injectable()
        export class Dep {}

        @Injectable({ providedIn: forwardRef(() => Mod) })
        export class Service {
          constructor(dep: Dep) {}
        }

        @NgModule()
        export class Mod {}
    "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(js_contents.contains("Dep.ɵprov ="), "{js_contents}");
    assert!(js_contents.contains("Service.ɵprov ="), "{js_contents}");
    assert!(js_contents.contains("Mod.ɵmod ="), "{js_contents}");
    assert!(
        js_contents.contains("providedIn: i0.forwardRef(() => Mod) })"),
        "{js_contents}"
    );
    assert!(!js_contents.contains("__decorate"), "{js_contents}");
    let dts_contents = env.get_contents("test.d.ts");
    assert!(dts_contents.contains("static ɵprov: i0.ɵɵInjectableDeclaration<any>;"));
    assert!(dts_contents.contains("static ɵfac: i0.ɵɵFactoryDeclaration<Dep, never>;"));
    assert!(dts_contents.contains("static ɵfac: i0.ɵɵFactoryDeclaration<Service, never>;"));
    assert!(dts_contents.contains("i0.ɵɵFactoryDeclaration<Mod, never>;"));
}

#[test]
fn should_compile_injectable_with_an_optional_dependency() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
      import {Injectable, Optional as Opt} from '@angular/core';

      @Injectable()
      class Dep {}

      @Injectable()
      class Service {
        constructor(@Opt() dep: Dep) {}
      }
    "#,
    );
    env.drive_main();
    let js_contents = env.get_contents("test.js");
    assert!(js_contents.contains("inject(Dep, 8)"), "{js_contents}");
}

#[test]
fn should_compile_injectable_with_constructor_overloads() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
      import {Injectable, Optional} from '@angular/core';

      @Injectable()
      class Dep {}

      @Injectable()
      class OptionalDep {}

      @Injectable()
      class Service {
        constructor(dep: Dep);

        constructor(dep: Dep, @Optional() optionalDep?: OptionalDep) {}
      }
    "#,
    );
    env.drive_main();
    let js_contents = env.get_contents("test.js");
    let re = Regex::new(
        r"Service\.ɵfac = function Service_Factory\(__ngFactoryType__\) \{ (?:/\* @ts-ignore \*/\s*)?return new \(__ngFactoryType__ \|\| Service\)\(i0\.ɵɵinject\(Dep\), i0\.ɵɵinject\(OptionalDep, 8\)\); \};",
    )
    .unwrap();
    assert!(re.is_match(&js_contents), "{js_contents}");
}

#[test]
fn should_compile_directives_without_errors() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Directive} from '@angular/core';

        @Directive({
          selector: '[dir]',
          standalone: false,
        })
        export class TestDir {}
      "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(js_contents.contains("TestDir.ɵdir = /*@__PURE__*/ i0.ɵɵdefineDirective"));
    assert!(js_contents.contains("TestDir.ɵfac = function"));
    assert!(!js_contents.contains("__decorate"));

    let dts_contents = env.get_contents("test.d.ts");
    assert!(
        dts_contents.contains(
            r#"static ɵdir: i0.ɵɵDirectiveDeclaration<TestDir, "[dir]", never, {}, {}, never, never, false, never>"#
        ),
        "{dts_contents}"
    );
    assert!(dts_contents.contains("static ɵfac: i0.ɵɵFactoryDeclaration<TestDir, never>"));
}

#[test]
fn should_compile_abstract_directives_without_errors() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Directive} from '@angular/core';

        @Directive()
        export class TestDir {}
      "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(js_contents.contains("TestDir.ɵdir = /*@__PURE__*/ i0.ɵɵdefineDirective"));
    assert!(js_contents.contains("TestDir.ɵfac = function"));
    assert!(!js_contents.contains("__decorate"));

    let dts_contents = env.get_contents("test.d.ts");
    assert!(
        dts_contents.contains(
            "static ɵdir: i0.ɵɵDirectiveDeclaration<TestDir, never, never, {}, {}, never, never, true, never>"
        ),
        "{dts_contents}"
    );
    assert!(dts_contents.contains("static ɵfac: i0.ɵɵFactoryDeclaration<TestDir, never>"));
}

#[test]
fn should_compile_components_inline_template_without_errors() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test-cmp',
          template: 'this is a test',
          standalone: false,
        })
        export class TestCmp {}
    "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(js_contents.contains("TestCmp.ɵcmp = /*@__PURE__*/ i0.ɵɵdefineComponent"));
    assert!(js_contents.contains("TestCmp.ɵfac = function"));
    assert!(!js_contents.contains("__decorate"));

    let dts_contents = env.get_contents("test.d.ts");
    assert!(
        dts_contents.contains(
            r#"static ɵcmp: i0.ɵɵComponentDeclaration<TestCmp, "test-cmp", never, {}, {}, never, never, false, never>"#
        ),
        "{dts_contents}"
    );
    assert!(dts_contents.contains("static ɵfac: i0.ɵɵFactoryDeclaration<TestCmp, never>"));
}

#[test]
fn should_compile_components_dynamic_inline_template_without_errors() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test-cmp',
          template: 'this is ' + 'a test',
          standalone: false,
        })
        export class TestCmp {}
    "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(js_contents.contains("TestCmp.ɵcmp = /*@__PURE__*/ i0.ɵɵdefineComponent"));
    assert!(js_contents.contains("TestCmp.ɵfac = function"));
    assert!(!js_contents.contains("__decorate"));

    let dts_contents = env.get_contents("test.d.ts");
    assert!(
        dts_contents.contains(
            r#"static ɵcmp: i0.ɵɵComponentDeclaration<TestCmp, "test-cmp", never, {}, {}, never, never, false, never>"#
        ),
        "{dts_contents}"
    );
    assert!(dts_contents.contains("static ɵfac: i0.ɵɵFactoryDeclaration<TestCmp, never>"));
}

#[test]
fn should_compile_components_function_call_inline_template_without_errors() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        function getTemplate() {
          return 'this is a test';
        }
        @Component({
          selector: 'test-cmp',
          template: getTemplate(),
          standalone: false,
        })
        export class TestCmp {}
    "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(js_contents.contains("TestCmp.ɵcmp = /*@__PURE__*/ i0.ɵɵdefineComponent"));
    assert!(js_contents.contains("TestCmp.ɵfac = function"));
    assert!(!js_contents.contains("__decorate"));

    let dts_contents = env.get_contents("test.d.ts");
    assert!(
        dts_contents.contains(
            r#"static ɵcmp: i0.ɵɵComponentDeclaration<TestCmp, "test-cmp", never, {}, {}, never, never, false, never>"#
        ),
        "{dts_contents}"
    );
    assert!(dts_contents.contains("static ɵfac: i0.ɵɵFactoryDeclaration<TestCmp, never>"));
}

#[test]
fn should_compile_components_external_template_without_errors() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test-cmp',
          templateUrl: './dir/test.html',
          standalone: false,
        })
        export class TestCmp {}
    "#,
    );
    env.write("dir/test.html", "<p>Hello World</p>");

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(js_contents.contains("Hello World"), "{js_contents}");
}

#[test]
fn should_not_report_that_broken_components_in_modules_are_not_components() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component, NgModule} from '@angular/core';

        @Component({
          selector: 'broken-cmp',
          template: '{{ broken = "true" }}',
          standalone: false,
        })
        export class BrokenCmp {}

        @NgModule({
          declarations: [BrokenCmp],
        })
        export class Module {
          broken = "false";
        }
      "#,
    );

    let diags = env.drive_diagnostics();
    assert!(
        !diags
            .iter()
            .any(|d| d.code == ng_error_code(ErrorCode::NgModuleInvalidDeclaration)),
        "Should not produce a diagnostic that BrokenCmp is not a component: {diags:#?}"
    );
}

#[test]
fn should_only_list_public_declarations_in_ngmodule_dts_when_requested() {
    let mut env = setup_env();
    env.tsconfig(json!({ "onlyPublishPublicTypingsForNgModules": true }), None, None);
    env.write(
        "test.ts",
        r#"
            import {Directive, NgModule} from '@angular/core';

            @Directive({
              selector: 'internal',
              standalone: false,
            })
            export class InternalDir {}

            @Directive({
              selector: 'external',
              standalone: false,
            })
            export class ExternalDir {}

            @NgModule({
              declarations: [InternalDir, ExternalDir],
              exports: [ExternalDir],
            })
            export class Module {}
          "#,
    );

    env.drive_main();
    let dts_contents = env.get_contents("test.d.ts");
    assert!(
        dts_contents.contains(
            "static ɵmod: i0.ɵɵNgModuleDeclaration<Module, [typeof ExternalDir], never, [typeof ExternalDir]>"
        ),
        "{dts_contents}"
    );
}

#[test]
fn should_not_list_imports_in_ngmodule_dts_when_requested() {
    let mut env = setup_env();
    env.tsconfig(json!({ "onlyPublishPublicTypingsForNgModules": true }), None, None);
    env.write(
        "test.ts",
        r#"
            import {Directive, NgModule} from '@angular/core';

            @Directive({
              selector: 'internal',
              standalone: false,
            })
            export class InternalDir {}

            @NgModule({
              declarations: [InternalDir],
              exports: [InternalDir],
            })
            export class DepModule {}

            @Directive({
              selector: 'external',
              standalone: false,
            })
            export class ExternalDir {}

            @NgModule({
              imports: [DepModule],
            })
            export class Module {}
          "#,
    );

    env.drive_main();
    let dts_contents = env.get_contents("test.d.ts");
    assert!(
        dts_contents.contains("static ɵmod: i0.ɵɵNgModuleDeclaration<Module, never, never, never>"),
        "{dts_contents}"
    );
}

#[test]
fn should_error_when_support_jit_mode_is_false_and_forbid_orphan_components_is_true() {
    let mut env = setup_env();
    env.tsconfig(json!({
            "supportJitMode": false,
            "forbidOrphanComponents": true
        }), None, None);
    env.write("test.ts", "");

    let diagnostics = env.drive_diagnostics();
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert!(
        diagnostics[0].flatten_message().contains(
            r#"JIT mode support ("supportJitMode" option) cannot be disabled when forbidOrphanComponents is set to true"#
        ),
        "{diagnostics:#?}"
    );
}

#[test]
fn should_run_jit_transform_for_components_marked_as_jit_true() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component, input} from '@angular/core';

        @Component({
          template: '<non-existent />',
          jit: true,
        })
        class MyTestComponent {
          name = input('John');
        }

        @Component({
          template: '',
        })
        class NonJitComponent {
          nonJitInput = input(true);
        }
      "#,
    );

    env.drive_main();

    let js = env.get_contents("test.js");
    let re = Regex::new(
        r#"i0\.Input[\s\S]*\{\s*isSignal:\s*true,\s*alias:\s*"name",\s*required:\s*false\s*,?\s*\}"#,
    )
    .unwrap();
    assert!(re.is_match(&trim(&js)), "{js}");
    assert!(!js.contains("NonJitComponent.propDecorators"), "{js}");
    assert!(!js.contains(r#"NonJitComponent.prototype, "nonJitInput""#), "{js}");
}

#[test]
fn should_run_jit_transform_for_ngmodule_marked_as_jit_true() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {NgModule, Injector} from '@angular/core';

        @NgModule({
          jit: true
        })
        class MyJitModule {
          constructor(dep: Injector) {}
        }

        @NgModule({})
        class NonJitModule {
          constructor(dep: Injector) {}
        }
      "#,
    );

    env.drive_main();

    let js = env.get_contents("test.js");
    let re = Regex::new(r"MyJitModule\.ctorParameters = \(\) => \[\s*\{ type: Injector \}\s*\];")
        .unwrap();
    assert!(re.is_match(&trim(&js)), "{js}");
    assert!(!js.contains("NonJitModule.ctorParameters"), "{js}");
}

#[test]
fn should_synthesize_boxed_primitive_built_in_types_and_null_for_untyped_params_in_jit_true_ctor_parameters() {
    let mut env = setup_env();
    env.tsconfig(json!({}), Some(json!({ "noImplicitAny": false })), None);
    env.write(
        "test.ts",
        r#"
        import {Component, Optional} from '@angular/core';

        export interface SomeInterface {}

        @Component({
          template: '{{ view }}',
          jit: true,
        })
        export class TestHostComponent {
          constructor(
            public view: string,
            public visible: boolean,
            count: number,
            nullable: string | null,
            items: string[],
            fn: () => void,
            obj: object,
            iface: SomeInterface,
            untyped,
            @Optional() untypedOptional,
          ) {}
        }
      "#,
    );

    env.drive_main();

    let js = trim(&env.get_contents("test.js"));
    let re = Regex::new(
        r"TestHostComponent\.ctorParameters = \(\) => \[\s*\{ type: String \},\s*\{ type: Boolean \},\s*\{ type: Number \},\s*\{ type: String \},\s*\{ type: Array \},\s*\{ type: Function \},\s*\{ type: Object \},\s*\{ type: undefined \},\s*null,\s*\{ type: undefined, decorators: \[\{ type: Optional \}\] \},?\s*\];",
    )
    .unwrap();
    assert!(re.is_match(&js), "{js}");
}

#[test]
fn closure_annotations_should_add_pure_or_break_my_code_to_get_inherited_factory_calls() {
    let mut env = setup_env();
    env.tsconfig(json!({ "annotateForClosureCompiler": true }), None, None);
    env.write(
        "test.ts",
        r#"
            import {Directive} from '@angular/core';

            @Directive({
              selector: '[base]',
            })
            class Base {}

            @Directive({
              selector: '[test]',
            })
            class Dir extends Base {
            }
        "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(
        js_contents.contains("Dir.ɵfac = /** @pureOrBreakMyCode */ (() => {"),
        "{js_contents}"
    );
    let re = Regex::new(
        r"\(ɵDir_BaseFactory \|\| \(ɵDir_BaseFactory = i0\.ɵɵgetInheritedFactory\(Dir\)\)\)\(\(?__ngFactoryType__ \|\| Dir\)?\);",
    )
    .unwrap();
    assert!(re.is_match(&js_contents), "{js_contents}");
}

#[test]
fn closure_annotations_should_add_nocollapse_to_static_fields() {
    let mut env = setup_env();
    env.tsconfig(json!({ "annotateForClosureCompiler": true }), None, None);
    env.write(
        "test.ts",
        r#"
            import {Component} from '@angular/core';

            @Component({
              selector: 'test-cmp',
              templateUrl: './dir/test.html',
            })
            export class TestCmp {}
          "#,
    );
    env.write("dir/test.html", "<p>Hello World</p>");

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(
        Regex::new(r"/\*\* @nocollapse \*/\s*TestCmp\.ɵcmp")
            .unwrap()
            .is_match(&js_contents),
        "{js_contents}"
    );
}

#[test]
fn closure_annotations_should_still_perform_schema_checks_in_embedded_views() {
    let mut env = setup_env();
    env.tsconfig(json!({
            "strictTemplates": false,
            "annotateForClosureCompiler": true
        }), None, None);
    env.write(
        "test.ts",
        r#"
            import {Component, Directive, NgModule} from '@angular/core';

            @Component({
              selector: 'test-cmp',
              template: `
                <ng-template>
                  <some-dir>Has a directive, should be okay</some-dir>
                  <not-a-cmp>Should trigger a schema error</not-a-cmp>
                </ng-template>
              `,
              standalone: false,
            })
            export class TestCmp {}

            @Directive({
              selector: 'some-dir',
              standalone: false,
            })
            export class TestDir {}

            @NgModule({
              declarations: [TestCmp, TestDir],
            })
            export class TestModule {}
          "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "{diags:#?}");
    assert_eq!(diags[0].code, ng_error_code(ErrorCode::SchemaInvalidElement));
    assert!(diags[0].flatten_message().contains("not-a-cmp"));
}

const CLOSURE_PROVIDERS: &str = r#"
            [{
              provide: 'token-a',
              useFactory: (service: Service) => {
                return () => service.id;
              }
            }, {
              provide: 'token-b',
              useFactory: function(service: Service) {
                return function() {
                  return service.id;
                }
              }
            }]
"#;

const CLOSURE_SERVICE: &str = r#"
              export class Service {
                id: string = 'service-id';
              }
"#;

fn verify_closure_wrapped_providers(js_contents: &str) {
    let trimmed = trim(js_contents);
    assert!(
        !Regex::new(r"return\s+function").unwrap().is_match(&trimmed),
        "{trimmed}"
    );
    let re = Regex::new(
        r#"\[\{\s*provide:\s*['"]token-a['"],\s*useFactory:\s*\(\(service\)\s*=>\s*\{\s*return\s*\(\(\)\s*=>\s*service\.id\);\s*\}\)\s*\},\s*\{\s*provide:\s*['"]token-b['"],\s*useFactory:\s*\(function\s*\(service\)\s*\{\s*return\s*\(function\s*\(\)\s*\{\s*return\s*service\.id;\s*\}\);\s*\}\)\s*\}\]"#,
    )
    .unwrap();
    assert!(re.is_match(&trimmed), "{trimmed}");
}

#[test]
fn closure_annotations_should_wrap_functions_in_providers_list_in_ngmodule() {
    let mut env = setup_env();
    env.tsconfig(json!({ "annotateForClosureCompiler": true }), None, None);
    env.write("service.ts", CLOSURE_SERVICE);
    env.write(
        "test.ts",
        &format!(
            r#"
              import {{NgModule}} from '@angular/core';
              import {{Service}} from './service';

              @NgModule({{
                providers: {CLOSURE_PROVIDERS}
              }})
              export class SomeModule {{}}
            "#
        ),
    );
    env.drive_main();
    verify_closure_wrapped_providers(&env.get_contents("test.js"));
}

#[test]
fn closure_annotations_should_wrap_functions_in_providers_list_in_component() {
    let mut env = setup_env();
    env.tsconfig(json!({ "annotateForClosureCompiler": true }), None, None);
    env.write("service.ts", CLOSURE_SERVICE);
    env.write(
        "test.ts",
        &format!(
            r#"
              import {{Component}} from '@angular/core';
              import {{Service}} from './service';

              @Component({{
                template: '...',
                providers: {CLOSURE_PROVIDERS}
              }})
              export class SomeComponent {{}}
            "#
        ),
    );
    env.drive_main();
    verify_closure_wrapped_providers(&env.get_contents("test.js"));
}

#[test]
fn closure_annotations_should_wrap_functions_in_view_providers_list_in_component() {
    let mut env = setup_env();
    env.tsconfig(json!({ "annotateForClosureCompiler": true }), None, None);
    env.write("service.ts", CLOSURE_SERVICE);
    env.write(
        "test.ts",
        &format!(
            r#"
              import {{Component}} from '@angular/core';
              import {{Service}} from './service';

              @Component({{
                template: '...',
                viewProviders: {CLOSURE_PROVIDERS}
              }})
              export class SomeComponent {{}}
            "#
        ),
    );
    env.drive_main();
    verify_closure_wrapped_providers(&env.get_contents("test.js"));
}

#[test]
fn closure_annotations_should_wrap_functions_in_providers_list_in_directive() {
    let mut env = setup_env();
    env.tsconfig(json!({ "annotateForClosureCompiler": true }), None, None);
    env.write("service.ts", CLOSURE_SERVICE);
    env.write(
        "test.ts",
        &format!(
            r#"
              import {{Directive}} from '@angular/core';
              import {{Service}} from './service';

              @Directive({{
                providers: {CLOSURE_PROVIDERS}
              }})
              export class SomeDirective {{}}
            "#
        ),
    );
    env.drive_main();
    verify_closure_wrapped_providers(&env.get_contents("test.js"));
}

#[test]
fn should_recognize_aliased_decorators() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
      import {
        Component as AngularComponent,
        Directive as AngularDirective,
        Pipe as AngularPipe,
        Injectable as AngularInjectable,
        NgModule as AngularNgModule,
        Input as AngularInput,
        Output as AngularOutput
      } from '@angular/core';

      @AngularDirective()
      export class TestBase {
        @AngularInput() input: any;
        @AngularOutput() output: any;
      }

      @AngularComponent({
        selector: 'test-component',
        template: '...',
        standalone: false,
      })
      export class TestComponent {
        @AngularInput() input: any;
        @AngularOutput() output: any;
      }

      @AngularDirective({
        selector: 'test-directive',
        standalone: false,
      })
      export class TestDirective {}

      @AngularPipe({
        name: 'test-pipe',
        standalone: false,
      })
      export class TestPipe {}

      @AngularInjectable()
      export class TestInjectable {}

      @AngularNgModule({
        declarations: [
          TestComponent,
          TestDirective,
          TestPipe
        ],
        exports: [
          TestComponent,
          TestDirective,
          TestPipe
        ]
      })
      class MyModule {}
    "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(js_contents.contains("TestBase.ɵdir = /*@__PURE__*/ i0.ɵɵdefineDirective"));
    assert!(js_contents.contains("TestComponent.ɵcmp = /*@__PURE__*/ i0.ɵɵdefineComponent"));
    assert!(js_contents.contains("TestDirective.ɵdir = /*@__PURE__*/ i0.ɵɵdefineDirective"));
    assert!(js_contents.contains("TestPipe.ɵpipe = /*@__PURE__*/ i0.ɵɵdefinePipe"));
    assert!(js_contents.contains("TestInjectable.ɵprov = /*@__PURE__*/ i0.ɵɵdefineInjectable"));
    assert!(js_contents.contains("MyModule.ɵmod = /*@__PURE__*/ i0.ɵɵdefineNgModule"));
    assert!(js_contents.contains("MyModule.ɵinj = /*@__PURE__*/ i0.ɵɵdefineInjector"));
    assert!(js_contents.contains(r#"inputs: { input: "input" }"#));
    assert!(js_contents.contains(r#"outputs: { output: "output" }"#));
}

#[test]
fn should_pick_a_pipe_defined_in_declarations_over_imported_pipes() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component, Pipe, NgModule} from '@angular/core';

        @Pipe({
          name: 'number',
          standalone: false,
        })
        class PipeA {
          transform() {}
        }

        @NgModule({
          declarations: [PipeA],
          exports: [PipeA]
        })
        class ModuleA {}

        @Pipe({
          name: 'number',
          standalone: false,
        })
        class PipeB {
          transform(arg: unknown) {}
        }

        @Component({
          selector: 'app',
          template: '{{ count | number }}',
          standalone: false,
        })
        export class App {
          count = 0;
        }

        @NgModule({
          imports: [ModuleA],
          declarations: [PipeB, App],
        })
        class ModuleB {}
      "#,
    );

    env.drive_main();

    let js_contents = trim(&env.get_contents("test.js"));
    assert!(js_contents.contains("dependencies: [PipeB]"), "{js_contents}");
}

#[test]
fn should_respect_imported_module_order_when_selecting_pipe_last_imported_pipe_is_used() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictTemplates": false }), None, None);
    env.write(
        "test.ts",
        r#"
            import {Component, Pipe, NgModule} from '@angular/core';

            @Pipe({
              name: 'number',
              standalone: false,
            })
            class PipeA {
              transform() {}
            }

            @NgModule({
              declarations: [PipeA],
              exports: [PipeA]
            })
            class ModuleA {}

            @Pipe({
              name: 'number',
              standalone: false,
            })
            class PipeB {
              transform() {}
            }

            @NgModule({
              declarations: [PipeB],
              exports: [PipeB]
            })
            class ModuleB {}

            @Component({
              selector: 'app',
              template: '{{ count | number }}',
              standalone: false,
            })
            export class App {
              count = 0;
            }

            @NgModule({
              imports: [ModuleA, ModuleB],
              declarations: [App],
            })
            class ModuleC {}
          "#,
    );

    env.drive_main();

    let js_contents = trim(&env.get_contents("test.js"));
    assert!(js_contents.contains("dependencies: [PipeB]"), "{js_contents}");
}

#[test]
fn should_add_directives_and_components_from_declarations_at_the_end_of_the_list() {
    let mut env = setup_env();
    env.tsconfig(json!({}), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component, Directive, NgModule} from '@angular/core';

        @Directive({
          selector: '[dir]',
          standalone: false,
        })
        class DirectiveA {}

        @Component({
          selector: 'comp-a',
          template: '...',
          standalone: false,
        })
        class ComponentA {}

        @NgModule({
          declarations: [DirectiveA, ComponentA],
          exports: [DirectiveA, ComponentA]
        })
        class ModuleA {}

        @Directive({
          selector: '[dir]',
          standalone: false,
        })
        class DirectiveB {}

        @Component({
          selector: 'comp-b',
          template: '...',
          standalone: false,
        })
        export class ComponentB {}

        @Component({
          selector: 'app',
          template: `
            <div dir></div>
            <comp-a></comp-a>
            <comp-b></comp-b>
          `,
          standalone: false,
        })
        export class App {}

        @NgModule({
          imports: [ModuleA],
          declarations: [DirectiveB, ComponentB, App],
        })
        class ModuleB {}
      "#,
    );

    env.drive_main();

    let js_contents = trim(&env.get_contents("test.js"));
    assert!(
        js_contents.contains("dependencies: [DirectiveA, ComponentA, DirectiveB, ComponentB]"),
        "{js_contents}"
    );
}

#[test]
fn should_not_throw_but_issue_a_diagnostic_when_an_ngmodule_from_dts_references_non_existent_classes() {
    let mut env = setup_env();
    env.tsconfig_default();
    env.write(
        "test.ts",
        r#"
          import {NgModule} from '@angular/core';
          import {MyModule} from './lib';

          @NgModule({
            imports: [MyModule],
          })
          export class Mod {}
        "#,
    );
    env.write(
        "lib.d.ts",
        r#"
          import * as i0 from '@angular/core';
          import {InvalidRef} from 'other-lib';

          export declare class MyModule {
            static ɵmod: i0.ɵɵNgModuleDeclaration<Module, [], never, [typeof InvalidRef]>
          }
        "#,
    );

    let diagnostics = env.drive_diagnostics();
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(
        diagnostics[0].flatten_message(),
        "This import contains errors, which may affect components that depend on this NgModule."
    );
}

#[test]
fn should_respect_imported_module_order_while_processing_directives_and_components() {
    let mut env = setup_env();
    env.tsconfig(json!({}), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component, Directive, NgModule} from '@angular/core';

        @Directive({
          selector: '[dir]',
          standalone: false,
        })
        class DirectiveA {}

        @Component({
          selector: 'comp-a',
          template: '...',
          standalone: false,
        })
        class ComponentA {}

        @NgModule({
          declarations: [DirectiveA, ComponentA],
          exports: [DirectiveA, ComponentA]
        })
        class ModuleA {}

        @Directive({
          selector: '[dir]',
          standalone: false,
        })
        class DirectiveB {}

        @Component({
          selector: 'comp-b',
          template: '...',
          standalone: false,
        })
        class ComponentB {}

        @NgModule({
          declarations: [DirectiveB, ComponentB],
          exports: [DirectiveB, ComponentB]
        })
        class ModuleB {}

        @Component({
          selector: 'app',
          template: `
            <div dir></div>
            <comp-a></comp-a>
            <comp-b></comp-b>
          `,
          standalone: false,
        })
        export class App {}

        @NgModule({
          imports: [ModuleA, ModuleB],
          declarations: [App],
        })
        class ModuleC {}
      "#,
    );

    env.drive_main();

    let js_contents = trim(&env.get_contents("test.js"));
    assert!(
        js_contents.contains("dependencies: [DirectiveA, ComponentA, DirectiveB, ComponentB]"),
        "{js_contents}"
    );
}

#[test]
fn should_compile_components_with_a_template_url_in_a_different_root_dir() {
    let mut env = setup_env();
    env.tsconfig_with_ts_options(json!({}), json!({ "rootDirs": [".", "./extraRootDir"] }), &[]);
    env.write("extraRootDir/test.html", "<p>Hello World</p>");
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test-cmp',
          templateUrl: 'test.html',
          standalone: false,
        })
        export class TestCmp {}
    "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(js_contents.contains("Hello World"), "{js_contents}");
}

#[test]
fn should_compile_components_with_an_absolute_template_url_in_a_different_root_dir() {
    let mut env = setup_env();
    env.tsconfig_with_ts_options(json!({}), json!({ "rootDirs": [".", "./extraRootDir"] }), &[]);
    env.write("extraRootDir/test.html", "<p>Hello World</p>");
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test-cmp',
          templateUrl: '/test.html',
          standalone: false,
        })
        export class TestCmp {}
    "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(js_contents.contains("Hello World"), "{js_contents}");
}

#[test]
fn should_compile_components_with_style_urls() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test-cmp',
          styleUrls: ['./dir/style.css'],
          template: '',
          standalone: false,
        })
        export class TestCmp {}
    "#,
    );
    env.write("dir/style.css", ":host { background-color: blue; }");

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(js_contents.contains("background-color: blue"), "{js_contents}");
}

#[test]
fn should_compile_components_with_style_urls_with_fallback_to_css_extension() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test-cmp',
          styleUrls: ['./dir/style.scss'],
          template: '',
          standalone: false,
        })
        export class TestCmp {}
    "#,
    );
    env.write("dir/style.css", ":host { background-color: blue; }");

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(js_contents.contains("background-color: blue"), "{js_contents}");
}

#[test]
fn should_include_generic_type_in_directive_definition() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Directive, Input, NgModule} from '@angular/core';

        @Directive()
        export class TestBase {
          @Input() input: any;
        }
    "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(
        js_contents.contains(r#"i0.ɵɵdefineDirective({ type: TestBase, inputs: { input: "input" } });"#),
        "{js_contents}"
    );

    let dts_contents = trim(&env.get_contents("test.d.ts"));
    assert!(
        dts_contents.contains(
            r#"static ɵdir: i0.ɵɵDirectiveDeclaration<TestBase, never, never, { "input": { "alias": "input"; "required": false; }; }, {}, never, never, true, never>;"#
        ),
        "{dts_contents}"
    );
}

fn assert_error_undecorated_class_with_field(field_decorator_name: &str) {
    let mut env = setup_env();
    env.write(
        "test.ts",
        &format!(
            r#"
          import {{Component, {field_decorator_name}, NgModule}} from '@angular/core';

          export class SomeBaseClass {{
            // @ts-ignore
            @{field_decorator_name}() someMember: any;
          }}
        "#
        ),
    );

    let errors = env.drive_diagnostics();
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(
        trim(&errors[0].flatten_message()).contains(
            "Class is using Angular features but is not decorated. Please add an explicit Angular decorator."
        ),
        "{errors:#?}"
    );
}

fn assert_error_undecorated_class_with_lifecycle_hook(lifecycle_name: &str) {
    let mut env = setup_env();
    env.write(
        "test.ts",
        &format!(
            r#"
            import {{Component, NgModule}} from '@angular/core';

            export class SomeBaseClass {{
              {lifecycle_name}() {{
                // empty
              }}
            }}
          "#
        ),
    );

    let errors = env.drive_diagnostics();
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(
        trim(&errors[0].flatten_message()).contains(
            "Class is using Angular features but is not decorated. Please add an explicit Angular decorator."
        ),
        "{errors:#?}"
    );
}

#[test]
fn undecorated_class_should_error_if_input_has_been_discovered() {
    assert_error_undecorated_class_with_field("Input");
}
#[test]
fn undecorated_class_should_error_if_output_has_been_discovered() {
    assert_error_undecorated_class_with_field("Output");
}
#[test]
fn undecorated_class_should_error_if_view_child_has_been_discovered() {
    assert_error_undecorated_class_with_field("ViewChild");
}
#[test]
fn undecorated_class_should_error_if_view_children_has_been_discovered() {
    assert_error_undecorated_class_with_field("ViewChildren");
}
#[test]
fn undecorated_class_should_error_if_content_child_has_been_discovered() {
    assert_error_undecorated_class_with_field("ContentChildren");
}
#[test]
fn undecorated_class_should_error_if_host_binding_has_been_discovered() {
    assert_error_undecorated_class_with_field("HostBinding");
}
#[test]
fn undecorated_class_should_error_if_host_listener_has_been_discovered() {
    assert_error_undecorated_class_with_field("HostListener");
}
#[test]
fn undecorated_class_should_error_if_ng_on_changes_lifecycle_hook_has_been_discovered() {
    assert_error_undecorated_class_with_lifecycle_hook("ngOnChanges");
}
#[test]
fn undecorated_class_should_error_if_ng_on_init_lifecycle_hook_has_been_discovered() {
    assert_error_undecorated_class_with_lifecycle_hook("ngOnInit");
}
#[test]
fn undecorated_class_should_error_if_ng_on_destroy_lifecycle_hook_has_been_discovered() {
    assert_error_undecorated_class_with_lifecycle_hook("ngOnDestroy");
}
#[test]
fn undecorated_class_should_error_if_ng_do_check_lifecycle_hook_has_been_discovered() {
    assert_error_undecorated_class_with_lifecycle_hook("ngDoCheck");
}
#[test]
fn undecorated_class_should_error_if_ng_after_view_init_lifecycle_hook_has_been_discovered() {
    assert_error_undecorated_class_with_lifecycle_hook("ngAfterViewInit");
}
#[test]
fn undecorated_class_should_error_if_ng_after_view_checked_lifecycle_hook_has_been_discovered() {
    assert_error_undecorated_class_with_lifecycle_hook("ngAfterViewChecked");
}
#[test]
fn undecorated_class_should_error_if_ng_after_content_init_lifecycle_hook_has_been_discovered() {
    assert_error_undecorated_class_with_lifecycle_hook("ngAfterContentInit");
}
#[test]
fn undecorated_class_should_error_if_ng_after_content_checked_lifecycle_hook_has_been_discovered() {
    assert_error_undecorated_class_with_lifecycle_hook("ngAfterContentChecked");
}

#[test]
fn should_compile_ngmodules_without_errors() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component, NgModule} from '@angular/core';

        @Component({
          selector: 'test-cmp',
          template: 'this is a test',
          standalone: false,
        })
        export class TestCmp {}

        @NgModule({
          declarations: [TestCmp],
          bootstrap: [TestCmp],
        })
        export class TestModule {}
    "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(js_contents.contains("i0.ɵɵdefineNgModule({ type: TestModule, bootstrap: [TestCmp] });"));
    assert!(
        js_contents.contains(
            r#"function () { (typeof ngJitMode === "undefined" || ngJitMode) && i0.ɵɵsetNgModuleScope(TestModule, { declarations: [TestCmp] }); })();"#
        ),
        "{js_contents}"
    );
    assert!(
        js_contents.contains(
            "TestModule.ɵfac = function TestModule_Factory(__ngFactoryType__) { return new (__ngFactoryType__ || TestModule)(); }"
        )
    );
    assert!(js_contents.contains("i0.ɵɵdefineInjector({});"));

    let dts_contents = env.get_contents("test.d.ts");
    assert!(dts_contents.contains(
        r#"static ɵcmp: i0.ɵɵComponentDeclaration<TestCmp, "test-cmp", never, {}, {}, never, never, false, never>"#
    ));
    assert!(dts_contents.contains(
        "static ɵmod: i0.ɵɵNgModuleDeclaration<TestModule, [typeof TestCmp], never, never>"
    ));
    assert!(!dts_contents.contains("__decorate"));
}

#[test]
fn should_not_emit_a_set_ngmodule_scope_call_when_no_scope_metadata_is_present() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {NgModule} from '@angular/core';

        @NgModule({})
        export class TestModule {}
    "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(js_contents.contains("i0.ɵɵdefineNgModule({ type: TestModule });"));
    assert!(!js_contents.contains("ɵɵsetNgModuleScope(TestModule,"));
}

#[test]
fn should_emit_the_id_when_the_modules_id_is_a_string() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {NgModule} from '@angular/core';

        @NgModule({id: 'test'})
        export class TestModule {}
    "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(
        Regex::new(r#"i0\.ɵɵdefineNgModule\(\{ type: TestModule, id: ['"]test['"] \}\)"#)
            .unwrap()
            .is_match(&js_contents),
        "{js_contents}"
    );
}

#[test]
fn should_warn_when_an_ngmodule_id_is_defined_as_module_id_and_not_emit_it() {
    let mut env = setup_env();
    env.write(
        "index.d.ts",
        r#"
         declare const module = {id: string};
       "#,
    );
    env.write(
        "test.ts",
        r#"
         import {NgModule} from '@angular/core';

         @NgModule({id: module.id})
         export class TestModule {}
       "#,
    );

    let diags = env.drive_diagnostics();

    let js_contents = env.get_contents("test.js");
    assert!(js_contents.contains("i0.ɵɵdefineNgModule({ type: TestModule })"));
    assert!(!js_contents.contains("i0.ɵɵregisterNgModuleType"));

    assert_eq!(diags.len(), 1, "{diags:#?}");
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(diags[0].code, ng_error_code(ErrorCode::WarnNgModuleIdUnnecessary));
    assert_eq!(get_diagnostic_source_code(&diags[0]), "module.id");
}

#[test]
fn should_emit_a_side_effectful_registration_call_when_an_ngmodule_has_an_id() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {NgModule} from '@angular/core';

        @NgModule({id: 'test'})
        export class TestModule {}
    "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(
        Regex::new(r#"i0\.ɵɵregisterNgModuleType\(TestModule, ['"]test['"]\)"#)
            .unwrap()
            .is_match(&js_contents),
        "{js_contents}"
    );
}

#[test]
fn should_filter_out_directives_and_pipes_from_module_exports_in_the_injector_def() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
      import {NgModule} from '@angular/core';
      import {RouterComp, RouterModule} from '@angular/router';
      import {Dir, OtherDir, MyPipe, Comp} from './decls';

      @NgModule({
        declarations: [OtherDir],
        exports: [OtherDir],
      })
      export class OtherModule {}

      const EXPORTS = [Dir, MyPipe, Comp, OtherModule, OtherDir, RouterModule, RouterComp];

      @NgModule({
        declarations: [Dir, MyPipe, Comp],
        imports: [OtherModule, RouterModule.forRoot()],
        exports: [EXPORTS],
      })
      export class TestModule {}
    "#,
    );
    env.write(
        "decls.ts",
        r#"
      import {Component, Directive, Pipe} from '@angular/core';

      @Directive({
        selector: '[dir]',
        standalone: false,
      })
      export class Dir {}

      @Directive({
        selector: '[other]',
        standalone: false,
      })
      export class OtherDir {}

      @Pipe({
        name:'pipe',
        standalone: false,
      })
      export class MyPipe {}

      @Component({
        selector: 'test',
        template: '',
        standalone: false
      })
      export class Comp {}
    "#,
    );
    env.write(
        "node_modules/@angular/router/index.d.ts",
        r#"
      import {ɵɵComponentDeclaration, ModuleWithProviders, ɵɵNgModuleDeclaration} from '@angular/core';

      export declare class RouterComp {
        static ɵcmp: ɵɵComponentDeclaration<RouterComp, "lib-cmp", never, {}, {}, never>
      }

      export declare class RouterModule {
        static forRoot(): ModuleWithProviders<RouterModule>;
        static ɵmod: ɵɵNgModuleDeclaration<RouterModule, [typeof RouterComp], never, [typeof RouterComp]>;
      }
    "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(
        js_contents.contains(
            "TestModule.ɵfac = function TestModule_Factory(__ngFactoryType__) { return new (__ngFactoryType__ || TestModule)(); }"
        )
    );
    assert!(
        js_contents.contains(
            "i0.ɵɵdefineInjector({ imports: [OtherModule, RouterModule.forRoot(), OtherModule, RouterModule] });"
        ),
        "{js_contents}"
    );
}

#[test]
fn should_compile_ngmodules_with_services_without_errors() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component, NgModule} from '@angular/core';

        export class Token {}

        @NgModule({})
        export class OtherModule {}

        @Component({
          selector: 'test-cmp',
          template: 'this is a test',
          standalone: false,
        })
        export class TestCmp {}

        @NgModule({
          declarations: [TestCmp],
          providers: [{provide: Token, useValue: 'test'}],
          imports: [OtherModule],
        })
        export class TestModule {}
    "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(js_contents.contains("i0.ɵɵdefineNgModule({ type: TestModule });"));
    assert!(
        Regex::new(r#"TestModule\.ɵinj = /\*@__PURE__\*/ i0\.ɵɵdefineInjector\(\{ providers: \[\{ provide: Token, useValue: ['"]test['"] \}\], imports: \[OtherModule\] \}\);"#)
            .unwrap()
            .is_match(&js_contents),
        "{js_contents}"
    );
    let dts_contents = env.get_contents("test.d.ts");
    assert!(dts_contents.contains(
        "static ɵmod: i0.ɵɵNgModuleDeclaration<TestModule, [typeof TestCmp], [typeof OtherModule], never>"
    ));
    assert!(dts_contents.contains("static ɵinj: i0.ɵɵInjectorDeclaration"));
}

#[test]
fn should_compile_ngmodules_with_factory_providers_without_errors() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component, NgModule} from '@angular/core';

        export class Token {}

        @NgModule({})
        export class OtherModule {}

        @Component({
          selector: 'test-cmp',
          template: 'this is a test',
          standalone: false,
        })
        export class TestCmp {}

        @NgModule({
          declarations: [TestCmp],
          providers: [{provide: Token, useFactory: () => new Token()}],
          imports: [OtherModule],
        })
        export class TestModule {}
    "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(
        js_contents.contains(
            "TestModule.ɵinj = /*@__PURE__*/ i0.ɵɵdefineInjector({ providers: [{ provide: Token, useFactory: () => new Token() }], imports: [OtherModule] });"
        ),
        "{js_contents}"
    );
    let dts_contents = env.get_contents("test.d.ts");
    assert!(dts_contents.contains(
        "static ɵmod: i0.ɵɵNgModuleDeclaration<TestModule, [typeof TestCmp], [typeof OtherModule], never>"
    ));
}

#[test]
fn should_compile_ngmodules_with_factory_providers_and_deps_without_errors() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component, NgModule} from '@angular/core';

        export class Dep {}

        export class Token {
          constructor(dep: Dep) {}
        }

        @NgModule({})
        export class OtherModule {}

        @Component({
          selector: 'test-cmp',
          template: 'this is a test',
          standalone: false,
        })
        export class TestCmp {}

        @NgModule({
          declarations: [TestCmp],
          providers: [{provide: Token, useFactory: (dep: Dep) => new Token(dep), deps: [Dep]}],
          imports: [OtherModule],
        })
        export class TestModule {}
    "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(
        js_contents.contains(
            "TestModule.ɵinj = /*@__PURE__*/ i0.ɵɵdefineInjector({ providers: [{ provide: Token, useFactory: (dep) => new Token(dep), deps: [Dep] }], imports: [OtherModule] });"
        ),
        "{js_contents}"
    );
}

#[test]
fn should_compile_ngmodules_with_references_to_local_components() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
      import {NgModule} from '@angular/core';
      import {Foo} from './foo';

      @NgModule({
        declarations: [Foo],
      })
      export class FooModule {}
    "#,
    );
    env.write(
        "foo.ts",
        r#"
      import {Component} from '@angular/core';
      @Component({
        selector: 'foo',
        template: '',
        standalone: false,
      })
      export class Foo {}
    "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    let dts_contents = env.get_contents("test.d.ts");
    assert!(
        Regex::new(r#"import \{ Foo \} from ['"]\./foo['"];"#)
            .unwrap()
            .is_match(&js_contents),
        "{js_contents}"
    );
    assert!(
        !Regex::new(r#"as i[0-9] from "./foo""#)
            .unwrap()
            .is_match(&js_contents),
        "{js_contents}"
    );
    assert!(dts_contents.contains(r#"as i1 from "./foo";"#), "{dts_contents}");
}

#[test]
fn should_compile_ngmodules_with_references_to_absolute_components() {
    let mut env = setup_env();
    env.write(
        "tsconfig.json",
        &serde_json::to_string_pretty(&json!({
            "extends": "./tsconfig-base.json",
            "compilerOptions": {
                "paths": {
                    "foo": ["./shared/foo/index"]
                }
            }
        }))
        .unwrap(),
    );
    env.write(
        "test.ts",
        r#"
      import {NgModule} from '@angular/core';
      import {Foo} from 'foo';

      @NgModule({
        declarations: [Foo],
      })
      export class FooModule {}
    "#,
    );
    env.write(
        "shared/foo/index.ts",
        r#"
      import {Component} from '@angular/core';

      @Component({
        selector: 'foo',
        template: '',
        standalone: false,
      })
      export class Foo {
      }
    "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    let dts_contents = env.get_contents("test.d.ts");
    assert!(
        Regex::new(r#"import \{ Foo \} from ['"]foo['"];"#)
            .unwrap()
            .is_match(&js_contents),
        "{js_contents}"
    );
    assert!(
        !Regex::new(r#"as i[0-9] from "foo""#)
            .unwrap()
            .is_match(&js_contents),
        "{js_contents}"
    );
    assert!(dts_contents.contains(r#"as i1 from "foo";"#), "{dts_contents}");
}

#[test]
fn should_compile_ngmodules_with_references_to_forward_declared_bootstrap_components() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
      import {Component, forwardRef, NgModule} from '@angular/core';

      @NgModule({
        bootstrap: [forwardRef(() => Foo)],
      })
      export class FooModule {}

      @Component({
        selector: 'foo',
        template: 'foo',
        standalone: false,
      })
      export class Foo {}
    "#,
    );

    env.drive_main();
    assert!(env.get_contents("test.js").contains("bootstrap: () => [Foo]"));
}

#[test]
fn should_compile_ngmodules_with_references_to_forward_declared_directives() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
      import {Directive, forwardRef, NgModule} from '@angular/core';

      @NgModule({
        declarations: [forwardRef(() => Foo)],
      })
      export class FooModule {}

      @Directive({
        selector: 'foo',
        standalone: false,
      })
      export class Foo {}
    "#,
    );

    env.drive_main();
    assert!(env.get_contents("test.js").contains("declarations: () => [Foo]"));
}

#[test]
fn should_compile_ngmodules_with_references_to_forward_declared_imports() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
      import {forwardRef, NgModule} from '@angular/core';

      @NgModule({
        imports: [forwardRef(() => BarModule)],
      })
      export class FooModule {}

      @NgModule({})
      export class BarModule {}
    "#,
    );

    env.drive_main();
    assert!(env.get_contents("test.js").contains("imports: () => [BarModule]"));
}

#[test]
fn should_compile_ngmodules_with_references_to_forward_declared_exports() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
      import {forwardRef, NgModule} from '@angular/core';

      @NgModule({
        exports: [forwardRef(() => BarModule)],
      })
      export class FooModule {}

      @NgModule({})
      export class BarModule {}
    "#,
    );

    env.drive_main();
    assert!(env.get_contents("test.js").contains("exports: () => [BarModule]"));
}

#[test]
fn should_use_relative_import_for_forward_references_that_were_resolved_from_a_relative_file() {
    let mut env = setup_env();
    env.write(
        "dir.ts",
        r#"
          import {Directive, forwardRef} from '@angular/core';

          export const useFoo = forwardRef(() => Foo);

          @Directive({
            selector: 'foo',
            standalone: false,
          })
          export class Foo {}
          "#,
    );
    env.write(
        "test.ts",
        r#"
          import {NgModule} from '@angular/core';
          import {useFoo} from './dir';

          @NgModule({
            declarations: [useFoo],
          })
          export class FooModule {}
        "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(js_contents.contains(r#"import * as i1 from "./dir";"#), "{js_contents}");
    assert!(js_contents.contains("declarations: [i1.Foo]"), "{js_contents}");
}

#[test]
fn should_use_absolute_import_for_forward_references_that_were_resolved_from_an_absolute_file() {
    let mut env = setup_env();
    env.write(
        "tsconfig.json",
        &serde_json::to_string_pretty(&json!({
            "extends": "./tsconfig-base.json",
            "compilerOptions": {
                "paths": {
                    "dir": ["./dir.ts"]
                }
            }
        }))
        .unwrap(),
    );
    env.write(
        "dir.ts",
        r#"
          import {Directive, forwardRef} from '@angular/core';

          export const useFoo = forwardRef(() => Foo);

          @Directive({
            selector: 'foo',
            standalone: false,
          })
          export class Foo {}
          "#,
    );
    env.write(
        "test.ts",
        r#"
          import {forwardRef, NgModule} from '@angular/core';
          import {useFoo} from 'dir';

          @NgModule({
            declarations: [useFoo],
          })
          export class FooModule {}
        "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(js_contents.contains(r#"import * as i1 from "dir";"#), "{js_contents}");
    assert!(js_contents.contains("declarations: [i1.Foo]"), "{js_contents}");
}
