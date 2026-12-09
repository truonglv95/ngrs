//! 1:1 Conformance tests for `@angular/compiler-cli/test/ngtsc/ngtsc_spec.ts`.

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use ngrs_ngtsc::core::typescript_support::{
    restore_type_script_version_for_testing, set_type_script_version_for_testing,
};
use ngrs_ngtsc::core::{CustomTsTransformer, NgCustomTransformers};
use ngrs_ngtsc::diagnostics::{
    ERROR_DETAILS_PAGE_BASE_URL, ErrorCode, NgDiagnosticCategory, ng_error_code,
};
use serde_json::json;

use crate::env::{NgtscTestEnvironment, Regex, get_diagnostic_source_code, trim};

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
fn should_not_wrap_signal_query_predicates_in_forward_ref_for_components_marked_as_jit_true() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component, contentChild, contentChildren, forwardRef, viewChild, viewChildren} from '@angular/core';

        @Component({selector: 'child', template: ''})
        export class ChildComponent {}

        @Component({
          template: '<child />',
          imports: [ChildComponent],
          jit: true,
        })
        export class JitHostComponent {
          child = viewChild.required(ChildComponent);
          children = viewChildren(ChildComponent);
          projected = contentChild(ChildComponent);
          projectedAll = contentChildren(ChildComponent);
          explicitForward = viewChild(forwardRef(() => ChildComponent));
        }
      "#,
    );

    env.drive_main();

    let js = trim(&env.get_contents("test.js"));
    assert!(
        js.contains("child: [{ type: i0.ViewChild, args: [ChildComponent,"),
        "{js}"
    );
    assert!(
        js.contains("children: [{ type: i0.ViewChildren, args: [ChildComponent,"),
        "{js}"
    );
    assert!(
        js.contains("projected: [{ type: i0.ContentChild, args: [ChildComponent,"),
        "{js}"
    );
    assert!(
        js.contains("projectedAll: [{ type: i0.ContentChildren, args: [ChildComponent,"),
        "{js}"
    );
    assert!(
        js.contains("explicitForward: [{ type: i0.ViewChild, args: [forwardRef(() => ChildComponent),"),
        "{js}"
    );
    assert_eq!(
        js.matches("forwardRef(() => ChildComponent)").count(),
        2,
        "{js}"
    );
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


fn verify_thrown_error(env: &mut NgtscTestEnvironment, code: ErrorCode, error_message: &str) {
    let errors = env.drive_diagnostics();
    assert_eq!(errors.len(), 1, "Expected 1 error, got: {errors:#?}");
    assert_eq!(errors[0].code, ng_error_code(code), "Diagnostics: {errors:#?}");
    let text = trim(&errors[0].flatten_message());
    assert!(
        text.contains(error_message),
        "Expected error message containing `{error_message}`, got `{text}`"
    );
}

#[test]
fn should_compile_pipes_without_errors() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Pipe} from '@angular/core';

        @Pipe({
          name: 'test-pipe',
          pure: false,
          standalone: false,
        })
        export class TestPipe {}
    "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    let dts_contents = env.get_contents("test.d.ts");
    assert!(js_contents.contains(
        r#"TestPipe.ɵpipe = /*@__PURE__*/ i0.ɵɵdefinePipe({ name: "test-pipe", type: TestPipe, pure: false, standalone: false })"#
    ));
    assert!(js_contents.contains(
        "TestPipe.ɵfac = function TestPipe_Factory(__ngFactoryType__) { return new (__ngFactoryType__ || TestPipe)(); }"
    ));
    assert!(dts_contents.contains(r#"static ɵpipe: i0.ɵɵPipeDeclaration<TestPipe, "test-pipe", false>;"#));
    assert!(dts_contents.contains("static ɵfac: i0.ɵɵFactoryDeclaration<TestPipe, never>;"));
}

#[test]
fn should_compile_pure_pipes_without_errors() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Pipe} from '@angular/core';

        @Pipe({
          name: 'test-pipe',
          standalone: false,
        })
        export class TestPipe {}
    "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    let dts_contents = env.get_contents("test.d.ts");
    assert!(js_contents.contains(
        r#"TestPipe.ɵpipe = /*@__PURE__*/ i0.ɵɵdefinePipe({ name: "test-pipe", type: TestPipe, pure: true, standalone: false })"#
    ));
    assert!(dts_contents.contains(r#"static ɵpipe: i0.ɵɵPipeDeclaration<TestPipe, "test-pipe", false>;"#));
    assert!(dts_contents.contains("static ɵfac: i0.ɵɵFactoryDeclaration<TestPipe, never>;"));
}

#[test]
fn should_compile_pipes_with_dependencies() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Pipe} from '@angular/core';

        export class Dep {}

        @Pipe({
          name: 'test-pipe',
          pure: false,
          standalone: false,
        })
        export class TestPipe {
          constructor(dep: Dep) {}
        }
    "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(
        js_contents.contains("return new (__ngFactoryType__ || TestPipe)(i0.ɵɵdirectiveInject(Dep, 16));"),
        "{js_contents}"
    );
}

#[test]
fn should_compile_pipes_with_generic_types() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Pipe} from '@angular/core';

        @Pipe({
          name: 'test-pipe',
          standalone: false,
        })
        export class TestPipe<T> {}
    "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(js_contents.contains("TestPipe.ɵpipe ="));
    let dts_contents = env.get_contents("test.d.ts");
    assert!(dts_contents.contains(r#"static ɵpipe: i0.ɵɵPipeDeclaration<TestPipe<any>, "test-pipe", false>;"#));
    assert!(dts_contents.contains("static ɵfac: i0.ɵɵFactoryDeclaration<TestPipe<any>, never>;"));
}

#[test]
fn should_include_pipes_in_ngmodule_scopes() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component, NgModule, Pipe} from '@angular/core';

        @Pipe({
          name: 'test',
          standalone: false,
        })
        export class TestPipe {
          transform(arg: unknown) {}
        }

        @Component({
          selector: 'test-cmp',
          template: '{{value | test}}',
          standalone: false,
        })
        export class TestCmp {
          value = '';
        }

        @NgModule({declarations: [TestPipe, TestCmp]})
        export class TestModule {}
    "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(js_contents.contains("dependencies: [TestPipe]"));
    let dts_contents = env.get_contents("test.d.ts");
    assert!(dts_contents.contains(
        "i0.ɵɵNgModuleDeclaration<TestModule, [typeof TestPipe, typeof TestCmp], never, never>"
    ));
}

#[test]
fn should_report_diagnostic_on_the_exact_element_in_the_imports_array() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, Directive} from '@angular/core';

          @Directive({selector: '[hello]'})
          export class HelloDir {}

          const someVar = {} as any;
          const tuple = [() => {}] as const;

          @Component({
            template: '<div hello></div>',
            imports: [
              someVar,
              HelloDir,
              'invalid',
              tuple,
            ]
          })
          export class TestCmp {}
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 3, "{diags:#?}");

    let msg0 = diags[0].flatten_message();
    assert_eq!(get_diagnostic_source_code(&diags[0]), "someVar");
    assert!(msg0.contains("'imports' must be an array of components, directives, pipes, or NgModules."));
    assert!(msg0.contains("Value is of type '{}'"), "{msg0}");

    let msg1 = diags[1].flatten_message();
    assert_eq!(get_diagnostic_source_code(&diags[1]), "'invalid'");
    assert!(msg1.contains("'imports' must be an array of components, directives, pipes, or NgModules."));
    assert!(msg1.contains("Value is of type 'string'"), "{msg1}");

    let msg2 = diags[2].flatten_message();
    assert_eq!(get_diagnostic_source_code(&diags[2]), "tuple");
    assert!(msg2.contains("'imports' must be an array of components, directives, pipes, or NgModules."));
    assert!(msg2.contains("Value is of type '[(not statically analyzable)]'."), "{msg2}");
}

#[test]
fn should_report_imports_diagnostic_for_declaration_file_in_original_expression() {
    let mut env = setup_env();
    env.write(
        "node_modules/external/index.d.ts",
        r#"
        export declare const UNRESOLVED_ITEM: readonly [unresolved];
      "#,
    );
    env.write(
        "test.ts",
        r#"
          import {Component, Directive} from '@angular/core';
          import {UNRESOLVED_ITEM as Unresolved} from 'external';

          @Directive({selector: '[hello]'})
          export class HelloDir {}

          @Component({
            template: '<div hello></div>',
            imports: [
              [Unresolved],
              HelloDir,
            ]
          })
          export class TestCmp {}
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "{diags:#?}");
    assert!(diags[0].file.unwrap().file_name().contains("test.ts"));
    assert_eq!(get_diagnostic_source_code(&diags[0]), "Unresolved");
    let message = diags[0].flatten_message();
    assert!(message.contains("'imports' must be an array of components, directives, pipes, or NgModules."));
    assert!(message.contains("Value is of type '[(not statically analyzable)]'."), "{message}");
}

#[test]
fn empty_and_missing_selectors_should_use_default_selector_for_components_when_no_selector_present() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          template: '...',
          standalone: false,
        })
        export class TestCmp {}
      "#,
    );

    env.drive_main();
    assert!(env.get_contents("test.js").contains(r#"selectors: [["ng-component"]]"#));
}

#[test]
fn empty_and_missing_selectors_should_use_default_selector_for_components_with_empty_string_selector() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: '',
          template: '...',
          standalone: false,
        })
        export class TestCmp {}
      "#,
    );

    env.drive_main();
    assert!(env.get_contents("test.js").contains(r#"selectors: [["ng-component"]]"#));
}

#[test]
fn empty_and_missing_selectors_should_allow_directives_with_no_selector_that_are_not_in_ngmodules() {
    let mut env = setup_env();
    env.write(
        "main.ts",
        r#"
          import {Directive} from '@angular/core';

          @Directive({})
          export class BaseDir {}

          @Directive({})
          export abstract class AbstractBaseDir {}

          @Directive()
          export abstract class EmptyDir {}

          @Directive({
            inputs: ['a', 'b'],
            standalone: false,
          })
          export class TestDirWithInputs {}
        "#,
    );
    assert!(env.drive_diagnostics().is_empty());
}

#[test]
fn empty_and_missing_selectors_should_be_able_to_use_abstract_directive_in_other_compilation_units() {
    let mut env = setup_env();
    env.write(
        "tsconfig.json",
        &serde_json::to_string_pretty(&json!({
            "extends": "./tsconfig-base.json",
            "compilerOptions": { "rootDir": ".", "outDir": "../node_modules/lib1_built" }
        }))
        .unwrap(),
    );
    env.write(
        "index.ts",
        r#"
          import {Directive} from '@angular/core';

          @Directive()
          export class BaseClass {}
        "#,
    );

    assert!(env.drive_diagnostics().is_empty());

    env.tsconfig_default();
    env.write(
        "index.ts",
        r#"
          import {NgModule, Directive} from '@angular/core';
          import {BaseClass} from 'lib1_built';

          @Directive({
            selector: 'my-dir',
            standalone: false,
          })
          export class MyDirective extends BaseClass {}

          @NgModule({declarations: [MyDirective]})
          export class AppModule {}
        "#,
    );

    assert!(env.drive_diagnostics().is_empty());
}

#[test]
fn empty_and_missing_selectors_should_not_allow_directives_with_no_selector_that_are_in_ngmodules() {
    let mut env = setup_env();
    env.write(
        "main.ts",
        r#"
          import {Directive, NgModule} from '@angular/core';

          @Directive({
            standalone: false,
          })
          export class BaseDir {}

          @NgModule({
            declarations: [BaseDir],
          })
          export class MyModule {}
        "#,
    );
    let errors = env.drive_diagnostics();
    assert!(
        trim(&errors[0].flatten_message()).contains("Directive BaseDir has no selector, please add it!"),
        "{errors:#?}"
    );
}

#[test]
fn empty_and_missing_selectors_should_throw_if_directive_selector_is_an_empty_string() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Directive} from '@angular/core';

        @Directive({
          selector: '',
          standalone: false,
        })
        export class TestDir {}
      "#,
    );
    let errors = env.drive_diagnostics();
    assert!(
        trim(&errors[0].flatten_message()).contains("Directive TestDir has no selector, please add it!"),
        "{errors:#?}"
    );
}

#[test]
fn error_handling_should_throw_if_invalid_arguments_are_provided_in_ngmodule() {
    let mut env = setup_env();
    env.tsconfig(json!({}), None, None);
    env.write(
        "test.ts",
        r#"
          import {NgModule} from '@angular/core';

          // @ts-ignore
          @NgModule('invalidNgModuleArgumentType')
          export class MyModule {}
        "#,
    );
    verify_thrown_error(
        &mut env,
        ErrorCode::DecoratorArgNotLiteral,
        "@NgModule argument must be an object literal",
    );
}

#[test]
fn error_handling_should_throw_if_multiple_query_decorators_are_used_on_the_same_field() {
    let mut env = setup_env();
    env.tsconfig(json!({}), None, None);
    env.write(
        "test.ts",
        r#"
          import {Component, ContentChild} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template: '...'
          })
          export class TestCmp {
            @ContentChild('bar', {static: true})
            @ContentChild('foo')
            foo: any;
          }
        "#,
    );
    verify_thrown_error(
        &mut env,
        ErrorCode::DecoratorCollision,
        "Cannot combine multiple query decorators.",
    );
}

fn check_query_decorator_errors(decorator: &str) {
    {
        let mut env = setup_env();
        env.tsconfig(json!({}), None, None);
        env.write(
            "test.ts",
            &format!(
                r#"
              import {{Component, {decorator}, Input}} from '@angular/core';

              @Component({{
                selector: 'test-cmp',
                template: '<ng-content></ng-content>'
              }})
              export class TestCmp {{
                @Input() @{decorator}('foo') foo: any;
              }}
            "#
            ),
        );
        verify_thrown_error(
            &mut env,
            ErrorCode::DecoratorCollision,
            "Cannot combine @Input decorators with query decorators",
        );
    }
    {
        let mut env = setup_env();
        env.tsconfig(json!({}), None, None);
        env.write(
            "test.ts",
            &format!(
                r#"
            import {{Component, {decorator}, Input}} from '@angular/core';

            @Component({{
              selector: 'test-cmp',
              template: '...'
            }})
            export class TestCmp {{
              // @ts-ignore
              @{decorator}('foo', 'invalidOptionsArgumentType') foo: any;
            }}
          "#
            ),
        );
        verify_thrown_error(
            &mut env,
            ErrorCode::DecoratorArgNotLiteral,
            &format!("@{decorator} options must be an object literal"),
        );
    }
    {
        let mut env = setup_env();
        env.tsconfig(json!({}), None, None);
        env.write(
            "test.ts",
            &format!(
                r#"
            import {{Component, {decorator}}} from '@angular/core';

            @Component({{
              selector: 'test-cmp',
              template: '...'
            }})
            export class TestCmp {{
              @{decorator}('foo')
              private someFn() {{}}
            }}
          "#
            ),
        );
        verify_thrown_error(
            &mut env,
            ErrorCode::DecoratorUnexpected,
            "Query decorator must go on a property-type member",
        );
    }
    {
        let mut env = setup_env();
        env.tsconfig(json!({}), None, None);
        env.write(
            "test.ts",
            &format!(
                r#"
            import {{Component, {decorator}}} from '@angular/core';

            @Component({{
              selector: 'test-cmp',
              template: '...'
            }})
            export class TestCmp {{
              // @ts-ignore
              @{decorator}('foo', {{}}, 'invalid-extra-arg') foo: any;
            }}
          "#
            ),
        );
        verify_thrown_error(
            &mut env,
            ErrorCode::DecoratorArityWrong,
            &format!("@{decorator} has too many arguments"),
        );
    }
    {
        let mut env = setup_env();
        env.tsconfig(json!({}), None, None);
        env.write(
            "test.ts",
            &format!(
                r#"
            import {{Component, {decorator}}} from '@angular/core';

            @Component({{
              selector: 'test-cmp',
              template: '...'
            }})
            export class TestCmp {{
              // @ts-ignore
              @{decorator}({{'invalid-predicate-type': true}}) foo: any;
            }}
          "#
            ),
        );
        verify_thrown_error(
            &mut env,
            ErrorCode::ValueHasWrongType,
            &format!("@{decorator} predicate cannot be interpreted"),
        );
    }
    {
        let mut env = setup_env();
        env.tsconfig(json!({}), None, None);
        env.write(
            "test.ts",
            &format!(
                r#"
            import {{Component, {decorator}}} from '@angular/core';

            @Component({{
              selector: 'test-cmp',
              template: '...'
            }})
            export class TestCmp {{
              // @ts-ignore
              @{decorator}(['predicate-a', {{'invalid-predicate-type': true}}]) foo: any;
            }}
          "#
            ),
        );
        verify_thrown_error(
            &mut env,
            ErrorCode::ValueHasWrongType,
            &format!("Failed to resolve @{decorator} predicate at position 1 to a string"),
        );
    }
}

#[test]
fn error_handling_query_decorator_errors_view_child() {
    check_query_decorator_errors("ViewChild");
}
#[test]
fn error_handling_query_decorator_errors_view_children() {
    check_query_decorator_errors("ViewChildren");
}
#[test]
fn error_handling_query_decorator_errors_content_child() {
    check_query_decorator_errors("ContentChild");
}
#[test]
fn error_handling_query_decorator_errors_content_children() {
    check_query_decorator_errors("ContentChildren");
}

#[test]
fn error_handling_should_throw_error_if_directive_inputs_has_wrong_type() {
    let mut env = setup_env();
    env.tsconfig(json!({}), None, None);
    env.write(
        "test.ts",
        r#"
          import {Directive} from '@angular/core';

          @Directive({
            selector: 'test-dir',
            // @ts-ignore
            inputs: 'invalid-field-type',
          })
          export class TestDir {}
        "#,
    );
    verify_thrown_error(
        &mut env,
        ErrorCode::ValueHasWrongType,
        "Failed to resolve @Directive.inputs to an array Value is of type 'string'.",
    );
}

#[test]
fn error_handling_should_throw_if_decorator_input_is_declared_on_static_member() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Directive, Input} from '@angular/core';

          @Directive()
          export class TestDir {
            @Input() static someInput: string = '';
          }
        "#,
    );
    let diagnostics = env.drive_diagnostics();
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(
        diagnostics[0].flatten_message(),
        r#"Input "someInput" is incorrectly declared as static member of "TestDir"."#
    );
}

#[test]
fn error_handling_should_throw_error_if_directive_outputs_has_wrong_type() {
    let mut env = setup_env();
    env.tsconfig(json!({}), None, None);
    env.write(
        "test.ts",
        r#"
          import {Directive} from '@angular/core';

          @Directive({
            selector: 'test-dir',
            // @ts-ignore
            outputs: 'invalid-field-type',
          })
          export class TestDir {}
        "#,
    );
    verify_thrown_error(
        &mut env,
        ErrorCode::ValueHasWrongType,
        "Failed to resolve @Directive.outputs to a string array",
    );
}

#[test]
fn error_handling_should_throw_if_descendants_field_of_content_child_options_has_wrong_type() {
    for decorator in ["ContentChild", "ContentChildren"] {
        let mut env = setup_env();
        env.tsconfig(json!({}), None, None);
        env.write(
            "test.ts",
            &format!(
                r#"
              import {{Component, {decorator}}} from '@angular/core';

              @Component({{
                selector: 'test-cmp',
                template: '...'
              }})
              export class TestCmp {{
                // @ts-ignore
                @{decorator}('foo', {{descendants: 'invalid'}}) foo: any;
              }}
            "#
            ),
        );
        verify_thrown_error(
            &mut env,
            ErrorCode::ValueHasWrongType,
            &format!("@{decorator} options.descendants must be a boolean"),
        );
    }
}

#[test]
fn error_handling_input_and_output_decorator_argument_type_and_arity() {
    for decorator in ["Input", "Output"] {
        {
            let mut env = setup_env();
            env.tsconfig(json!({}), None, None);
            env.write(
                "test.ts",
                &format!(
                    r#"
            import {{Component, {decorator}}} from '@angular/core';

            @Component({{
              selector: 'test-cmp',
              template: '...'
            }})
            export class TestCmp {{
              // @ts-ignore
              @{decorator}(['invalid-arg-type']) foo: any;
            }}
          "#
                ),
            );
            verify_thrown_error(
                &mut env,
                ErrorCode::ValueHasWrongType,
                &format!("@{decorator} decorator argument must resolve to a string"),
            );
        }
        {
            let mut env = setup_env();
            env.tsconfig(json!({}), None, None);
            env.write(
                "test.ts",
                &format!(
                    r#"
            import {{Component, {decorator}}} from '@angular/core';

            @Component({{
              selector: 'test-cmp',
              template: '...'
            }})
            export class TestCmp {{
              // @ts-ignore
              @{decorator}('name', 'invalid-extra-arg') foo: any;
            }}
          "#
                ),
            );
            verify_thrown_error(
                &mut env,
                ErrorCode::DecoratorArityWrong,
                &format!("@{decorator} can have at most one argument, got 2 argument(s)"),
            );
        }
    }
}

#[test]
fn error_handling_should_throw_error_if_host_binding_decorator_argument_has_unsupported_type() {
    let mut env = setup_env();
    env.tsconfig(json!({}), None, None);
    env.write(
        "test.ts",
        r#"
          import {Component, HostBinding} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template: '...'
          })
          export class TestCmp {
            // @ts-ignore
            @HostBinding(['invalid-arg-type']) foo: any;
          }
        "#,
    );
    verify_thrown_error(
        &mut env,
        ErrorCode::ValueHasWrongType,
        "@HostBinding's argument must be a string",
    );
}

#[test]
fn error_handling_should_throw_error_if_host_binding_decorator_has_too_many_arguments() {
    let mut env = setup_env();
    env.tsconfig(json!({}), None, None);
    env.write(
        "test.ts",
        r#"
          import {Component, HostBinding} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template: '...'
          })
          export class TestCmp {
            // @ts-ignore
            @HostBinding('name', 'invalid-extra-arg') foo: any;
          }
        "#,
    );
    verify_thrown_error(
        &mut env,
        ErrorCode::DecoratorArityWrong,
        "@HostBinding can have at most one argument",
    );
}

#[test]
fn error_handling_should_throw_error_if_directive_host_field_has_wrong_type() {
    let mut env = setup_env();
    env.tsconfig(json!({}), None, None);
    env.write(
        "test.ts",
        r#"
          import {Directive} from '@angular/core';

          @Directive({
            selector: 'test-dir',
            // @ts-ignore
            host: 'invalid-host-type'
          })
          export class TestDir {}
        "#,
    );
    verify_thrown_error(
        &mut env,
        ErrorCode::ValueHasWrongType,
        "Decorator host metadata must be an object",
    );
}

#[test]
fn error_handling_should_throw_error_if_directive_host_field_is_an_object_with_values_that_have_wrong_types() {
    let mut env = setup_env();
    env.tsconfig(json!({}), None, None);
    env.write(
        "test.ts",
        r#"
              import {Directive} from '@angular/core';

              @Directive({
                selector: 'test-dir',
                // @ts-ignore
                host: {'key': ['invalid-host-value']}
              })
              export class TestDir {}
            "#,
    );
    verify_thrown_error(
        &mut env,
        ErrorCode::ValueHasWrongType,
        "Decorator host metadata must be a string -> string object, but found unparseable value",
    );
}

#[test]
fn error_handling_should_report_a_diagnostic_instead_of_crashing_when_a_host_property_binding_has_a_non_static_value() {
    let mut env = setup_env();
    env.tsconfig(json!({}), None, None);
    env.write(
        "test.ts",
        r#"
              import {Directive} from '@angular/core';

              declare function getValue(): string;

              @Directive({
                selector: 'test-dir',
                host: {'[class.foo]': getValue()}
              })
              export class TestDir {}
            "#,
    );
    verify_thrown_error(
        &mut env,
        ErrorCode::HostBindingParseError,
        "Property binding must be string",
    );
}

#[test]
fn error_handling_should_throw_error_if_directive_queries_field_has_wrong_type() {
    let mut env = setup_env();
    env.tsconfig(json!({}), None, None);
    env.write(
        "test.ts",
        r#"
          import {Directive} from '@angular/core';

          @Directive({
            selector: 'test-dir',
            // @ts-ignore
            queries: 'invalid-queries-type'
          })
          export class TestDir {}
        "#,
    );
    verify_thrown_error(
        &mut env,
        ErrorCode::ValueHasWrongType,
        "Decorator queries metadata must be an object",
    );
}

#[test]
fn error_handling_should_throw_error_if_directive_queries_object_has_incorrect_values() {
    let mut env = setup_env();
    env.tsconfig(json!({}), None, None);
    env.write(
        "test.ts",
        r#"
          import {Directive} from '@angular/core';

          @Directive({
            selector: 'test-dir',
            queries: {
              myViewQuery: 'invalid-query-type'
            }
          })
          export class TestDir {}
        "#,
    );
    verify_thrown_error(
        &mut env,
        ErrorCode::ValueHasWrongType,
        "Decorator query metadata must be an instance of a query type",
    );
}

#[test]
fn error_handling_should_throw_error_if_directive_queries_object_has_incorrect_values_refs_to_other_decorators() {
    let mut env = setup_env();
    env.tsconfig(json!({}), None, None);
    env.write(
        "test.ts",
        r#"
              import {Directive, Input} from '@angular/core';

              @Directive({
                selector: 'test-dir',
                queries: {
                  myViewQuery: new Input()
                }
              })
              export class TestDir {}
            "#,
    );
    verify_thrown_error(
        &mut env,
        ErrorCode::ValueHasWrongType,
        "Decorator query metadata must be an instance of a query type",
    );
}

#[test]
fn error_handling_should_throw_error_if_injectable_has_incorrect_argument() {
    let mut env = setup_env();
    env.tsconfig(json!({}), None, None);
    env.write(
        "test.ts",
        r#"
          import {Injectable} from '@angular/core';

          // @ts-ignore
          @Injectable('invalid')
          export class TestProvider {}
        "#,
    );
    verify_thrown_error(
        &mut env,
        ErrorCode::DecoratorArgNotLiteral,
        "@Injectable argument must be an object literal",
    );
}

#[test]
fn error_handling_should_produce_a_diagnostic_if_the_transform_value_is_not_a_function() {
    let mut env = setup_env();
    env.write(
        "/test.ts",
        r#"
          import {Directive, Input} from '@angular/core';

          const NOT_A_FUNCTION: any = null!;

          @Directive({selector: '[dir]'})
          export class Dir {
            @Input({transform: NOT_A_FUNCTION}) value!: number;
          }
        "#,
    );
    verify_thrown_error(
        &mut env,
        ErrorCode::ValueHasWrongType,
        "Input transform must be a function",
    );
}

#[test]
fn error_handling_should_produce_a_diagnostic_if_the_transform_value_in_the_inputs_array_is_not_a_function() {
    let mut env = setup_env();
    env.write(
        "/test.ts",
        r#"
          import {Directive, Input} from '@angular/core';

          const NOT_A_FUNCTION: any = null!;

          @Directive({
            selector: '[dir]',
            inputs: [{
              name: 'value',
              transform: NOT_A_FUNCTION
            }]
          })
          export class Dir {
            value!: number;
          }
        "#,
    );
    verify_thrown_error(
        &mut env,
        ErrorCode::ValueHasWrongType,
        "Transform of value at position 0 of @Directive.inputs array must be a function Value is of type 'null'.",
    );
}

#[test]
fn error_handling_should_produce_a_diagnostic_if_the_transform_function_first_parameter_has_no_type() {
    let mut env = setup_env();
    env.tsconfig_with_ts_options(json!({}), json!({ "noImplicitAny": false }), &[]);
    env.write(
        "/test.ts",
        r#"
              import {Directive, Input} from '@angular/core';

              @Directive({selector: '[dir]'})
              export class Dir {
                @Input({transform: (val) => 1}) value!: number;
              }
            "#,
    );
    verify_thrown_error(
        &mut env,
        ErrorCode::ValueHasWrongType,
        "Input transform function first parameter must have a type",
    );
}

#[test]
fn error_handling_should_produce_a_diagnostic_if_the_transform_function_is_generic() {
    let mut env = setup_env();
    env.write(
        "/test.ts",
        r#"
          import {Directive, Input} from '@angular/core';

          @Directive({selector: '[dir]'})
          export class Dir {
            @Input({transform: <T>(val: T) => 1}) value!: number;
          }
        "#,
    );
    verify_thrown_error(
        &mut env,
        ErrorCode::ValueHasWrongType,
        "Input transform function cannot be generic",
    );
}

#[test]
fn error_handling_should_produce_a_diagnostic_if_there_is_a_conflicting_coercion_member() {
    let mut env = setup_env();
    env.write(
        "/test.ts",
        r#"
          import {Directive, Input} from '@angular/core';

          @Directive({selector: '[dir]'})
          export class Dir {
            @Input({transform: (val: string) => 1}) value!: number;

            static ngAcceptInputType_value: boolean;
          }
        "#,
    );
    verify_thrown_error(
        &mut env,
        ErrorCode::ConflictingInputTransform,
        "Class cannot have both a transform function on Input value and a static member called ngAcceptInputType_value",
    );
}

#[test]
fn error_handling_should_produce_a_diagnostic_if_the_transform_function_type_cannot_be_referenced_from_the_source_file() {
    let mut env = setup_env();
    env.write(
        "/util.ts",
        r#"
            interface InternalType {
              foo: boolean;
            }

            export function toNumber(val: InternalType) { return 1; }
          "#,
    );
    env.write(
        "/test.ts",
        r#"
            import {Directive, Input} from '@angular/core';
            import {toNumber} from './util';

            @Directive({selector: '[dir]'})
            export class Dir {
              @Input({transform: toNumber}) value!: number;
            }
          "#,
    );
    verify_thrown_error(
        &mut env,
        ErrorCode::ImportGenerationFailure,
        "Unable to import type InternalType.",
    );
}

#[test]
fn error_handling_should_produce_a_diagnostic_if_a_sub_type_of_the_transform_function_cannot_be_referenced() {
    let mut env = setup_env();
    env.write(
        "/util.ts",
        r#"
              interface InternalType {
                foo: boolean;
              }

              export function toNumber(val: {value: InternalType}) { return 1; }
            "#,
    );
    env.write(
        "/test.ts",
        r#"
              import {Directive, Input} from '@angular/core';
              import {toNumber} from './util';

              @Directive({selector: '[dir]'})
              export class Dir {
                @Input({transform: toNumber}) value!: number;
              }
            "#,
    );
    verify_thrown_error(
        &mut env,
        ErrorCode::ImportGenerationFailure,
        "Unable to import type InternalType.",
    );
}

#[test]
fn error_handling_should_produce_a_diagnostic_if_a_generic_parameter_of_the_transform_function_cannot_be_referenced() {
    let mut env = setup_env();
    env.write(
        "/util.ts",
        r#"
              export interface GenericWrapper<T> {
                value: T;
              }

              interface InternalType {
                foo: boolean;
              }

              export function toNumber(val: GenericWrapper<InternalType>) { return 1; }
            "#,
    );
    env.write(
        "/test.ts",
        r#"
              import {Directive, Input} from '@angular/core';
              import {toNumber} from './util';

              @Directive({selector: '[dir]'})
              export class Dir {
                @Input({transform: toNumber}) value!: number;
              }
            "#,
    );
    verify_thrown_error(
        &mut env,
        ErrorCode::ImportGenerationFailure,
        "Unable to import type InternalType.",
    );
}

#[test]
fn error_handling_should_produce_a_diagnostic_if_transform_type_is_not_exported() {
    let mut env = setup_env();
    env.write(
        "/test.ts",
        r#"
          import {Directive, Input} from '@angular/core';

          interface InternalType {
            foo: boolean;
          }

          @Directive({selector: '[dir]'})
          export class Dir {
            @Input({transform: (val: InternalType) => 1}) val!: number;
          }
        "#,
    );
    verify_thrown_error(
        &mut env,
        ErrorCode::SymbolNotExported,
        "Symbol must be exported in order to be used as the type of an Input transform function",
    );
}

#[test]
fn error_handling_should_produce_a_diagnostic_if_the_transform_value_is_a_call_expression() {
    let mut env = setup_env();
    env.write(
        "/test.ts",
        r#"
          import {Directive, Input} from '@angular/core';

          function createTransform(outerValue: number) {
            return (innerValue: string) => outerValue;
          }

          @Directive({selector: '[dir]'})
          export class Dir {
            @Input({transform: createTransform(1)}) value!: number;
          }
        "#,
    );
    verify_thrown_error(
        &mut env,
        ErrorCode::ValueHasWrongType,
        "Input transform must be a function",
    );
}

#[test]
fn error_handling_should_produce_a_diagnostic_if_the_first_parameter_of_a_transform_is_a_spread() {
    let mut env = setup_env();
    env.write(
        "/test.ts",
        r#"
          import {Directive, Input} from '@angular/core';

          function toNumber(...value: (string | boolean)[]) { return 1; }

          @Directive({standalone: true})
          export class Dir {
            @Input({transform: toNumber}) value!: number;
          }
        "#,
    );
    verify_thrown_error(
        &mut env,
        ErrorCode::ValueHasWrongType,
        "Input transform function first parameter cannot be a spread parameter",
    );
}

#[test]
fn error_handling_should_produce_a_diagnostic_if_a_transform_function_has_multiple_signatures() {
    let mut env = setup_env();
    env.write(
        "/test.ts",
        r#"
          import {Directive, Input} from '@angular/core';

          function toNumber(value: boolean): number;
          function toNumber(value: string): number;
          function toNumber(value: boolean | string) { return 1; }

          @Directive({standalone: true})
          export class Dir {
            @Input({transform: toNumber}) value!: number;
          }
        "#,
    );
    verify_thrown_error(
        &mut env,
        ErrorCode::ValueHasWrongType,
        "Input transform function cannot have multiple signatures",
    );
}

#[test]
fn multiple_decorators_should_compile_injectable_on_components_directives_pipes_and_modules() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component, Directive, Injectable, NgModule, Pipe} from '@angular/core';

        @Component({
          selector: 'test',
          template: 'test',
          standalone: false,
        })
        @Injectable()
        export class TestCmp {}

        @Directive({
          selector: 'test',
          standalone: false,
        })
        @Injectable()
        export class TestDir {}

        @Pipe({
          name: 'test',
          standalone: false,
        })
        @Injectable()
        export class TestPipe {}

        @NgModule({declarations: [TestCmp, TestDir, TestPipe]})
        @Injectable()
        export class TestNgModule {}
      "#,
    );

    env.drive_main();
    let js_contents = env.get_contents("test.js");
    let dts_contents = env.get_contents("test.d.ts");

    assert!(js_contents.contains("TestCmp.ɵcmp ="));
    assert!(js_contents.contains("TestDir.ɵdir ="));
    assert!(js_contents.contains("TestPipe.ɵpipe ="));
    assert!(js_contents.contains("TestNgModule.ɵmod ="));

    assert!(js_contents.contains("TestCmp.ɵprov ="));
    assert!(js_contents.contains("TestDir.ɵprov ="));
    assert!(js_contents.contains("TestPipe.ɵprov ="));
    assert!(js_contents.contains("TestNgModule.ɵprov ="));

    assert!(dts_contents.contains("ComponentDeclaration<TestCmp"));
    assert!(dts_contents.contains("DirectiveDeclaration<TestDir"));
    assert!(dts_contents.contains("PipeDeclaration<TestPipe"));
    assert!(dts_contents.contains("ɵɵNgModuleDeclaration<TestNgModule"));
    assert_eq!(dts_contents.matches("ɵɵInjectableDeclaration<any>").count(), 4);
}

#[test]
fn multiple_decorators_should_not_compile_a_component_and_a_directive_annotation_on_the_same_class() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component, Directive} from '@angular/core';

        @Component({
          selector: 'test',
          template: 'test',
          standalone: false,
        })
        @Directive({selector: 'test'})
        class ShouldNotCompile {}
      "#,
    );

    let errors = env.drive_diagnostics();
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(errors[0].flatten_message().contains("Two incompatible decorators on class"));
}

#[test]
fn multiple_decorators_should_leave_decorators_present_on_jit_true_directives() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Directive, Inject} from '@angular/core';

        @Directive({
          selector: 'test',
          jit: true,
          standalone: false,
        })
        export class Test {
          constructor(@Inject('foo') foo: string) {}
        }
      "#,
    );
    env.drive_main();
    let js_contents = env.get_contents("test.js");
    assert!(js_contents.contains("Directive({"), "{js_contents}");
    assert!(
        Regex::new(r#"\{ type: (?:String|undefined), decorators: \[\{ type: Inject, args: \[['"]foo['"],?\] \}\] \}"#)
            .unwrap()
            .is_match(&js_contents),
        "{js_contents}"
    );
}


#[test]
fn invalid_injectables_strict_should_error_if_used_with_no_arguments() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "test.ts",
        r#"
            import {Injectable} from '@angular/core';

            @Injectable()
            export class Test {
              constructor(private notInjectable: string) {}
            }
          "#,
    );

    let errors = env.drive_diagnostics();
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(
        Regex::new(r"No suitable injection token for parameter 'notInjectable' of class 'Test'\.[\s\S]*Consider using the @Inject decorator to specify an injection token\.")
            .unwrap()
            .is_match(&errors[0].flatten_message()),
        "{:#?}",
        errors[0].flatten_message()
    );
    assert_eq!(errors[0].related_information.len(), 1);
    assert_eq!(
        errors[0].related_information[0].message_text,
        "This type is not supported as injection token."
    );
}

#[test]
fn invalid_injectables_strict_should_error_if_used_with_an_argument() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "test.ts",
        r#"
            import {Injectable} from '@angular/core';

            @Injectable({providedIn: 'root'})
            export class Test {
              constructor(private notInjectable: string) {}
            }
          "#,
    );

    let errors = env.drive_diagnostics();
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(
        Regex::new(r"No suitable injection token for parameter 'notInjectable' of class 'Test'\.[\s\S]*Consider using the @Inject decorator to specify an injection token\.")
            .unwrap()
            .is_match(&errors[0].flatten_message()),
        "{:#?}",
        errors[0].flatten_message()
    );
    assert_eq!(errors[0].related_information.len(), 1);
    assert_eq!(
        errors[0].related_information[0].message_text,
        "This type is not supported as injection token."
    );
}

#[test]
fn invalid_injectables_strict_should_error_when_using_a_symbol_from_a_type_only_import_clause() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write("types.ts", "export class TypeOnly {}");
    env.write(
        "test.ts",
        r#"
              import {Injectable} from '@angular/core';
              import type {TypeOnly} from './types';

              @Injectable()
              export class MyService {
                constructor(param: TypeOnly) {}
              }
            "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "{diags:#?}");
    assert!(
        Regex::new(r"No suitable injection token for parameter 'param' of class 'MyService'\.[\s\S]*Consider changing the type-only import to a regular import, or use the @Inject decorator to specify an injection token\.")
            .unwrap()
            .is_match(&diags[0].flatten_message()),
        "{}",
        diags[0].flatten_message()
    );
    assert_eq!(diags[0].related_information.len(), 2);
    assert_eq!(
        diags[0].related_information[0].message_text,
        "This type is imported using a type-only import, which prevents it from being usable as an injection token."
    );
    assert_eq!(
        diags[0].related_information[1].message_text,
        "The type-only import occurs here."
    );
}

#[test]
fn invalid_injectables_strict_should_error_when_using_a_symbol_from_a_type_only_import_specifier() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write("types.ts", "export class TypeOnly {}");
    env.write(
        "test.ts",
        r#"
                import {Injectable} from '@angular/core';
                import {type TypeOnly} from './types';

                @Injectable()
                export class MyService {
                  constructor(param: TypeOnly) {}
                }
              "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "{diags:#?}");
    assert!(
        Regex::new(r"No suitable injection token for parameter 'param' of class 'MyService'\.[\s\S]*Consider changing the type-only import to a regular import, or use the @Inject decorator to specify an injection token\.")
            .unwrap()
            .is_match(&diags[0].flatten_message()),
        "{}",
        diags[0].flatten_message()
    );
    assert_eq!(diags[0].related_information.len(), 2);
    assert_eq!(
        diags[0].related_information[0].message_text,
        "This type is imported using a type-only import, which prevents it from being usable as an injection token."
    );
    assert_eq!(
        diags[0].related_information[1].message_text,
        "The type-only import occurs here."
    );
}

#[test]
fn invalid_injectables_strict_should_error_when_using_a_primitive_type_as_injection_token() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "test.ts",
        r#"
             import {Injectable} from '@angular/core';

             @Injectable()
             export class MyService {
               constructor(param: string) {}
             }
          "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "{diags:#?}");
    assert_eq!(diags[0].related_information.len(), 1);
    assert_eq!(
        diags[0].related_information[0].message_text,
        "This type is not supported as injection token."
    );
}

#[test]
fn invalid_injectables_strict_should_error_when_using_a_union_type_as_injection_token() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "test.ts",
        r#"
             import {Injectable} from '@angular/core';

             export class ClassA {}
             export class ClassB {}

             @Injectable()
             export class MyService {
               constructor(param: ClassA|ClassB) {}
             }
          "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "{diags:#?}");
    assert_eq!(diags[0].related_information.len(), 1);
    assert_eq!(
        diags[0].related_information[0].message_text,
        "This type is not supported as injection token."
    );
}

#[test]
fn invalid_injectables_strict_should_error_when_using_an_interface_as_injection_token() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "test.ts",
        r#"
             import {Injectable} from '@angular/core';

             export interface Interface {}

             @Injectable()
             export class MyService {
               constructor(param: Interface) {}
             }
          "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "{diags:#?}");
    assert_eq!(diags[0].related_information.len(), 2);
    assert_eq!(
        diags[0].related_information[0].message_text,
        "This type does not have a value, so it cannot be used as injection token."
    );
    assert_eq!(
        diags[0].related_information[1].message_text,
        "The type is declared here."
    );
}

#[test]
fn invalid_injectables_strict_should_error_when_using_a_missing_type_as_injection_token() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "test.ts",
        r#"
             import {Injectable} from '@angular/core';
             // @ts-expect-error
             import {Interface} from 'missing';

             @Injectable()
             export class MyService {
               constructor(param: Interface) {}
             }
          "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "{diags:#?}");
    assert_eq!(diags[0].related_information.len(), 1);
    assert_eq!(
        diags[0].related_information[0].message_text,
        "This type does not have a value, so it cannot be used as injection token."
    );
}

#[test]
fn invalid_injectables_strict_should_error_when_no_type_is_present() {
    let mut env = setup_env();
    env.tsconfig_with_ts_options(
        json!({ "strictInjectionParameters": true }),
        json!({ "noImplicitAny": false }),
        &[],
    );
    env.write(
        "test.ts",
        r#"
             import {Injectable} from '@angular/core';

             @Injectable()
             export class MyService {
               constructor(param) {}
             }
          "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "{diags:#?}");
    assert!(
        diags[0].flatten_message().contains(
            "Consider adding a type to the parameter or use the @Inject decorator to specify an injection token."
        ),
        "{}",
        diags[0].flatten_message()
    );
    assert!(diags[0].related_information.is_empty());
}

#[test]
fn invalid_injectables_strict_should_not_error_if_used_with_use_value() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "test.ts",
        r#"
               import {Injectable} from '@angular/core';

               @Injectable({
                 providedIn: 'root',
                 useValue: '42',
               })
               export class Test {
                 constructor(private notInjectable: string) {}
               }
             "#,
    );

    env.drive_main();
    assert!(env.get_contents("test.js").contains("function Test_Factory(__ngFactoryType__) { i0.ɵɵinvalidFactory()"));
}

#[test]
fn invalid_injectables_strict_should_not_error_if_used_with_use_factory() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "test.ts",
        r#"
               import {Injectable} from '@angular/core';

               @Injectable({
                 providedIn: 'root',
                 useFactory: () => '42',
               })
               export class Test {
                 constructor(private notInjectable: string) {}
               }
             "#,
    );

    env.drive_main();
    assert!(env.get_contents("test.js").contains("function Test_Factory(__ngFactoryType__) { i0.ɵɵinvalidFactory()"));
}

#[test]
fn invalid_injectables_strict_should_not_error_if_used_with_use_existing() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "test.ts",
        r#"
               import {Injectable} from '@angular/core';

               export class MyService {}

               @Injectable({
                 providedIn: 'root',
                 useExisting: MyService,
               })
               export class Test {
                 constructor(private notInjectable: string) {}
               }
             "#,
    );

    env.drive_main();
    assert!(env.get_contents("test.js").contains("function Test_Factory(__ngFactoryType__) { i0.ɵɵinvalidFactory()"));
}

#[test]
fn invalid_injectables_strict_should_not_error_if_used_with_use_class() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "test.ts",
        r#"
               import {Injectable} from '@angular/core';

               export class MyService {}

               @Injectable({
                 providedIn: 'root',
                 useClass: MyService,
               })
               export class Test {
                 constructor(private notInjectable: string) {}
               }
             "#,
    );

    env.drive_main();
    assert!(env.get_contents("test.js").contains("function Test_Factory(__ngFactoryType__) { i0.ɵɵinvalidFactory()"));
}

#[test]
fn invalid_injectables_strict_should_not_error_if_without_provided_in_is_abstract_class() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "test.ts",
        r#"
               import {Injectable} from '@angular/core';

               @Injectable()
               export abstract class Test {
                 constructor(private notInjectable: string) {}
               }
             "#,
    );

    env.drive_main();
    assert!(env.get_contents("test.js").contains("function Test_Factory(__ngFactoryType__) { i0.ɵɵinvalidFactory()"));
}

#[test]
fn invalid_injectables_strict_should_not_error_if_with_provided_in_is_abstract_class() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "test.ts",
        r#"
               import {Injectable} from '@angular/core';

               @Injectable({
                 providedIn: 'root',
               })
               export abstract class Test {
                 constructor(private notInjectable: string) {}
               }
             "#,
    );

    env.drive_main();
    assert!(env.get_contents("test.js").contains("function Test_Factory(__ngFactoryType__) { i0.ɵɵinvalidFactory()"));
}

#[test]
fn invalid_injectables_strict_should_error_when_derived_directive_inherits_invalid_constructor() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "test.ts",
        r#"
               import {Directive} from '@angular/core';

               @Directive()
               export abstract class ParentDir {
                 constructor(private notInjectable: string) {}
               }

               @Directive()
               export abstract class AbstractMiddleDir extends ParentDir {}

               @Directive()
               export class ConcreteMiddleDir extends AbstractMiddleDir {}

               @Directive()
               export class ConcreteDirWithoutCtor extends ConcreteMiddleDir {}

               @Directive()
               export class ConcreteDirWithCtor extends ConcreteMiddleDir {
                 constructor() {
                   super('correct');
                 }
               }

               @Directive()
               export class ConcreteDerivedDirWithoutCtor extends ConcreteDirWithCtor {}
             "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2, "{diags:#?}");
    assert_eq!(diags[0].code, ng_error_code(ErrorCode::InjectableInheritsInvalidConstructor));
    assert_eq!(get_diagnostic_source_code(&diags[0]), "ConcreteMiddleDir");
    assert_eq!(diags[1].code, ng_error_code(ErrorCode::InjectableInheritsInvalidConstructor));
    assert_eq!(get_diagnostic_source_code(&diags[1]), "ConcreteDirWithoutCtor");
}

#[test]
fn invalid_injectables_strict_should_error_when_derived_injectable_inherits_invalid_constructor() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "test.ts",
        r#"
               import {Injectable} from '@angular/core';

               @Injectable()
               export abstract class ParentService {
                 constructor(private notInjectable: string) {}
               }

               @Injectable()
               export abstract class AbstractMiddleService extends ParentService {}

               @Injectable()
               export class ConcreteMiddleService extends AbstractMiddleService {}

               @Injectable()
               export class ConcreteServiceWithoutCtor extends ConcreteMiddleService {}

               @Injectable()
               export class ConcreteServiceWithCtor extends ConcreteMiddleService {
                 constructor() {
                   super('correct');
                 }
               }

               @Injectable()
               export class ConcreteDerivedServiceWithoutCtor extends ConcreteServiceWithCtor {}

               @Injectable({ providedIn: 'root' })
               export class ProvidedInRootService extends ParentService {}

               @Injectable({ providedIn: 'root', useFactory: () => null })
               export class UseFactoryService extends ParentService {}

               @Injectable({ providedIn: 'root', useValue: null })
               export class UseValueService extends ParentService {}

               @Injectable({ providedIn: 'root', useClass: ConcreteServiceWithCtor })
               export class UseClassService extends ParentService {}

               @Injectable({ providedIn: 'root', useExisting: ConcreteServiceWithCtor })
               export class UseExistingService extends ParentService {}
             "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 3, "{diags:#?}");
    assert_eq!(diags[0].code, ng_error_code(ErrorCode::InjectableInheritsInvalidConstructor));
    assert_eq!(get_diagnostic_source_code(&diags[0]), "ConcreteMiddleService");
    assert_eq!(diags[1].code, ng_error_code(ErrorCode::InjectableInheritsInvalidConstructor));
    assert_eq!(get_diagnostic_source_code(&diags[1]), "ConcreteServiceWithoutCtor");
    assert_eq!(diags[2].code, ng_error_code(ErrorCode::InjectableInheritsInvalidConstructor));
    assert_eq!(get_diagnostic_source_code(&diags[2]), "ProvidedInRootService");
}

#[test]
fn invalid_injectables_strict_should_error_when_derived_directive_inherits_from_non_decorated_class() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "test.ts",
        r#"
               import {Directive} from '@angular/core';

               export abstract class ParentClass {
                 constructor(private notInjectable: string) {}
               }

               @Directive()
               export abstract class AbstractMiddleDir extends ParentClass {}

               @Directive()
               export class ConcreteMiddleDir extends AbstractMiddleDir {}

               @Directive()
               export class ConcreteDirWithoutCtor extends ConcreteMiddleDir {}

               @Directive()
               export class ConcreteDirWithCtor extends ConcreteMiddleDir {
                 constructor() {
                   super('correct');
                 }
               }

               @Directive()
               export class ConcreteDerivedDirWithoutCtor extends ConcreteDirWithCtor {}
             "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 3, "{diags:#?}");
    assert_eq!(diags[0].code, ng_error_code(ErrorCode::DirectiveInheritsUndecoratedCtor));
    assert_eq!(get_diagnostic_source_code(&diags[0]), "AbstractMiddleDir");
    assert_eq!(diags[1].code, ng_error_code(ErrorCode::DirectiveInheritsUndecoratedCtor));
    assert_eq!(get_diagnostic_source_code(&diags[1]), "ConcreteMiddleDir");
    assert_eq!(diags[2].code, ng_error_code(ErrorCode::DirectiveInheritsUndecoratedCtor));
    assert_eq!(get_diagnostic_source_code(&diags[2]), "ConcreteDirWithoutCtor");
}

#[test]
fn invalid_injectables_strict_should_not_error_when_class_inherits_from_foreign_compilation_unit() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "node_modules/external/index.d.ts",
        r#"
               import * as i0 from '@angular/core';

               export abstract class ExternalClass {
                 static ɵprov: i0.ɵɵInjectableDeclaration<ExternalClass>;
                 static ɵfac: i0.ɵɵFactoryDeclaration<ExternalClass, never>

                 constructor(invalid: string) {}
               }
          "#,
    );
    env.write(
        "test.ts",
        r#"
               import {Directive} from '@angular/core';
               import {ExternalClass} from 'external';

               @Directive()
               export abstract class AbstractMiddleDir extends ExternalClass {}

               @Directive()
               export class ConcreteMiddleDir extends AbstractMiddleDir {}

               @Directive()
               export class ConcreteDirWithoutCtor extends ConcreteMiddleDir {}
             "#,
    );

    env.drive_main();
}

#[test]
fn invalid_injectables_non_strict_should_compile_on_class_with_non_injectable_constructor() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": false }), None, None);
    env.write(
        "test.ts",
        r#"
            import {Injectable} from '@angular/core';

            @Injectable()
            export class Test {
              constructor(private notInjectable: string) {}
            }
          "#,
    );

    env.drive_main();
    assert!(
        env.get_contents("test.js")
            .contains("Test.ɵfac = function Test_Factory(__ngFactoryType__) { i0.ɵɵinvalidFactory()")
    );
}

#[test]
fn invalid_injectables_non_strict_should_compile_provided_in_root_with_non_injectable_constructor() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": false }), None, None);
    env.write(
        "test.ts",
        r#"
              import {Injectable} from '@angular/core';
              @Injectable({providedIn: 'root'})
              export class Test {
                constructor(private notInjectable: string) {}
              }
            "#,
    );

    env.drive_main();
    assert!(
        env.get_contents("test.js")
            .contains("Test.ɵfac = function Test_Factory(__ngFactoryType__) { i0.ɵɵinvalidFactory()")
    );
}

#[test]
fn invalid_injectables_non_strict_should_compile_when_derived_directive_inherits_invalid_constructor() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": false }), None, None);
    env.write(
        "test.ts",
        r#"
               import {Directive} from '@angular/core';

               @Directive()
               export abstract class ParentDir {
                 constructor(private notInjectable: string) {}
               }

               @Directive()
               export abstract class AbstractMiddleDir extends ParentDir {}

               @Directive()
               export class ConcreteMiddleDir extends AbstractMiddleDir {}

               @Directive()
               export class ConcreteDirWithoutCtor extends ConcreteMiddleDir {}

               @Directive()
               export class ConcreteDirWithCtor extends ConcreteMiddleDir {
                 constructor() {
                   super('correct');
                 }
               }

               @Directive()
               export class ConcreteDerivedDirWithoutCtor extends ConcreteDirWithCtor {}
             "#,
    );

    env.drive_main();
}

#[test]
fn invalid_injectables_non_strict_should_compile_when_derived_injectable_inherits_invalid_constructor() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": false }), None, None);
    env.write(
        "test.ts",
        r#"
               import {Injectable} from '@angular/core';

               @Injectable()
               export abstract class ParentService {
                 constructor(private notInjectable: string) {}
               }

               @Injectable()
               export abstract class AbstractMiddleService extends ParentService {}

               @Injectable()
               export class ConcreteMiddleService extends AbstractMiddleService {}

               @Injectable()
               export class ConcreteServiceWithoutCtor extends ConcreteMiddleService {}

               @Injectable()
               export class ConcreteServiceWithCtor extends ConcreteMiddleService {
                 constructor() {
                   super('correct');
                 }
               }

               @Injectable()
               export class ConcreteDerivedServiceWithoutCtor extends ConcreteServiceWithCtor {}

               @Injectable({ providedIn: 'root' })
               export class ProvidedInRootService extends ParentService {}

               @Injectable({ providedIn: 'root', useFactory: () => null })
               export class UseFactoryService extends ParentService {}

               @Injectable({ providedIn: 'root', useValue: null })
               export class UseValueService extends ParentService {}

               @Injectable({ providedIn: 'root', useClass: ConcreteServiceWithCtor })
               export class UseClassService extends ParentService {}

               @Injectable({ providedIn: 'root', useExisting: ConcreteServiceWithCtor })
               export class UseExistingService extends ParentService {}
             "#,
    );

    env.drive_main();
}

#[test]
fn invalid_injectables_non_strict_should_still_error_when_derived_directive_inherits_from_non_decorated_class() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": false }), None, None);
    env.write(
        "test.ts",
        r#"
               import {Directive} from '@angular/core';

               export abstract class ParentClass {
                 constructor(private notInjectable: string) {}
               }

               @Directive()
               export abstract class AbstractMiddleDir extends ParentClass {}

               @Directive()
               export class ConcreteMiddleDir extends AbstractMiddleDir {}

               @Directive()
               export class ConcreteDirWithoutCtor extends ConcreteMiddleDir {}

               @Directive()
               export class ConcreteDirWithCtor extends ConcreteMiddleDir {
                 constructor() {
                   super('correct');
                 }
               }

               @Directive()
               export class ConcreteDerivedDirWithoutCtor extends ConcreteDirWithCtor {}
             "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 3, "{diags:#?}");
    assert_eq!(diags[0].code, ng_error_code(ErrorCode::DirectiveInheritsUndecoratedCtor));
    assert_eq!(diags[1].code, ng_error_code(ErrorCode::DirectiveInheritsUndecoratedCtor));
    assert_eq!(diags[2].code, ng_error_code(ErrorCode::DirectiveInheritsUndecoratedCtor));
}

#[test]
fn invalid_directives_with_selector_should_error_if_invalid_constructor_is_used() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "test.ts",
        r#"
            import {Directive} from '@angular/core';

            @Directive({selector: 'app-test'})
            export class Test {
              constructor(private notInjectable: string) {}
            }
          "#,
    );

    let errors = env.drive_diagnostics();
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(
        errors[0]
            .flatten_message()
            .contains("No suitable injection token for parameter")
    );
}

#[test]
fn invalid_directives_abstract_should_generate_a_factory_function_that_throws() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": false }), None, None);
    env.write(
        "test.ts",
        r#"
          import {Directive} from '@angular/core';

          @Directive()
          export class Test {
            constructor(private notInjectable: string) {}
          }
        "#,
    );

    env.drive_main();
    assert!(
        env.get_contents("test.js")
            .contains("Test.ɵfac = function Test_Factory(__ngFactoryType__) { i0.ɵɵinvalidFactory()")
    );
}

#[test]
fn invalid_directives_should_generate_a_factory_function_that_throws_even_under_strict_injection_parameters() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Directive} from '@angular/core';

        @Directive()
        export class Test {
          constructor(private notInjectable: string) {}
        }
      "#,
    );

    env.drive_main();
    assert!(
        env.get_contents("test.js")
            .contains("Test.ɵfac = function Test_Factory(__ngFactoryType__) { i0.ɵɵinvalidFactory()")
    );
}

fn resource_test_cases(resource: &str) -> Vec<(String, String, String)> {
    vec![
        ("a/app.ts".into(), format!("a/{resource}"), format!("./{resource}")),
        ("a/app.ts".into(), format!("a/{resource}"), resource.to_owned()),
        ("a/app.ts".into(), format!("a/{resource}"), format!("/a/{resource}")),
        ("a/app.ts".into(), resource.to_owned(), format!("../{resource}")),
        ("a/app.ts".into(), resource.to_owned(), format!("/{resource}")),
        ("a/app.ts".into(), format!("b/{resource}"), format!("../b/{resource}")),
        ("a/app.ts".into(), format!("b/{resource}"), format!("/b/{resource}")),
        ("a/app.ts".into(), format!("a/b/c/{resource}"), format!("./b/c/{resource}")),
        ("a/app.ts".into(), format!("a/b/c/{resource}"), format!("b/c/{resource}")),
        ("a/app.ts".into(), format!("a/b/c/{resource}"), format!("/a/b/c/{resource}")),
    ]
}

#[test]
fn template_url_and_style_urls_processing_should_handle_all_style_css_locations() {
    for (comp_loc, style_loc, style_ref) in resource_test_cases("style.css") {
        let mut env = setup_env();
        env.write(&style_loc, ":host { background-color: blue; }");
        env.write(
            &comp_loc,
            &format!(
                r#"
          import {{Component}} from '@angular/core';

          @Component({{
            selector: 'test-cmp',
            styleUrls: ['{style_ref}'],
            template: '...',
          }})
          export class TestCmp {{}}
        "#
            ),
        );

        env.drive_main();
        let js_contents = env.get_contents(&comp_loc.replace(".ts", ".js"));
        assert!(
            js_contents.contains("background-color: blue"),
            "Failed for {style_ref}: {js_contents}"
        );
    }
}

#[test]
fn template_url_and_style_urls_processing_should_handle_all_template_html_locations() {
    for (comp_loc, template_loc, template_ref) in resource_test_cases("template.html") {
        let mut env = setup_env();
        env.write(&template_loc, "Template Content");
        env.write(
            &comp_loc,
            &format!(
                r#"
          import {{Component}} from '@angular/core';

          @Component({{
            selector: 'test-cmp',
            templateUrl: '{template_ref}'
          }})
          export class TestCmp {{}}
        "#
            ),
        );

        env.drive_main();
        let js_contents = env.get_contents(&comp_loc.replace(".ts", ".js"));
        assert!(
            js_contents.contains("Template Content"),
            "Failed for {template_ref}: {js_contents}"
        );
    }
}


fn var_reg_exp(name: &str) -> Regex {
    Regex::new(&format!(r#"const \w+ = \["{name}"\];"#)).unwrap()
}

fn view_query_reg_exp(queries: &[(&str, u32, Option<&str>)]) -> Regex {
    use std::fmt::Write as _;
    let mut result = String::from(r"i0\.ɵɵviewQuery");
    for (predicate, flags, r_opt) in queries {
        let maybe_ref = r_opt.map_or_else(String::new, |r| format!(", {r}"));
        let _ = write!(result, r"\({predicate}, {flags}{maybe_ref}\)");
    }
    Regex::new(&result).unwrap()
}

fn content_query_reg_exp(queries: &[(&str, u32, Option<&str>)]) -> Regex {
    use std::fmt::Write as _;
    let mut result = String::from(r"i0\.ɵɵcontentQuery");
    for (predicate, flags, r_opt) in queries {
        let maybe_ref = r_opt.map_or_else(String::new, |r| format!(", {r}"));
        let _ = write!(result, r"\(dirIndex, {predicate}, {flags}{maybe_ref}\)");
    }
    Regex::new(&result).unwrap()
}

fn set_class_metadata_reg_exp(expected_type: &str) -> Regex {
    Regex::new(&format!(r"setClassMetadata\(.*?{expected_type}.*?\)")).unwrap()
}

#[test]
fn former_view_engine_ast_bugs_should_compile_array_literals_behind_conditionals() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test',
          template: '{{value ? "yes" : [no]}}',
        })
        class TestCmp {
          value = true;
          no = 'no';
        }
      "#,
    );

    env.drive_main();
    assert!(env.get_contents("test.js").contains("i0.ɵɵpureFunction1"));
}

#[test]
fn former_view_engine_ast_bugs_should_compile_array_literals_inside_function_arguments() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test',
          template: '{{fn([test])}}',
        })
        class TestCmp {
          fn(arg: any): string {
            return 'test';
          }

          test = 'test';
        }
      "#,
    );

    env.drive_main();
    assert!(env.get_contents("test.js").contains("i0.ɵɵpureFunction1"));
}

#[test]
fn mwp_should_use_local_mwp_annotated_return_type_if_function_is_not_statically_analyzable() {
    let mut env = setup_env();
    env.write(
        "module.ts",
        r#"
            import {NgModule, ModuleWithProviders} from '@angular/core';

            export function notStaticallyAnalyzable(): ModuleWithProviders<SomeModule> {
              console.log('this interferes with static analysis');
              return {
                ngModule: SomeModule,
                providers: [],
              };
            }

            @NgModule()
            export class SomeModule {}
          "#,
    );
    env.write(
        "test.ts",
        r#"
            import {NgModule} from '@angular/core';
            import {notStaticallyAnalyzable} from './module';

            @NgModule({
              imports: [notStaticallyAnalyzable()]
            })
            export class TestModule {}
          "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(js_contents.contains("imports: [notStaticallyAnalyzable()]"));
    let dts_contents = env.get_contents("test.d.ts");
    assert!(dts_contents.contains(r#"import * as i1 from "./module";"#));
    assert!(dts_contents.contains(
        "i0.ɵɵNgModuleDeclaration<TestModule, never, [typeof i1.SomeModule], never>"
    ));
}

#[test]
fn mwp_should_extract_generic_type_and_include_it_in_module_declaration() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {NgModule} from '@angular/core';
        import {RouterModule} from 'router';

        @NgModule({imports: [RouterModule.forRoot()]})
        export class TestModule {}
    "#,
    );
    env.write(
        "node_modules/router/index.d.ts",
        r#"
        import {ModuleWithProviders, ɵɵNgModuleDeclaration} from '@angular/core';

        export declare class RouterModule {
          static forRoot(): ModuleWithProviders<RouterModule>;
          static ɵmod: ɵɵNgModuleDeclaration<RouterModule, never, never, never>;
        }
    "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(js_contents.contains("imports: [RouterModule.forRoot()]"));
    let dts_contents = env.get_contents("test.d.ts");
    assert!(dts_contents.contains(r#"import * as i1 from "router";"#));
    assert!(dts_contents.contains(
        "i0.ɵɵNgModuleDeclaration<TestModule, never, [typeof i1.RouterModule], never>"
    ));
}

#[test]
fn mwp_should_throw_if_missing_generic_type_argument() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {NgModule} from '@angular/core';
          import {RouterModule} from 'router';

          @NgModule({imports: [RouterModule.forRoot()]})
          export class TestModule {}
        "#,
    );
    env.write(
        "node_modules/router/index.d.ts",
        r#"
          import {ModuleWithProviders, ɵɵNgModuleDeclaration} from '@angular/core';

          export declare class RouterModule {
            static forRoot(): ModuleWithProviders;
            static ɵmod: ɵɵNgModuleDeclaration<RouterModule, never, never, never>;
          }
        "#,
    );
    let errors = env.drive_diagnostics();
    assert!(
        trim(&errors[0].flatten_message()).contains(
            "RouterModule.forRoot returns a ModuleWithProviders type without a generic type argument. Please add a generic type argument to the ModuleWithProviders type. If this occurrence is in library code you don't control, please contact the library authors."
        ),
        "{errors:#?}"
    );
}

#[test]
fn mwp_should_extract_generic_type_if_provided_as_qualified_type_name() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {NgModule} from '@angular/core';
        import {RouterModule} from 'router';

        @NgModule({imports: [RouterModule.forRoot()]})
        export class TestModule {}
    "#,
    );
    env.write(
        "node_modules/router/index.d.ts",
        r#"
        import {ModuleWithProviders} from '@angular/core';
        import * as internal from './internal';
        export {InternalRouterModule} from './internal';

        export declare class RouterModule {
          static forRoot(): ModuleWithProviders<internal.InternalRouterModule>;
        }
    "#,
    );
    env.write(
        "node_modules/router/internal.d.ts",
        r#"
        import {ɵɵNgModuleDeclaration} from '@angular/core';
        export declare class InternalRouterModule {
          static ɵmod: ɵɵNgModuleDeclaration<InternalRouterModule, never, never, never>;
        }
    "#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(js_contents.contains("imports: [RouterModule.forRoot()]"));
    let dts_contents = env.get_contents("test.d.ts");
    assert!(dts_contents.contains(r#"import * as i1 from "router";"#), "{dts_contents}");
    assert!(
        dts_contents.contains(
            "i0.ɵɵNgModuleDeclaration<TestModule, never, [typeof i1.InternalRouterModule], never>"
        ),
        "{dts_contents}"
    );
}

#[test]
fn mwp_should_extract_generic_type_if_provided_as_qualified_type_name_from_another_package() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
            import {NgModule} from '@angular/core';
            import {RouterModule} from 'router';

            @NgModule({imports: [RouterModule.forRoot()]})
            export class TestModule {}"#,
    );
    env.write(
        "node_modules/router/index.d.ts",
        r#"
            import {ModuleWithProviders} from '@angular/core';
            import * as router2 from 'router2';

            export declare class RouterModule {
              static forRoot(): ModuleWithProviders<router2.Router2Module>;
            }"#,
    );
    env.write(
        "node_modules/router2/index.d.ts",
        r#"
            import {ɵɵNgModuleDeclaration} from '@angular/core';
            export declare class Router2Module {
              static ɵmod: ɵɵNgModuleDeclaration<Router2Module, never, never, never>;
            }"#,
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(js_contents.contains("imports: [RouterModule.forRoot()]"));
    let dts_contents = env.get_contents("test.d.ts");
    assert!(dts_contents.contains(r#"import * as i1 from "router2";"#), "{dts_contents}");
    assert!(
        dts_contents.contains(
            "i0.ɵɵNgModuleDeclaration<TestModule, never, [typeof i1.Router2Module], never>"
        ),
        "{dts_contents}"
    );
}

#[test]
fn mwp_should_not_reference_constant_with_mwp_value_in_module_def_imports() {
    let mut env = setup_env();
    env.write(
        "dep.d.ts",
        r#"
          import {ModuleWithProviders, ɵɵNgModuleDeclaration as ɵɵNgModuleDeclaration} from '@angular/core';

          export declare class DepModule {
            static forRoot(arg1: any, arg2: any): ModuleWithProviders<DepModule>;
            static ɵmod: ɵɵNgModuleDeclaration<DepModule, never, never, never>;
          }
        "#,
    );
    env.write(
        "test.ts",
        r#"
          import {NgModule, ModuleWithProviders} from '@angular/core';
          import {DepModule} from './dep';

          @NgModule({})
          export class Base {}

          const mwp = DepModule.forRoot(1,2);

          @NgModule({
            imports: [mwp],
          })
          export class Module {}
        "#,
    );
    env.drive_main();
    assert!(env.get_contents("test.js").contains("imports: [i1.DepModule]"));
}

#[test]
fn should_unwrap_mwp_like_function_if_matching_literal_type_is_provided() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
      import {NgModule} from '@angular/core';
      import {RouterModule} from 'router';

      @NgModule({imports: [RouterModule.forRoot()]})
      export class TestModule {}
  "#,
    );
    env.write(
        "node_modules/router/index.d.ts",
        r#"
      import {ModuleWithProviders, ɵɵNgModuleDeclaration} from '@angular/core';

      export interface MyType extends ModuleWithProviders {}

      export declare class RouterModule {
        static forRoot(): (MyType)&{ngModule: typeof RouterModule};
        static ɵmod: ɵɵNgModuleDeclaration<RouterModule, never, never, never>;
      }
  "#,
    );

    env.drive_main();
    let dts_contents = env.get_contents("test.d.ts");
    assert!(dts_contents.contains(r#"import * as i1 from "router";"#), "{dts_contents}");
    assert!(
        dts_contents.contains(
            "i0.ɵɵNgModuleDeclaration<TestModule, never, [typeof i1.RouterModule], never>"
        ),
        "{dts_contents}"
    );
}

#[test]
fn should_unwrap_namespace_imported_mwp_function_if_generic_type_is_provided() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {NgModule} from '@angular/core';
        import {RouterModule} from 'router';

        @NgModule({imports: [RouterModule.forRoot()]})
        export class TestModule {}
    "#,
    );
    env.write(
        "node_modules/router/index.d.ts",
        r#"
        import * as core from '@angular/core';
        import {RouterModule} from 'router';

        export declare class RouterModule {
          static forRoot(): core.ModuleWithProviders<RouterModule>;
          static ɵmod: core.ɵɵNgModuleDeclaration<RouterModule, never, never, never>;
        }
    "#,
    );

    env.drive_main();
    let dts_contents = env.get_contents("test.d.ts");
    assert!(dts_contents.contains(r#"import * as i1 from "router";"#), "{dts_contents}");
    assert!(
        dts_contents.contains(
            "i0.ɵɵNgModuleDeclaration<TestModule, never, [typeof i1.RouterModule], never>"
        ),
        "{dts_contents}"
    );
}

#[test]
fn should_inject_special_types_according_to_metadata() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {
          Attribute,
          ChangeDetectorRef,
          Component,
          ElementRef,
          Injector,
          Renderer2,
          TemplateRef,
          ViewContainerRef,
        } from '@angular/core';

        @Component({
          selector: 'test',
          template: 'Test',
        })
        class FooCmp {
          constructor(
            @Attribute("test") attr: string,
            cdr: ChangeDetectorRef,
            er: ElementRef,
            i: Injector,
            r2: Renderer2,
            tr: TemplateRef<unknown>,
            vcr: ViewContainerRef,
          ) {}
        }
    "#,
    );

    env.drive_main();
    let js_contents = env.get_contents("test.js");
    let re = Regex::new(
        r#"FooCmp\.ɵfac = function FooCmp_Factory\(__ngFactoryType__\) \{ (?:/\* @ts-ignore \*/\s*)?return new \(__ngFactoryType__ \|\| FooCmp\)\(i0\.ɵɵinjectAttribute\("test"\), i0\.ɵɵdirectiveInject\((?:i0\.)?ChangeDetectorRef\), i0\.ɵɵdirectiveInject\((?:i0\.)?ElementRef\), i0\.ɵɵdirectiveInject\((?:i0\.)?Injector\), i0\.ɵɵdirectiveInject\((?:i0\.)?Renderer2\), i0\.ɵɵdirectiveInject\((?:i0\.)?TemplateRef\), i0\.ɵɵdirectiveInject\((?:i0\.)?ViewContainerRef\)\); \}"#,
    )
    .unwrap();
    assert!(re.is_match(&js_contents), "{js_contents}");
}

#[test]
fn should_include_constructor_dependency_metadata_for_directives_components_pipes() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Attribute, Component, Directive, Pipe, Self, SkipSelf, Host, Optional} from '@angular/core';

        export class MyService {}
        export function dynamic() {return ''};

        @Directive()
        export class WithDecorators {
          constructor(
            @Self() withSelf: MyService,
            @SkipSelf() withSkipSelf: MyService,
            @Host() withHost: MyService,
            @Optional() withOptional: MyService,
            @Attribute("attr") withAttribute: string,
            @Attribute(dynamic()) withAttributeDynamic: string,
            @Optional() @SkipSelf() @Host() withMany: MyService,
            noDecorators: MyService) {}
        }

        @Directive()
        export class NoCtor {}

        @Directive()
        export class EmptyCtor {
          constructor() {}
        }

        @Directive()
        export class WithoutDecorators {
          constructor(noDecorators: MyService) {}
        }

        @Component({ template: 'test' })
        export class MyCmp {
          constructor(@Host() withHost: MyService) {}
        }

        @Pipe({ name: 'test' })
        export class MyPipe {
          constructor(@Host() withHost: MyService) {}
        }
    "#,
    );

    env.drive_main();
    let dts_contents = trim(&env.get_contents("test.d.ts"));
    assert!(
        dts_contents.contains(
            r#"static ɵfac: i0.ɵɵFactoryDeclaration<WithDecorators, [{ self: true; }, { skipSelf: true; }, { host: true; }, { optional: true; }, { attribute: "attr"; }, { attribute: unknown; }, { optional: true; host: true; skipSelf: true; }, null]>"#
        ),
        "{dts_contents}"
    );
    assert!(dts_contents.contains("static ɵfac: i0.ɵɵFactoryDeclaration<NoCtor, never>"));
    assert!(dts_contents.contains("static ɵfac: i0.ɵɵFactoryDeclaration<EmptyCtor, never>"));
    assert!(dts_contents.contains("static ɵfac: i0.ɵɵFactoryDeclaration<WithoutDecorators, never>"));
    assert!(dts_contents.contains("static ɵfac: i0.ɵɵFactoryDeclaration<MyCmp, [{ host: true; }]>"));
    assert!(dts_contents.contains("static ɵfac: i0.ɵɵFactoryDeclaration<MyPipe, [{ host: true; }]>"));
}

#[test]
fn should_include_constructor_dependency_metadata_for_injectable() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Injectable, Self, Host} from '@angular/core';

        export class MyService {}

        @Injectable()
        export class Inj {
          constructor(@Self() service: MyService) {}
        }

        @Injectable({ useExisting: MyService, providedIn: 'root' })
        export class InjUseExisting {
          constructor(@Self() service: MyService) {}
        }

        @Injectable({ useClass: MyService, providedIn: 'root' })
        export class InjUseClass {
          constructor(@Self() service: MyService) {}
        }

        @Injectable({ useClass: MyService, deps: [[new Host(), MyService]], providedIn: 'root' })
        export class InjUseClassWithDeps {
          constructor(@Self() service: MyService) {}
        }

        @Injectable({ useFactory: () => new MyService(), providedIn: 'root' })
        export class InjUseFactory {
          constructor(@Self() service: MyService) {}
        }

        @Injectable({ useFactory: (service: MyService) => service, deps: [[new Host(), MyService]], providedIn: 'root'})
        export class InjUseFactoryWithDeps {
          constructor(@Self() service: MyService) {}
        }

        @Injectable({ useValue: new MyService(), providedIn: 'root' })
        export class InjUseValue {
          constructor(@Self() service: MyService) {}
        }
    "#,
    );

    env.drive_main();
    let dts_contents = trim(&env.get_contents("test.d.ts"));
    for name in [
        "Inj",
        "InjUseExisting",
        "InjUseClass",
        "InjUseClassWithDeps",
        "InjUseFactory",
        "InjUseFactoryWithDeps",
        "InjUseValue",
    ] {
        assert!(
            dts_contents.contains(&format!(
                "static ɵfac: i0.ɵɵFactoryDeclaration<{name}, [{{ self: true; }}]>"
            )),
            "Missing {name} in {dts_contents}"
        );
    }
}

#[test]
fn should_include_ng_content_selectors_in_metadata() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test',
          template: '<ng-content></ng-content> <ng-content select=".foo"></ng-content>',
          standalone: false,
        })
        export class TestCmp {
        }
    "#,
    );

    env.drive_main();
    assert!(env.get_contents("test.d.ts").contains(
        r#"static ɵcmp: i0.ɵɵComponentDeclaration<TestCmp, "test", never, {}, {}, never, ["*", ".foo"], false, never>"#
    ));
}

#[test]
fn should_generate_queries_for_components() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component, ContentChild, ContentChildren, TemplateRef, ViewChild} from '@angular/core';

        @Component({
          selector: 'test',
          template: '<div #foo></div>',
          queries: {
            'mview': new ViewChild('test1'),
            'mcontent': new ContentChild('test2'),
          }
        })
        class FooCmp {
          @ContentChild('bar', {read: TemplateRef}) child: any;
          @ContentChildren(TemplateRef) children: any;
          get aview(): any { return null; }
          @ViewChild('accessor') set aview(value: any) {}
        }
    "#,
    );

    env.drive_main();
    let js_contents = env.get_contents("test.js");
    assert!(var_reg_exp("bar").is_match(&js_contents));
    assert!(var_reg_exp("test1").is_match(&js_contents));
    assert!(var_reg_exp("test2").is_match(&js_contents));
    assert!(var_reg_exp("accessor").is_match(&js_contents));
    assert!(
        content_query_reg_exp(&[(r"\w+", 5, Some("TemplateRef"))]).is_match(&js_contents),
        "{js_contents}"
    );
    assert!(
        view_query_reg_exp(&[(r"\w+", 5, None)]).is_match(&js_contents),
        "{js_contents}"
    );
}

#[test]
fn should_generate_queries_for_directives() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Directive, ContentChild, ContentChildren, TemplateRef, ViewChild} from '@angular/core';
        import * as core from '@angular/core';

        @Directive({
          selector: '[test]',
          queries: {
            'mview': new ViewChild('test1'),
            'mcontent': new core.ContentChild('test2'),
          }
        })
        class FooCmp {
          @ContentChild('bar', {read: TemplateRef}) child: any;
          @ContentChildren(TemplateRef) children: any;
          get aview(): any { return null; }
          @ViewChild('accessor') set aview(value: any) {}
        }
    "#,
    );

    env.drive_main();
    let js_contents = env.get_contents("test.js");
    assert!(var_reg_exp("bar").is_match(&js_contents));
    assert!(var_reg_exp("test1").is_match(&js_contents));
    assert!(var_reg_exp("test2").is_match(&js_contents));
    assert!(var_reg_exp("accessor").is_match(&js_contents));
    assert!(content_query_reg_exp(&[(r"\w+", 5, Some("TemplateRef"))]).is_match(&js_contents));
    assert!(view_query_reg_exp(&[(r"\w+", 5, None)]).is_match(&js_contents));
}

#[test]
fn should_handle_queries_that_use_forward_ref() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component, ContentChild, TemplateRef, ViewContainerRef, forwardRef} from '@angular/core';

        @Component({
          selector: 'test',
          template: '<div #foo></div>',
        })
        class FooCmp {
          @ContentChild(forwardRef(() => TemplateRef)) child: any;

          @ContentChild(forwardRef(function() { return ViewContainerRef; })) child2: any;

          @ContentChild((forwardRef((function() { return 'parens'; }) as any))) childInParens: any;
        }
    "#,
    );

    env.drive_main();
    let js_contents = env.get_contents("test.js");
    assert!(
        content_query_reg_exp(&[
            ("TemplateRef", 5, None),
            ("ViewContainerRef", 5, None),
            ("_c0", 5, None)
        ])
        .is_match(&js_contents),
        "{js_contents}"
    );
    assert!(js_contents.contains(r#"_c0 = ["parens"];"#), "{js_contents}");
}

#[test]
fn should_handle_queries_that_use_an_injection_token() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component, ContentChild, InjectionToken, ViewChild} from '@angular/core';

        const TOKEN = new InjectionToken('token');

        @Component({
          selector: 'test',
          template: '<div></div>',
        })
        class FooCmp {
          @ViewChild(TOKEN) viewChild: any;
          @ContentChild(TOKEN) contentChild: any;
        }
      "#,
    );

    env.drive_main();
    let js_contents = env.get_contents("test.js");
    assert!(view_query_reg_exp(&[("TOKEN", 5, None)]).is_match(&js_contents));
    assert!(content_query_reg_exp(&[("TOKEN", 5, None)]).is_match(&js_contents));
}

#[test]
fn should_compile_expressions_that_write_keys() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test',
          template: '<div (click)="test[key] = $event">',
        })
        class TestCmp {
          test: any;
          key!: string;
        }
    "#,
    );

    env.drive_main();
    assert!(env.get_contents("test.js").contains("test[key] = $event"));
}

#[test]
fn should_generate_host_listeners_for_components() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component, HostListener} from '@angular/core';

        @Component({
          selector: 'test',
          template: 'Test'
        })
        class FooCmp {
          @HostListener('click')
          onClick(): void {}

          @HostListener('document:click', ['$event.target'])
          onDocumentClick(eventTarget: EventTarget | null): void {}

          @HostListener('window:scroll')
          onWindowScroll(): void {}
        }
    "#,
    );

    env.drive_main();
    let js_contents = env.get_contents("test.js");
    let expected = trim(
        r#"
      hostBindings: function FooCmp_HostBindings(rf, ctx) {
        if (rf & 1) {
          i0.ɵɵlistener("click", function FooCmp_click_HostBindingHandler() { return ctx.onClick(); })("click", function FooCmp_click_HostBindingHandler($event) { return ctx.onDocumentClick($event.target); }, i0.ɵɵresolveDocument)("scroll", function FooCmp_scroll_HostBindingHandler() { return ctx.onWindowScroll(); }, i0.ɵɵresolveWindow);
        }
      }
    "#,
    );
    assert!(trim(&js_contents).contains(&expected), "{js_contents}");
}

#[test]
fn should_throw_in_case_unknown_global_target_is_provided() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component, HostListener} from '@angular/core';

        @Component({
          selector: 'test',
          template: 'Test'
        })
        class FooCmp {
          @HostListener('UnknownTarget:click')
          onClick(): void {}
        }
    "#,
    );
    let errors = env.drive_diagnostics();
    assert!(trim(&errors[0].flatten_message()).contains(
        "Unexpected global target 'UnknownTarget' defined for 'click' event. Supported list of global targets: window,document,body."
    ));
}

#[test]
fn should_provide_error_location_for_invalid_host_properties() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test',
          template: '...',
          host: {
            '(click)': 'act() | pipe',
          }
        })
        class FooCmp {}
      "#,
    );

    let errors = env.drive_diagnostics();
    assert_eq!(get_diagnostic_source_code(&errors[0]), "'act() | pipe'");
    assert!(
        errors[0].flatten_message().contains("/test.ts@7:17"),
        "{}",
        errors[0].flatten_message()
    );
}

#[test]
fn should_throw_in_case_pipes_are_used_in_host_listeners() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test',
          template: '...',
          host: {
            '(click)': 'doSmth() | myPipe'
          }
        })
        class FooCmp {}
      "#,
    );
    let errors = env.drive_diagnostics();
    assert!(trim(&errors[0].flatten_message()).contains("Cannot have a pipe in an action expression"));
}

#[test]
fn should_throw_in_case_pipes_are_used_in_host_bindings() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
            import {Component} from '@angular/core';

            @Component({
              selector: 'test',
              template: '...',
              host: {
                '[id]': 'id | myPipe'
              }
            })
            class FooCmp {}
         "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "{diags:#?}");
    assert!(trim(&diags[0].flatten_message()).contains("Host binding expression cannot contain pipes"));
    assert_eq!(get_diagnostic_source_code(&diags[0]), "'id | myPipe'");
}

#[test]
fn should_generate_host_bindings_for_directives() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component, HostBinding, HostListener} from '@angular/core';

        @Component({
          selector: 'test',
          template: 'Test',
          host: {
            '[attr.hello]': 'foo',
            '(click)': 'onClick($event)',
            '(body:click)': 'onBodyClick($event)',
            '[id]': 'bar',
          },
        })
        class FooCmp {
          arg1: any;
          arg2: any;
          arg3: any;
          foo: any;
          bar: any;

          onClick(event: any): void {}
          onBodyClick(event: any): void {}

          @HostBinding('class.someclass')
          get someClass(): boolean { return false; }

          @HostListener('change', ['$event', 'arg1', 'arg2', 'arg3'])
          onChange(event: any, arg1: any, arg2: any, arg3: any): void {}
        }
    "#,
    );

    env.drive_main();
    let js_contents = env.get_contents("test.js");
    let expected = trim(
        r#"
      hostVars: 4,
      hostBindings: function FooCmp_HostBindings(rf, ctx) {
        if (rf & 1) {
          i0.ɵɵlistener("click", function FooCmp_click_HostBindingHandler($event) { return ctx.onClick($event); })("click", function FooCmp_click_HostBindingHandler($event) { return ctx.onBodyClick($event); }, i0.ɵɵresolveBody)("change", function FooCmp_change_HostBindingHandler($event) { return ctx.onChange($event, ctx.arg1, ctx.arg2, ctx.arg3); });
        }
        if (rf & 2) {
          i0.ɵɵdomProperty("id", ctx.bar);
          i0.ɵɵattribute("hello", ctx.foo);
          i0.ɵɵclassProp("someclass", ctx.someClass);
        }
      }
    "#,
    );
    assert!(trim(&js_contents).contains(&expected), "{js_contents}");
}

#[test]
fn should_support_bindings_with_object_builtin_names() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test-cmp',
          template: '<div [valueOf]="123"></div>',
        })
        export class TestCmp {}
    "#,
    );

    let errors = env.drive_diagnostics();
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(
        errors[0]
            .flatten_message()
            .contains("Can't bind to 'valueOf' since it isn't a known property of 'div'.")
    );
}

#[test]
fn should_handle_dollar_any_used_inside_a_listener() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test-cmp',
          template: '<div (click)="$any(123)"></div>',
        })
        export class TestCmp {}
    "#,
    );

    env.drive_main();
    assert!(
        Regex::new(r#"ɵɵdomListener\("click", function TestCmp_Template_div_click_0_listener\(\) \{\s*return 123;\s*\}\);"#)
            .unwrap()
            .is_match(&env.get_contents("test.js"))
    );
}

#[test]
fn should_accept_dynamic_host_attribute_bindings() {
    let mut env = setup_env();
    env.write("other.d.ts", "export declare const foo: any;");
    env.write(
        "test.ts",
        r#"
      import {Component} from '@angular/core';
      import {foo} from './other';

      const test = foo.bar();

      @Component({
        selector: 'test',
        template: '',
        host: {
          'test': test,
        },
      })
      export class TestCmp {}
    "#,
    );
    env.drive_main();
    assert!(env.get_contents("test.js").contains(r#"hostAttrs: ["test", test]"#));
}

#[test]
fn should_accept_enum_values_as_host_bindings() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        enum HostBindings {
          Hello = 'foo'
        }

        @Component({
          selector: 'test',
          template: 'Test',
          host: {
            '[attr.hello]': HostBindings.Hello,
          },
        })
        class FooCmp {
          foo = 'test';
        }
    "#,
    );

    env.drive_main();
    assert!(env.get_contents("test.js").contains(r#"i0.ɵɵattribute("hello", ctx.foo)"#));
}

#[test]
fn should_generate_host_listeners_for_directives_within_host_bindings_section() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Directive, HostListener} from '@angular/core';

        @Directive({
          selector: '[test]',
        })
        class Dir {
          arg: any;

          @HostListener('change', ['$event', 'arg'])
          onChange(event: any, arg: any): void {}
        }
    "#,
    );

    env.drive_main();
    let expected = trim(
        r#"
      hostBindings: function Dir_HostBindings(rf, ctx) {
        if (rf & 1) {
          i0.ɵɵlistener("change", function Dir_change_HostBindingHandler($event) { return ctx.onChange($event, ctx.arg); });
        }
      }
    "#,
    );
    assert!(trim(&env.get_contents("test.js")).contains(&expected));
}

#[test]
fn should_report_diagnostics_for_invalid_host_binding_decorator_attribute_names() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Directive, HostBinding} from '@angular/core';

        @Directive({selector: '[test1]'})
        export class Dir1 {
          @HostBinding('attr.onclick') onClick = 'alert(1)';
        }

        @Directive({selector: '[test2]'})
        export class Dir2 {
          @HostBinding('attr.:onclick') colonOnClick = 'alert(1)';
        }

        @Directive({selector: '[test3]'})
        export class Dir3 {
          @HostBinding('attr.::onclick') doubleColonOnClick = 'alert(1)';
        }

        @Directive({selector: '[test4]'})
        export class Dir4 {
          @HostBinding('attr.svg:onclick') svgOnClick = 'alert(1)';
        }

        @Directive({selector: '[test5]'})
        export class Dir5 {
          @HostBinding('attr.:href') colonHref = 'javascript:alert(1)';
        }

        @Directive({selector: '[test6]'})
        export class Dir6 {
          @HostBinding('attr.::href') doubleColonHref = 'javascript:alert(1)';
        }
      "#,
    );

    let errors = env.drive_diagnostics();
    let messages: Vec<String> = errors
        .iter()
        .map(ngrs_ngtsc::diagnostics::NgDiagnostic::flatten_message)
        .collect();
    assert_eq!(
        messages,
        vec![
            "Binding to event attribute 'onclick' is disallowed for security reasons, please use (click)=...",
            "Invalid attribute name ':onclick'. Attribute names cannot start with a colon.",
            "Invalid attribute name '::onclick'. Attribute names cannot start with a colon.",
            "Binding to event attribute 'svg:onclick' is disallowed for security reasons, please use (click)=...",
            "Invalid attribute name ':href'. Attribute names cannot start with a colon.",
            "Invalid attribute name '::href'. Attribute names cannot start with a colon.",
        ]
    );
}

#[test]
fn should_allow_host_binding_with_colon_variant_class_and_style_bindings() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Directive, HostBinding} from '@angular/core';

        @Directive({selector: '[test]'})
        export class Dir {
          @HostBinding('class.hover:online') isOnline = true;
          @HostBinding('style.color:only') colorOnly = 'red';
        }
      "#,
    );

    assert!(env.drive_diagnostics().is_empty());
}

#[test]
fn should_report_diagnostics_for_event_bindings_with_style_or_class_prefix() {
    let mut env = setup_env();
    env.tsconfig(json!({ "typeCheckHostBindings": false }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Directive} from '@angular/core';

        @Directive({
          selector: '[test1]',
          host: {
            '[style!:onclick]': 'handler',
          },
        })
        export class Dir1 {
          handler = 'alert(1)';
        }

        @Directive({
          selector: '[test2]',
          host: {
            '[class!:onclick]': 'handler',
          },
        })
        export class Dir2 {
          handler = 'alert(1)';
        }
      "#,
    );

    let errors = env.drive_diagnostics();
    let messages: Vec<String> = errors.iter().map(|e| e.message_text.to_string()).collect();
    assert_eq!(messages.len(), 2, "{messages:#?}");
    assert!(messages[0].contains("style!:onclick"), "{messages:#?}");
    assert!(messages[1].contains("class!:onclick"), "{messages:#?}");
}

#[test]
fn should_emit_important_and_style_class_host_property_bindings_without_special_styling_handling()
{
    let mut env = setup_env();
    env.tsconfig(json!({ "typeCheckHostBindings": false }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Directive, HostBinding} from '@angular/core';

        @Directive({
          selector: '[test]',
          host: {
            '[innerHTML!important]': 'html',
            '[style!important]': 'styles',
            '[class!important]': 'classes',
            '[style!foo]': 'styleFoo',
            '[class!foo]': 'classFoo',
            '[style.width!important]': 'width',
            '[style.width.px!important]': 'widthPx',
            '[style.backgroundColor!important]': 'bgColor',
            '[style.--myVar!important]': 'myVar',
            '[class.active!important]': 'isActive',
          },
        })
        export class Dir {
          html = '<b>bold</b>';
          styles = {color: 'red'};
          classes = {active: true};
          styleFoo = 'red';
          classFoo = true;
          width = '100px';
          widthPx = 100;
          bgColor = 'red';
          myVar = 'blue';
          isActive = true;

          @HostBinding('href!important') href = 'javascript:alert(1)';
        }
      "#,
    );

    env.drive_main();
    let js_contents = env.get_contents("test.js");
    assert!(
        js_contents.contains(
            r#"i0.ɵɵdomProperty("innerHTML!important", ctx.html)("style!important", ctx.styles)("class!important", ctx.classes)("style!foo", ctx.styleFoo)("class!foo", ctx.classFoo)("href!important", ctx.href);"#
        ),
        "js:\n{js_contents}"
    );
    assert!(!js_contents.contains("ɵɵstyleMap"), "js:\n{js_contents}");
    assert!(!js_contents.contains("ɵɵclassMap"), "js:\n{js_contents}");
    assert!(
        js_contents.contains(
            r#"i0.ɵɵstyleProp("width", ctx.width)("width", ctx.widthPx, "px")("background-color", ctx.bgColor)("--myVar", ctx.myVar);"#
        ),
        "js:\n{js_contents}"
    );
    assert!(
        js_contents.contains(r#"i0.ɵɵclassProp("active", ctx.isActive);"#),
        "js:\n{js_contents}"
    );
}

#[test]
fn should_report_ng8002_diagnostics_for_important_and_style_class_host_property_bindings_when_type_check_host_bindings_is_enabled(
) {
    let mut env = setup_env();
    env.tsconfig(json!({ "typeCheckHostBindings": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Directive, HostBinding} from '@angular/core';

        @Directive({
          selector: '[test]',
          host: {
            '[innerHTML!important]': 'html',
            '[style!important]': 'styles',
            '[class!important]': 'classes',
            '[style!foo]': 'styleFoo',
            '[class!foo]': 'classFoo',
            '[style.width!important]': 'width',
            '[style.width.px!important]': 'widthPx',
            '[style.backgroundColor!important]': 'bgColor',
            '[style.--myVar!important]': 'myVar',
            '[class.active!important]': 'isActive',
          },
        })
        export class Dir {
          html = '<b>bold</b>';
          styles = {color: 'red'};
          classes = {active: true};
          styleFoo = 'red';
          classFoo = true;
          width = '100px';
          widthPx = 100;
          bgColor = 'red';
          myVar = 'blue';
          isActive = true;

          @HostBinding('href!important') href = 'javascript:alert(1)';
        }
      "#,
    );

    let errors = env.drive_diagnostics();
    let codes: Vec<i32> = errors.iter().map(|e| e.code).collect();
    assert_eq!(
        codes,
        vec![ng_error_code(ErrorCode::SchemaInvalidAttribute); 6],
        "{errors:#?}"
    );
}

#[test]
fn should_use_proper_default_value_for_preserve_whitespaces_config_param() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
      import {Component} from '@angular/core';
       @Component({
        selector: 'test',
        preserveWhitespaces: false,
        template: `
          <div>
            Template with whitespaces
          </div>
        `
      })
      class FooCmp {}
    "#,
    );
    env.drive_main();
    assert!(env.get_contents("test.js").contains(r#"text(1, " Template with whitespaces ");"#));
}

#[test]
fn should_take_preserve_whitespaces_config_option_into_account() {
    let mut env = setup_env();
    env.tsconfig(json!({ "preserveWhitespaces": true }), None, None);
    env.write(
        "test.ts",
        r#"
      import {Component} from '@angular/core';
       @Component({
        selector: 'test',
        template: `
          <div>
            Template with whitespaces
          </div>
        `
      })
      class FooCmp {}
    "#,
    );
    env.drive_main();
    assert!(
        Regex::new(r#"text\(2, ['"]\\n            Template with whitespaces\\n          ['"]\);"#)
            .unwrap()
            .is_match(&env.get_contents("test.js"))
    );
}

#[test]
fn components_preserve_whitespaces_should_override_the_one_defined_in_config() {
    let mut env = setup_env();
    env.tsconfig(json!({ "preserveWhitespaces": true }), None, None);
    env.write(
        "test.ts",
        r#"
      import {Component} from '@angular/core';
       @Component({
        selector: 'test',
        preserveWhitespaces: false,
        template: `
          <div>
            Template with whitespaces
          </div>
        `
      })
      class FooCmp {}
    "#,
    );
    env.drive_main();
    assert!(env.get_contents("test.js").contains(r#"text(1, " Template with whitespaces ");"#));
}

#[test]
fn should_use_proper_default_value_for_i18n_use_external_ids_config_param() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
      import {Component} from '@angular/core';
       @Component({
        selector: 'test',
        template: '<div i18n>Some text</div>'
      })
      class FooCmp {}
    "#,
    );
    env.drive_main();
    assert!(env.get_contents("test.js").contains("MSG_EXTERNAL_8321000940098097247$$TEST_TS_0"));
}

#[test]
fn should_take_i18n_use_external_ids_config_option_into_account() {
    let mut env = setup_env();
    env.tsconfig(json!({ "i18nUseExternalIds": false }), None, None);
    env.write(
        "test.ts",
        r#"
      import {Component} from '@angular/core';
       @Component({
        selector: 'test',
        template: '<div i18n>Some text</div>'
      })
      class FooCmp {}
    "#,
    );
    env.drive_main();
    assert!(!env.get_contents("test.js").contains("MSG_EXTERNAL_"));
}

#[test]
fn should_render_legacy_ids_when_enable_i18n_legacy_message_id_format_is_not_false() {
    let mut env = setup_env();
    env.tsconfig(json!({}), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';
        @Component({
          selector: 'test',
          template: '<div i18n>Some text</div>'
        })
        class FooCmp {}"#,
    );
    env.drive_main();
    let js_contents = env.get_contents("test.js");
    assert!(
        js_contents.contains(
            "`:\u{241F}5dbba0a3da8dff890e20cf76eb075d58900fbcd3\u{241F}8321000940098097247:Some text`"
        ),
        "{js_contents}"
    );
}

#[test]
fn should_render_custom_id_and_legacy_ids_if_enable_i18n_legacy_message_id_format_is_not_false() {
    let mut env = setup_env();
    env.tsconfig(json!({ "i18nFormatIn": "xlf" }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';
        @Component({
          selector: 'test',
          template: '<div i18n="@@custom">Some text</div>'
        })
        class FooCmp {}"#,
    );
    env.drive_main();
    let js_contents = env.get_contents("test.js");
    assert!(
        js_contents.contains(
            ":@@custom\u{241F}5dbba0a3da8dff890e20cf76eb075d58900fbcd3\u{241F}8321000940098097247:Some text"
        ),
        "{js_contents}"
    );
}

#[test]
fn should_not_render_legacy_ids_when_enable_i18n_legacy_message_id_format_is_set_to_false() {
    let mut env = setup_env();
    env.tsconfig(json!({ "enableI18nLegacyMessageIdFormat": false, "i18nInFormat": "xmb" }), None, None);
    env.write(
        "test.ts",
        r#"
     import {Component} from '@angular/core';
     @Component({
       selector: 'test',
       template: '<div i18n>Some text</div>'
     })
     class FooCmp {}"#,
    );
    env.drive_main();
    assert!(!env.get_contents("test.js").contains(":Some text"));
}

#[test]
fn should_also_render_legacy_ids_for_icus_when_normal_messages_are_using_legacy_ids() {
    let mut env = setup_env();
    env.tsconfig(json!({ "i18nInFormat": "xliff" }), None, None);
    env.write(
        "test.ts",
        r#"
     import {Component} from '@angular/core';
     @Component({
       selector: 'test',
       template: '<div i18n="@@custom">Some text {age, plural, 10 {ten} other {other}}</div>'
     })
     class FooCmp {
       age = 1;
     }"#,
    );
    env.drive_main();
    let js_contents = env.get_contents("test.js");
    assert!(
        js_contents.contains(
            ":\u{241F}720ba589d043a0497ac721ff972f41db0c919efb\u{241F}3221232817843005870:{VAR_PLURAL, plural, 10 {ten} other {other}}"
        ),
        "{js_contents}"
    );
    assert!(
        js_contents.contains(
            ":@@custom\u{241F}dcb6170595f5d548a3d00937e87d11858f51ad04\u{241F}7419139165339437596:Some text"
        ),
        "{js_contents}"
    );
}

#[test]
fn should_handle_encapsulation_field() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
      import {Component, ViewEncapsulation} from '@angular/core';
      @Component({
        selector: 'comp-a',
        template: '...',
        encapsulation: ViewEncapsulation.None
      })
      class CompA {}
    "#,
    );
    env.drive_main();
    assert!(env.get_contents("test.js").contains("encapsulation: 2"));
}

#[test]
fn should_throw_if_encapsulation_contains_invalid_value() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
      import {Component} from '@angular/core';
      @Component({
        selector: 'comp-a',
        template: '...',
        // @ts-ignore
        encapsulation: 'invalid-value'
      })
      class CompA {}
    "#,
    );
    let errors = env.drive_diagnostics();
    assert_eq!(errors.len(), 1, "{errors:#?}");
    let msg = errors[0].flatten_message();
    assert!(msg.contains("encapsulation must be a member of ViewEncapsulation enum from @angular/core"));
    assert!(msg.contains("Value is of type 'string'."));
}

#[test]
fn should_handle_change_detection_field_with_default_value_on_push() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
      import {Component, ChangeDetectionStrategy} from '@angular/core';
      @Component({
        selector: 'comp-a',
        template: '...',
        changeDetection: ChangeDetectionStrategy.OnPush
      })
      class CompA {}
    "#,
    );
    env.drive_main();
    assert!(!env.get_contents("test.js").contains("changeDetection: 0"));
}

#[test]
fn should_handle_change_detection_field() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
      import {Component, ChangeDetectionStrategy} from '@angular/core';
      @Component({
        selector: 'comp-a',
        template: '...',
        changeDetection: ChangeDetectionStrategy.Eager
      })
      class CompA {}
    "#,
    );
    env.drive_main();
    assert!(env.get_contents("test.js").contains("changeDetection: 1"));
}

#[test]
fn should_throw_if_change_detection_contains_invalid_value() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
      import {Component} from '@angular/core';
      @Component({
        selector: 'comp-a',
        template: '...',
        // @ts-ignore
        changeDetection: 'invalid-value'
      })
      class CompA {}
    "#,
    );
    let errors = env.drive_diagnostics();
    assert_eq!(errors.len(), 1, "{errors:#?}");
    let msg = errors[0].flatten_message();
    assert!(msg.contains("changeDetection must be a member of ChangeDetectionStrategy enum from @angular/core"));
    assert!(msg.contains("Value is of type 'string'."));
}

#[test]
fn should_ignore_empty_bindings() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
      import {Component} from '@angular/core';
       @Component({
        selector: 'test',
        template: '<div [class]></div>'
      })
      class FooCmp {}
    "#,
    );
    env.drive_main();
    assert!(!env.get_contents("test.js").contains("i0.ɵɵproperty"));
}

#[test]
fn should_correctly_recognize_local_symbols() {
    let mut env = setup_env();
    env.write(
        "module.ts",
        r#"
        import {NgModule} from '@angular/core';
        import {Dir, Comp} from './test';

        @NgModule({
          declarations: [Dir, Comp],
          exports: [Dir, Comp],
        })
        class Module {}
    "#,
    );
    env.write(
        "test.ts",
        r#"
        import {Component, Directive} from '@angular/core';

        @Directive({
          selector: '[dir]',
          standalone: false,
        })
        export class Dir {}

        @Component({
          selector: 'test',
          template: '<div dir>Test</div>',
          standalone: false,
        })
        export class Comp {}
    "#,
    );
    env.drive_main();
    assert!(
        !Regex::new(r#"import \* as i[0-9] from ['"]\./test['"]"#)
            .unwrap()
            .is_match(&env.get_contents("test.js"))
    );
}

#[test]
fn should_generate_export_as_declarations() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Directive} from '@angular/core';

        @Directive({
          selector: '[test]',
          exportAs: 'foo',
          standalone: false,
        })
        class Dir {}
    "#,
    );
    env.drive_main();
    assert!(env.get_contents("test.js").contains(r#"exportAs: ["foo"]"#));
}

#[test]
fn should_generate_multiple_export_as_declarations() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Directive} from '@angular/core';

        @Directive({
          selector: '[test]',
          exportAs: 'foo, bar',
          standalone: false,
        })
        class Dir {}
    "#,
    );
    env.drive_main();
    assert!(env.get_contents("test.js").contains(r#"exportAs: ["foo", "bar"]"#));
}

#[test]
fn should_compile_a_banana_in_a_box_inside_of_a_template() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictTemplates": false }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          template: '<div *tmpl [(bananaInABox)]="prop"></div>',
          selector: 'test',
          standalone: false,
        })
        class TestCmp {}
    "#,
    );
    env.drive_main();
}

#[test]
fn generates_inherited_factory_definitions() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Injectable} from '@angular/core';

        class Dep {}

        @Injectable()
        class Base {
          constructor(dep: Dep) {}
        }

        @Injectable()
        class Child extends Base {}

        @Injectable()
        class GrandChild extends Child {
          constructor() {
            super(null!);
          }
        }
    "#,
    );

    env.drive_main();
    let js_contents = env.get_contents("test.js");
    assert!(
        Regex::new(r"function Base_Factory\(__ngFactoryType__\) \{ (?:/\* @ts-ignore \*/\s*)?return new \(__ngFactoryType__ \|\| Base\)\(i0\.ɵɵinject\(Dep\)\); \}")
            .unwrap()
            .is_match(&js_contents)
    );
    assert!(
        Regex::new(r"\(\(\) => \{\s*let ɵChild_BaseFactory;\s*return function Child_Factory\(__ngFactoryType__\) \{\s*return \(ɵChild_BaseFactory \|\| \(ɵChild_BaseFactory = i0\.ɵɵgetInheritedFactory\(Child\)\)\)\(\(?__ngFactoryType__ \|\| Child\)?\);\s*\};\s*\}\)\(\);")
            .unwrap()
            .is_match(&js_contents),
        "{js_contents}"
    );
    assert!(js_contents.contains(
        "function GrandChild_Factory(__ngFactoryType__) { return new (__ngFactoryType__ || GrandChild)(); }"
    ));
}

#[test]
fn generates_base_factories_for_directives() {
    let mut env = setup_env();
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
    assert!(
        Regex::new(r"/\*@__PURE__\*/ \(\(\) => \{\s*let ɵDir_BaseFactory;\s*return function Dir_Factory\(__ngFactoryType__\) \{\s*return \(ɵDir_BaseFactory \|\| \(ɵDir_BaseFactory = i0\.ɵɵgetInheritedFactory\(Dir\)\)\)\(\(?__ngFactoryType__ \|\| Dir\)?\);\s*\};\s*\}\)\(\);")
            .unwrap()
            .is_match(&env.get_contents("test.js"))
    );
}

#[test]
fn should_wrap_directives_in_component_metadata_in_closure_when_forward_references_are_present() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component, NgModule} from '@angular/core';

        @Component({
          selector: 'cmp-a',
          template: '<cmp-b></cmp-b>',
          standalone: false,
        })
        class CmpA {}

        @Component({
          selector: 'cmp-b',
          template: 'This is B',
          standalone: false,
        })
        class CmpB {}

        @NgModule({
          declarations: [CmpA, CmpB],
        })
        class Module {}
    "#,
    );
    env.drive_main();
    assert!(env.get_contents("test.js").contains("dependencies: () => [CmpB]"));
}

#[test]
fn should_wrap_set_class_metadata_in_iife_with_ng_dev_mode_guard() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Injectable} from '@angular/core';

        @Injectable({providedIn: 'root'})
        export class Service {}
      "#,
    );
    env.drive_main();
    let js_contents = trim(&env.get_contents("test.js"));
    assert!(
        Regex::new(r#"\(\(\) => \{ \(typeof ngDevMode === "undefined" \|\| ngDevMode\) && i0\.ɵsetClassMetadata\(Service, \[\{ type: Injectable, args: \[\{ providedIn: ['"]root['"] \}\] \}\], null, null\); \}\)\(\);"#)
            .unwrap()
            .is_match(&js_contents),
        "{js_contents}"
    );
}

#[test]
fn should_not_include_schemas_in_component_and_module_defs() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component, NgModule, NO_ERRORS_SCHEMA} from '@angular/core';
        @Component({
          selector: 'comp',
          template: '<custom-el></custom-el>',
          standalone: false,
        })
        class MyComp {}
        @NgModule({
          declarations: [MyComp],
          schemas: [NO_ERRORS_SCHEMA],
        })
        class MyModule {}
      "#,
    );
    env.drive_main();
    let js_contents = trim(&env.get_contents("test.js"));
    assert!(js_contents.contains(&trim(
        r#"
        MyComp.ɵcmp = /*@__PURE__*/ i0.ɵɵdefineComponent({
          type: MyComp,
          selectors: [["comp"]],
          standalone: false,
          decls: 1,
          vars: 0,
          template: function MyComp_Template(rf, ctx) {
            if (rf & 1) {
              i0.ɵɵelement(0, "custom-el");
            }
          },
          encapsulation: 2
        });
      "#
    )));
    assert!(js_contents.contains("MyModule.ɵmod = /*@__PURE__*/ i0.ɵɵdefineNgModule({ type: MyModule });"));
}

const ALL_TYPES_SNIPPET: &str = r#"
      import {Component, Directive, Injectable, NgModule, Pipe} from '@angular/core';

      @Component({selector: 'cmp', template: 'I am a component!', standalone: false}) class TestComponent {}
      @Directive({selector: 'dir', standalone: false}) class TestDirective {}
      @Injectable() class TestInjectable {}
      @NgModule({declarations: [TestComponent, TestDirective]}) class TestNgModule {}
      @Pipe({name: 'pipe', standalone: false}) class TestPipe {}
"#;

#[test]
fn should_emit_set_ngmodule_scope_calls_for_ngmodules_by_default() {
    let mut env = setup_env();
    env.write("test.ts", ALL_TYPES_SNIPPET);
    env.drive_main();
    assert!(env.get_contents("test.js").contains("ɵsetNgModuleScope(TestNgModule, "));
}

#[test]
fn should_emit_set_ngmodule_scope_calls_for_ngmodules_when_support_jit_mode_is_true() {
    let mut env = setup_env();
    env.tsconfig(json!({ "supportJitMode": true }), None, None);
    env.write("test.ts", ALL_TYPES_SNIPPET);
    env.drive_main();
    assert!(env.get_contents("test.js").contains("ɵsetNgModuleScope(TestNgModule, "));
}

#[test]
fn should_not_emit_set_ngmodule_scope_calls_for_ngmodules_when_support_jit_mode_is_false() {
    let mut env = setup_env();
    env.tsconfig(json!({ "supportJitMode": false }), None, None);
    env.write("test.ts", ALL_TYPES_SNIPPET);
    env.drive_main();
    assert!(!env.get_contents("test.js").contains("ɵsetNgModuleScope("));
}

#[test]
fn should_emit_set_class_metadata_calls_for_all_types_by_default() {
    let mut env = setup_env();
    env.write("test.ts", ALL_TYPES_SNIPPET);
    env.drive_main();
    let js = env.get_contents("test.js");
    for cls in [
        "TestComponent",
        "TestDirective",
        "TestInjectable",
        "TestNgModule",
        "TestPipe",
    ] {
        assert!(js.contains(&format!("ɵsetClassMetadata({cls}, ")));
    }
}

#[test]
fn should_emit_set_class_metadata_calls_for_all_types_when_support_test_bed_is_true() {
    let mut env = setup_env();
    env.tsconfig(json!({ "supportTestBed": true }), None, None);
    env.write("test.ts", ALL_TYPES_SNIPPET);
    env.drive_main();
    let js = env.get_contents("test.js");
    for cls in [
        "TestComponent",
        "TestDirective",
        "TestInjectable",
        "TestNgModule",
        "TestPipe",
    ] {
        assert!(js.contains(&format!("ɵsetClassMetadata({cls}, ")));
    }
}

#[test]
fn should_not_emit_set_class_metadata_calls_for_all_types_when_support_test_bed_is_false() {
    let mut env = setup_env();
    env.tsconfig(json!({ "supportTestBed": false }), None, None);
    env.write("test.ts", ALL_TYPES_SNIPPET);
    env.drive_main();
    assert!(!env.get_contents("test.js").contains("ɵsetClassMetadata("));
}

#[test]
fn should_use_imported_types_in_set_class_metadata_if_they_can_be_represented_as_values() {
    let mut env = setup_env();
    env.write("types.ts", "export class MyTypeA {}\nexport class MyTypeB {}");
    env.write(
        "test.ts",
        r#"
      import {Component, Inject, Injectable} from '@angular/core';
      import {MyTypeA, MyTypeB} from './types';

      @Injectable({providedIn: 'root'})
      export class SomeService {
        constructor(arg: MyTypeA) {}
      }

      @Component({
        selector: 'some-comp',
        template: '...',
      })
      export class SomeComp {
        constructor(@Inject('arg-token') arg: MyTypeB) {}
      }
    "#,
    );
    env.drive_main();
    let js = trim(&env.get_contents("test.js"));
    assert!(set_class_metadata_reg_exp(r"type: (?:i1\.MyTypeA|MyTypeA)").is_match(&js));
    assert!(set_class_metadata_reg_exp(r"type: (?:i1\.MyTypeB|MyTypeB)").is_match(&js));
}

#[test]
fn should_use_imported_types_in_set_class_metadata_when_imported_as_namespace() {
    let mut env = setup_env();
    env.write("types.ts", "export class MyTypeA {}\nexport class MyTypeB {}");
    env.write(
        "test.ts",
        r#"
         import {Component, Inject, Injectable} from '@angular/core';
         import * as types from './types';

         @Injectable({providedIn: 'root'})
         export class SomeService {
           constructor(arg: types.MyTypeA) {}
         }

         @Component({
           selector: 'some-comp',
           template: '...',
         })
         export class SomeComp {
           constructor(@Inject('arg-token') arg: types.MyTypeB) {}
         }
      "#,
    );
    env.drive_main();
    let js = trim(&env.get_contents("test.js"));
    assert!(set_class_metadata_reg_exp(r"type: (?:i1|types)\.MyTypeA").is_match(&js));
    assert!(set_class_metadata_reg_exp(r"type: (?:i1|types)\.MyTypeB").is_match(&js));
}

#[test]
fn should_use_default_imported_types_if_they_can_be_represented_as_values() {
    let mut env = setup_env();
    env.write(
        "types.ts",
        "export default class Default {}\nexport class Other {}",
    );
    env.write(
        "test.ts",
        r#"
            import {Component} from '@angular/core';
            import {Other} from './types';
            import Default from './types';

            @Component({selector: 'test', template: 'test'})
            export class SomeCmp {
              constructor(arg: Default, other: Other) {}
            }
         "#,
    );
    env.drive_main();
    let js = trim(&env.get_contents("test.js"));
    assert!(js.contains("i0.ɵɵdirectiveInject(Default)"), "{js}");
    assert!(Regex::new(r"i0\.ɵɵdirectiveInject\((?:i1\.Other|Other)\)").unwrap().is_match(&js));
    assert!(set_class_metadata_reg_exp("type: Default").is_match(&js));
    assert!(set_class_metadata_reg_exp(r"type: (?:i1\.Other|Other)").is_match(&js));
}

#[test]
fn should_not_throw_when_using_an_svg_specific_title_tag() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component, NgModule} from '@angular/core';
        @Component({
          template: `
            <svg>
              <rect>
                <svg:title>I'm a title tag</svg:title>
              </rect>
            </svg>
          `,
          standalone: false,
        })
        export class SvgCmp {}
        @NgModule({
          declarations: [SvgCmp],
        })
        export class SvgModule {}
      "#,
    );
    assert!(env.drive_diagnostics().is_empty());
}



#[test]
fn namespace_support_should_generate_correct_imports_using_namespace_import() {
    let mut env = setup_env();
    env.write(
        "/node_modules/ns/index.d.ts",
        r#"
              export declare class Zero {}
              export declare namespace one {
                export declare class One {}
              }
              export declare namespace one.two {
                export declare class Two {}
              }
           "#,
    );
    env.write(
        "test.ts",
        r#"
              import {Injectable} from '@angular/core';
              import * as ns from 'ns';

              @Injectable()
              export class MyService {
                constructor(
                  zero: ns.Zero,
                  one: ns.one.One,
                  two: ns.one.two.Two,
                ) {}
              }
           "#,
    );

    env.drive_main();
    let js = trim(&env.get_contents("test.js"));
    assert!(Regex::new(r"i0\.ɵɵinject\((?:i1|ns)\.Zero\)").unwrap().is_match(&js), "{js}");
    assert!(Regex::new(r"i0\.ɵɵinject\((?:i1|ns)\.one\.One\)").unwrap().is_match(&js), "{js}");
    assert!(Regex::new(r"i0\.ɵɵinject\((?:i1|ns)\.one\.two\.Two\)").unwrap().is_match(&js), "{js}");
    assert!(set_class_metadata_reg_exp(r"type: (?:i1|ns)\.Zero").is_match(&js));
    assert!(set_class_metadata_reg_exp(r"type: (?:i1|ns)\.one\.One").is_match(&js));
    assert!(set_class_metadata_reg_exp(r"type: (?:i1|ns)\.one\.two\.Two").is_match(&js));
}

#[test]
fn namespace_support_should_generate_correct_imports_using_named_imports() {
    let mut env = setup_env();
    env.write(
        "/node_modules/ns/index.d.ts",
        r#"
              export namespace ns {
                export declare class Zero {}
                export declare namespace one {
                  export declare class One {}
                }
                export declare namespace one.two {
                  export declare class Two {}
                }
              }
           "#,
    );
    env.write(
        "test.ts",
        r#"
              import {Injectable} from '@angular/core';
              import {ns} from 'ns';
              import {ns as alias} from 'ns';

              @Injectable()
              export class MyService {
                constructor(
                  zero: ns.Zero,
                  one: ns.one.One,
                  two: ns.one.two.Two,
                  aliasedZero: alias.Zero,
                  aliasedOne: alias.one.One,
                  aliasedTwo: alias.one.two.Two,
                ) {}
              }
           "#,
    );

    env.drive_main();
    let js = trim(&env.get_contents("test.js"));
    assert!(
        Regex::new(r"i0\.ɵɵinject\(i1\.ns\.Zero\), i0\.ɵɵinject\(i1\.ns\.one\.One\), i0\.ɵɵinject\(i1\.ns\.one\.two\.Two\), i0\.ɵɵinject\(i1\.ns\.Zero\), i0\.ɵɵinject\(i1\.ns\.one\.One\), i0\.ɵɵinject\(i1\.ns\.one\.two\.Two\)|i0\.ɵɵinject\(ns\.Zero\), i0\.ɵɵinject\(ns\.one\.One\), i0\.ɵɵinject\(ns\.one\.two\.Two\), i0\.ɵɵinject\(alias\.Zero\), i0\.ɵɵinject\(alias\.one\.One\), i0\.ɵɵinject\(alias\.one\.two\.Two\)")
            .unwrap()
            .is_match(&js),
        "{js}"
    );
}

#[test]
fn namespace_support_should_not_error_for_namespace_import_as_parameter_type_when_inject_is_used() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "/node_modules/foo/index.d.ts",
        r#"
          export = Foo;
          declare class Foo {}
          declare namespace Foo {}
        "#,
    );
    env.write(
        "test.ts",
        r#"
          import {Inject, Injectable, InjectionToken} from '@angular/core';
          import * as Foo from 'foo';

          export const TOKEN = new InjectionToken<Foo>('Foo');

          @Injectable()
          export class MyService {
            constructor(@Inject(TOKEN) foo: Foo) {}
          }
       "#,
    );

    env.drive_main();
    let js = trim(&env.get_contents("test.js"));
    assert!(js.contains("i0.ɵɵinject(TOKEN)"));
    assert!(set_class_metadata_reg_exp("type: undefined").is_match(&js));
}

#[test]
fn namespace_support_should_error_for_namespace_import_as_parameter_type_used_for_di() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "/node_modules/foo/index.d.ts",
        r#"
          export = Foo;
          declare class Foo {}
          declare namespace Foo {}
        "#,
    );
    env.write(
        "test.ts",
        r#"
          import {Injectable} from '@angular/core';
          import * as Foo from 'foo';

          @Injectable()
          export class MyService {
            constructor(foo: Foo) {}
          }
       "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "{diags:#?}");
    assert_eq!(diags[0].related_information.len(), 2);
    assert_eq!(
        diags[0].related_information[0].message_text,
        "This type corresponds with a namespace, which cannot be used as injection token."
    );
    assert_eq!(
        diags[0].related_information[1].message_text,
        "The namespace import occurs here."
    );
}

#[test]
fn should_use_undefined_in_set_class_metadata_if_types_cannot_be_represented_as_values() {
    let mut env = setup_env();
    env.write("types.ts", "export type MyType = Map<any, any>;");
    env.write(
        "test.ts",
        r#"
      import {Component, Inject} from '@angular/core';
      import {MyType} from './types';

      @Component({
        selector: 'some-comp',
        template: '...',
      })
      export class SomeComp {
        constructor(@Inject('arg-token') arg: MyType) {}
      }
    "#,
    );
    env.drive_main();
    let js = trim(&env.get_contents("test.js"));
    assert!(!js.contains("import { MyType } from './types';"));
    assert!(set_class_metadata_reg_exp("type: undefined").is_match(&js));
}

#[test]
fn should_use_undefined_in_set_class_metadata_for_const_enums() {
    let mut env = setup_env();
    env.write("keycodes.ts", "export const enum KeyCodes {A, B};");
    env.write(
        "test.ts",
        r#"
        import {Component, Inject} from '@angular/core';
        import {KeyCodes} from './keycodes';

        @Component({
          selector: 'some-comp',
          template: '...',
        })
        export class SomeComp {
          constructor(@Inject('arg-token') arg: KeyCodes) {}
        }
      "#,
    );
    env.drive_main();
    let js = trim(&env.get_contents("test.js"));
    assert!(!js.contains("import { KeyCodes } from './keycodes';"));
    assert!(set_class_metadata_reg_exp("type: undefined").is_match(&js));
}

#[test]
fn should_preserve_types_of_non_const_enums_in_set_class_metadata() {
    let mut env = setup_env();
    env.write("keycodes.ts", "export enum KeyCodes {A, B};");
    env.write(
        "test.ts",
        r#"
        import {Component, Inject} from '@angular/core';
        import {KeyCodes} from './keycodes';

        @Component({
          selector: 'some-comp',
          template: '...',
        })
        export class SomeComp {
          constructor(@Inject('arg-token') arg: KeyCodes) {}
        }
      "#,
    );
    env.drive_main();
    let js = trim(&env.get_contents("test.js"));
    assert!(set_class_metadata_reg_exp(r"type: (?:i1\.KeyCodes|KeyCodes)").is_match(&js));
}

#[test]
fn should_use_undefined_in_set_class_metadata_if_types_originate_from_type_only_imports() {
    let mut env = setup_env();
    env.write(
        "types.ts",
        "export default class {}\nexport class TypeOnlyOne {}\nexport class TypeOnlyTwo {}",
    );
    env.write(
        "test.ts",
        r#"
           import {Component, Inject} from '@angular/core';
           import type DefaultImport from './types';
           import type {TypeOnlyOne} from './types';
           import {type TypeOnlyTwo} from './types';
           import type * as types from './types';

           @Component({
             selector: 'some-comp',
             template: '...',
           })
           export class SomeComp {
             constructor(
               @Inject('token') namedImport: TypeOnlyOne,
               @Inject('token') defaultImport: DefaultImport,
               @Inject('token') namespacedImport: types.TypeOnlyOne,
               @Inject('token') typeOnlySpecifier: TypeOnlyTwo,
             ) {}
           }
        "#,
    );
    env.drive_main();
    let js = trim(&env.get_contents("test.js"));
    assert!(!js.contains("./types"));
    assert!(!js.contains("DefaultImport"));
    assert!(!js.contains("TypeOnlyOne"));
    assert!(!js.contains("TypeOnlyTwo"));
    assert!(set_class_metadata_reg_exp("type: undefined").is_match(&js));
}

#[test]
fn should_refer_to_reused_imports_through_their_module_in_common_js() {
    let mut env = setup_env();
    env.tsconfig(json!({}), Some(json!({ "module": "commonjs" })), None);
    env.write("types.ts", "export class Dep {}");
    env.write(
        "test.ts",
        r#"
            import {Injectable} from '@angular/core';
            import {Dep, Dep as Aliased} from './types';
            import * as types from './types';

            @Injectable()
            export class Service {
              constructor(dep: Dep, aliased: Aliased, member: types.Dep) {}
            }
         "#,
    );

    env.drive_main();
    let js_contents = trim(&env.get_contents("test.js"));
    assert!(
        js_contents.contains(
            "ɵɵinject(types_1.Dep), i0.ɵɵinject(types_1.Dep), i0.ɵɵinject(types.Dep)"
        ),
        "js:\n{js_contents}"
    );
    assert!(
        set_class_metadata_reg_exp(
            r"type: types_1\.Dep \}, \{ type: types_1\.Dep \}, \{ type: types\.Dep"
        )
        .is_match(&js_contents),
        "js:\n{js_contents}"
    );
}

#[test]
fn should_not_reuse_an_import_that_is_shadowed_where_the_class_is_declared() {
    let mut env = setup_env();
    env.write("types.ts", "export class Dep {}");
    env.write(
        "test.ts",
        r#"
            import {Injectable} from '@angular/core';
            import {Dep} from './types';

            export function createService() {
              const Dep = 'shadows the import';

              @Injectable()
              class Service {
                constructor(dep: Dep) {}
              }
              return [Service, Dep];
            }
         "#,
    );

    env.drive_main();
    let js_contents = trim(&env.get_contents("test.js"));
    assert!(
        js_contents.contains("import * as i1 from './types'")
            || js_contents.contains(r#"import * as i1 from "./types""#),
        "js:\n{js_contents}"
    );
    assert!(
        js_contents.contains("i0.ɵɵinject(i1.Dep)"),
        "js:\n{js_contents}"
    );
    assert!(
        set_class_metadata_reg_exp(r"type: i1\.Dep").is_match(&js_contents),
        "js:\n{js_contents}"
    );
}

#[test]
fn should_not_reuse_an_import_of_a_type_only_re_export() {
    let mut env = setup_env();
    env.write("types.ts", "export class Dep {} export class StarDep {}");
    env.write("barrel.ts", "export type {Dep} from './types';");
    env.write("star_barrel.ts", "export type * from './types';");
    env.write(
        "test.ts",
        r#"
           import {Inject, Injectable} from '@angular/core';
           import {Dep} from './barrel';
           import {StarDep} from './star_barrel';

           @Injectable()
           export class Service {
             constructor(@Inject('token') dep: Dep, @Inject('token') starDep: StarDep) {}
           }
        "#,
    );

    env.drive_main();
    let js_contents = trim(&env.get_contents("test.js"));
    assert!(!js_contents.contains("import { Dep } from"), "js:\n{js_contents}");
    assert!(
        !js_contents.contains("import { StarDep } from"),
        "js:\n{js_contents}"
    );
}

#[test]
fn should_not_throw_in_case_whitespaces_and_html_comments_are_present_inside_ng_content() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'cmp-a',
            template: `
              <ng-content>
                <!-- Some comments -->
              </ng-content>
            `,
          })
          class CmpA {}
       "#,
    );
    assert!(env.drive_diagnostics().is_empty());
}

#[test]
fn should_compile_a_template_using_multiple_directives_with_the_same_selector() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
      import {Component, Directive, NgModule} from '@angular/core';

      @Directive({
        selector: '[test]',
        standalone: false,
      })
      class DirA {}

      @Directive({
        selector: '[test]',
        standalone: false,
      })
      class DirB {}

      @Component({
        template: '<div test></div>',
        standalone: false,
      })
      class Cmp {}

      @NgModule({
        declarations: [Cmp, DirA, DirB],
      })
      class Module {}
  "#,
    );
    env.drive_main();
    assert!(Regex::new(r"dependencies: \[DirA,\s+DirB\]")
        .unwrap()
        .is_match(&env.get_contents("test.js")));
}

#[test]
fn cycle_detection_should_detect_simple_cycle_and_use_remote_component_scoping() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component, NgModule} from '@angular/core';
        import {NormalComponent} from './cyclic';

        @Component({
          selector: 'cyclic-component',
          template: 'Importing this causes a cycle',
          standalone: false,
        })
        export class CyclicComponent {}

        @NgModule({
          declarations: [NormalComponent, CyclicComponent],
        })
        export class Module {}
      "#,
    );
    env.write(
        "cyclic.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'normal-component',
          template: '<cyclic-component></cyclic-component>',
          standalone: false,
        })
        export class NormalComponent {}
      "#,
    );

    env.drive_main();
    let js_contents = env.get_contents("test.js");
    assert!(
        Regex::new(r"i\d\.ɵɵsetComponentScope\(NormalComponent,\s+\[CyclicComponent\],\s+\[\]\)")
            .unwrap()
            .is_match(&js_contents),
        "{js_contents}"
    );
    assert!(!js_contents.contains("/*__PURE__*/ i0.ɵɵsetComponentScope"));
}

#[test]
fn cycle_detection_should_detect_cycle_added_entirely_during_compilation() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {NgModule} from '@angular/core';
        import {ACmp} from './a';
        import {BCmp} from './b';

        @NgModule({declarations: [ACmp, BCmp]})
        export class Module {}
      "#,
    );
    env.write(
        "a.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'a-cmp',
          template: '<b-cmp></b-cmp>',
          standalone: false,
        })
        export class ACmp {}
      "#,
    );
    env.write(
        "b.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'b-cmp',
          template: '<a-cmp></a-cmp>',
          standalone: false,
        })
        export class BCmp {}
      "#,
    );
    env.drive_main();
    let a_js = env.get_contents("a.js");
    let b_js = env.get_contents("b.js");
    assert!(Regex::new(r#"import \* as i\d? from "\./b""#).unwrap().is_match(&a_js));
    assert!(!Regex::new(r#"import \* as i\d? from "\./a""#).unwrap().is_match(&b_js));
}

#[test]
fn cycle_detection_should_not_detect_potential_cycle_if_it_does_not_actually_happen() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {NgModule} from '@angular/core';
        import {ACmp} from './a';
        import {BCmp} from './b';

        @NgModule({declarations: [ACmp, BCmp]})
        export class Module {}
      "#,
    );
    env.write(
        "a.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'a-cmp',
          template: '<b-cmp></b-cmp>',
          standalone: false,
        })
        export class ACmp {}
      "#,
    );
    env.write(
        "b.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'b-cmp',
          template: 'does not use a-cmp',
          standalone: false,
        })
        export class BCmp {}
      "#,
    );
    env.drive_main();
    assert!(!env.get_contents("test.js").contains("setComponentScope"));
}

#[test]
fn cycle_detection_should_not_consider_type_only_import_clauses() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {NgModule} from '@angular/core';
        import {ACmp} from './a';
        import {BCmp} from './b';

        @NgModule({declarations: [ACmp, BCmp]})
        export class Module {}
      "#,
    );
    env.write(
        "a.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'a-cmp',
          template: '<b-cmp></b-cmp>',
          standalone: false,
        })
        export class ACmp {}
      "#,
    );
    env.write(
        "b.ts",
        r#"
        import {Component} from '@angular/core';
        import type {ACmp} from './a';

        @Component({
          selector: 'b-cmp',
          template: 'does not use a-cmp',
          standalone: false,
        })
        export class BCmp {
          a!: ACmp;
        }
      "#,
    );
    env.drive_main();
    assert!(!env.get_contents("test.js").contains("setComponentScope"));
}

#[test]
fn cycle_detection_should_not_consider_import_clauses_where_all_specifiers_are_type_only() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
              import {NgModule} from '@angular/core';
              import {SharedOne, SharedTwo} from './shared';
              import {CyclicCmp} from './cyclic';

              @NgModule({declarations: [SharedOne, SharedTwo, CyclicCmp]})
              export class Module {}
            "#,
    );
    env.write(
        "shared.ts",
        r#"
              import {Component} from '@angular/core';

              @Component({
                selector: 'shared-one-cmp',
                template: '<cyclic-cmp></cyclic-cmp>',
                standalone: false,
              })
              export class SharedOne {}

              @Component({
                selector: 'shared-two-cmp',
                template: '<cyclic-cmp></cyclic-cmp>',
                standalone: false,
              })
              export class SharedTwo {}
            "#,
    );
    env.write(
        "cyclic.ts",
        r#"
              import {Component} from '@angular/core';
              import {type SharedOne, type SharedTwo} from './shared';

              @Component({
                selector: 'cyclic-cmp',
                template: 'does not use shared components',
                standalone: false,
              })
              export class CyclicCmp {
                one!: SharedOne;
                two!: SharedTwo;
              }
            "#,
    );
    env.drive_main();
    assert!(!env.get_contents("test.js").contains("setComponentScope"));
}

#[test]
fn cycle_detection_should_only_pass_components_actually_used_to_set_component_scope() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, NgModule} from '@angular/core';
          import {NormalComponent} from './cyclic';
          import {OtherComponent} from './other';

          @Component({
            selector: 'cyclic-component',
            template: 'Importing this causes a cycle',
            standalone: false,
          })
          export class CyclicComponent {}

          @NgModule({
            declarations: [NormalComponent, CyclicComponent, OtherComponent],
          })
          export class Module {}
        "#,
    );
    env.write(
        "cyclic.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'normal-component',
            template: '<cyclic-component></cyclic-component>',
            standalone: false,
          })
          export class NormalComponent {}
        "#,
    );
    env.write(
        "other.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'other-component',
            template: 'An unused other component',
            standalone: false,
          })
          export class OtherComponent {}
        "#,
    );
    env.drive_main();
    assert!(
        !Regex::new(r"i\d\.ɵɵsetComponentScope\([^)]*OtherComponent[^)]*\)")
            .unwrap()
            .is_match(&env.get_contents("test.js"))
    );
}

#[test]
fn cycle_detection_should_detect_simple_cycle_and_fatally_error_if_doing_partial_compilation() {
    let mut env = setup_env();
    env.tsconfig(json!({ "compilationMode": "partial" }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component, NgModule} from '@angular/core';
        import {NormalComponent} from './cyclic';

        @Component({
          selector: 'cyclic-component',
          template: 'Importing this causes a cycle',
          standalone: false,
        })
        export class CyclicComponent {}

        @NgModule({
          declarations: [NormalComponent, CyclicComponent],
        })
        export class Module {}
      "#,
    );
    env.write(
        "cyclic.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'normal-component',
          template: '<cyclic-component></cyclic-component>',
          standalone: false,
        })
        export class NormalComponent {}
      "#,
    );

    let diagnostics = env.drive_diagnostics();
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].code, ng_error_code(ErrorCode::ImportCycleDetected));
    assert!(
        diagnostics[0].flatten_message().contains(
            "One or more import cycles would need to be created to compile this component, which is not supported by the current compiler configuration."
        )
    );
    assert_eq!(
        diagnostics[0]
            .related_information
            .iter()
            .map(|r| r.message_text.as_str())
            .collect::<Vec<_>>(),
        vec![
            "The component 'CyclicComponent' is used in the template but importing it would create a cycle: /cyclic.ts -> /test.ts -> /cyclic.ts"
        ]
    );
}

#[test]
fn local_refs_should_generate_error_when_unresolved_export_as() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            template: '<div #ref="unknownTarget"></div>',
          })
          export class TestCmp {}
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "{diags:#?}");
    assert!(diags[0]
        .flatten_message()
        .contains("No directive found with exportAs 'unknownTarget'."));
}

#[test]
fn diagnostic_guide_links_should_add_error_guide_links_only_to_diagnostics_that_have_guides() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template: '<not-known>{{value | missingPipe}}</not-known>',
          })
          export class Cmp {
            value = '';
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    let schema_diag = diags
        .iter()
        .find(|d| d.code == ng_error_code(ErrorCode::SchemaInvalidElement))
        .expect("schemaDiag");
    assert!(schema_diag
        .flatten_message()
        .contains(&format!("Find more at {ERROR_DETAILS_PAGE_BASE_URL}/NG8001")));

    let pipe_diag = diags
        .iter()
        .find(|d| d.code == ng_error_code(ErrorCode::MissingPipe))
        .expect("pipeDiag");
    assert!(!pipe_diag.flatten_message().contains("Find more at"));
}

#[test]
fn diagnostic_guide_links_should_add_error_guide_link_to_multiple_component_match_diagnostics() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: '[stroked-button]',
            template: '',
          })
          export class StrokedBtn {}

          @Component({
            selector: '[raised-button]',
            template: '',
          })
          export class RaisedBtn {}

          @Component({
            selector: 'test-cmp',
            template: '<button stroked-button raised-button></button>',
            imports: [StrokedBtn, RaisedBtn],
          })
          export class Cmp {}
        "#,
    );

    let diags = env.drive_diagnostics();
    let diag = diags
        .iter()
        .find(|d| d.code == ng_error_code(ErrorCode::MultipleMatchingComponents))
        .expect("multipleComponentsDiag");
    assert!(diag
        .flatten_message()
        .contains(&format!("Find more at {ERROR_DETAILS_PAGE_BASE_URL}/NG8023")));
}

#[test]
fn multiple_local_refs_should_not_throw_for_all_cases() {
    let cases = [
        "<div #ref></div><div #ref></div>",
        "<ng-container><div #ref></div></ng-container><div #ref></div>",
        "<ng-template><div #ref></div></ng-template><div #ref></div>",
        r#"<div *ngIf="visible" #ref></div><div #ref></div>"#,
        r#"<div *ngFor="let item of items" #ref></div><div #ref></div>"#,
    ];
    for (idx, template) in cases.iter().enumerate() {
        let mut env = setup_env();
        env.write(
            "test.ts",
            &format!(
                r#"
      import {{Component, NgModule}} from '@angular/core';

      @Component({{
        selector: 'my-cmp',
        template: `{template}`,
        standalone: false,
      }})
      class Cmp {{}}

      @NgModule({{declarations: [Cmp]}})
      class Module {{}}
    "#
            ),
        );
        let errors = env.drive_diagnostics();
        assert!(errors.is_empty(), "Case {idx} failed: {errors:#?}");
    }
}

#[test]
fn should_wrap_inputs_and_outputs_keys_if_they_contain_unsafe_characters() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
      import {Directive, Input} from '@angular/core';

      @Directive({
        selector: '[somedir]',
        inputs: ['track-type', 'track-name', 'inputTrackName', 'src.xl'],
        outputs: ['output-track-type', 'output-track-name', 'outputTrackName', 'output.event']
      })
      export class SomeDir {
        @Input('track-type') trackType!: string;
        @Input('track-name') trackName!: string;
      }
    "#,
    );
    env.drive_main();
    let expected = trim(
        r#"
      inputs: {
        "track-type": "track-type",
        "track-name": "track-name",
        inputTrackName: "inputTrackName",
        "src.xl": "src.xl",
        trackType: [0, "track-type", "trackType"],
        trackName: [0, "track-name", "trackName"]
      },
      outputs: {
        "output-track-type": "output-track-type",
        "output-track-name": "output-track-name",
        outputTrackName: "outputTrackName",
        "output.event": "output.event"
      }
    "#,
    );
    assert!(trim(&env.get_contents("test.js")).contains(&expected));
}

#[test]
fn should_generate_correct_declaration_for_class_members_decorated_with_input() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Directive, Input} from '@angular/core';

        @Directive({
          selector: '[dir]',
          standalone: false,
        })
        export class TestDir {
          @Input() noArgs: any;
          @Input('aliasedStringArg') stringArg: any;
          @Input({required: true}) requiredNoAlias: any;
          @Input({alias: 'aliasedRequiredWithAlias', required: true}) requiredWithAlias: any;
        }
      "#,
    );
    env.drive_main();
    let dts = trim(&env.get_contents("test.d.ts"));
    assert!(dts.contains(
        r#"static ɵdir: i0.ɵɵDirectiveDeclaration<TestDir, "[dir]", never, { "noArgs": { "alias": "noArgs"; "required": false; }; "stringArg": { "alias": "aliasedStringArg"; "required": false; }; "requiredNoAlias": { "alias": "requiredNoAlias"; "required": true; }; "requiredWithAlias": { "alias": "aliasedRequiredWithAlias"; "required": true; }; }, {}, never, never, false, never>;"#
    ));
}

#[test]
fn should_generate_correct_declaration_for_directives_using_inputs_array() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Directive} from '@angular/core';

        @Directive({
          selector: '[dir]',
          inputs: [
            'plain',
            'withAlias: aliasedWithAlias',
            {name: 'plainLiteral'},
            {name: 'aliasedLiteral', alias: 'alisedLiteralAlias'},
            {name: 'requiredLiteral', required: true},
            {name: 'requiredAlisedLiteral', alias: 'requiredAlisedLiteralAlias', required: true}
          ],
          standalone: false,
        })
        export class TestDir {
          plainLiteral: any;
          aliasedLiteral: any;
          requiredLiteral: any;
          requiredAlisedLiteral: any;
        }
      "#,
    );
    env.drive_main();
    let dts = trim(&env.get_contents("test.d.ts"));
    assert!(dts.contains(
        r#"static ɵdir: i0.ɵɵDirectiveDeclaration<TestDir, "[dir]", never, { "plain": { "alias": "plain"; "required": false; }; "withAlias": { "alias": "aliasedWithAlias"; "required": false; }; "plainLiteral": { "alias": "plainLiteral"; "required": false; }; "aliasedLiteral": { "alias": "alisedLiteralAlias"; "required": false; }; "requiredLiteral": { "alias": "requiredLiteral"; "required": true; }; "requiredAlisedLiteral": { "alias": "requiredAlisedLiteralAlias"; "required": true; }; }, {}, never, never, false, never>;"#
    ));
}

fn verify_ngmodule_invalid_error(
    env: &mut NgtscTestEnvironment,
    code: ErrorCode,
    expected_msg: &str,
) {
    let errors = env.drive_diagnostics();
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert_eq!(errors[0].code, ng_error_code(code));
    let mut full = errors[0].flatten_message();
    for rel in &errors[0].related_information {
        full.push(' ');
        full.push_str(&rel.message_text);
    }
    assert!(trim(&full).contains(expected_msg), "{full}");
}

#[test]
fn ngmodule_invalid_import_should_provide_hint_when_from_node_modules() {
    let mut env = setup_env();
    env.write("node_modules/external/index.d.ts", "export declare class NotAModule {}");
    env.write(
        "test.ts",
        r#"
          import {NgModule} from '@angular/core';
          import {NotAModule} from 'external';

          @NgModule({
            imports: [NotAModule],
          })
          export class Module {}
        "#,
    );
    verify_ngmodule_invalid_error(
        &mut env,
        ErrorCode::NgModuleInvalidImport,
        "This likely means that the library (external) which declares NotAModule is not compatible with Angular Ivy.",
    );
}

#[test]
fn ngmodule_invalid_import_should_provide_hint_when_from_local_library() {
    let mut env = setup_env();
    env.write("libs/external/index.d.ts", "export declare class NotAModule {}");
    env.write(
        "test.ts",
        r#"
          import {NgModule} from '@angular/core';
          import {NotAModule} from './libs/external';

          @NgModule({
            imports: [NotAModule],
          })
          export class Module {}
        "#,
    );
    verify_ngmodule_invalid_error(
        &mut env,
        ErrorCode::NgModuleInvalidImport,
        "This likely means that the dependency which declares NotAModule is not compatible with Angular Ivy.",
    );
}

#[test]
fn ngmodule_invalid_import_should_provide_hint_when_in_current_program() {
    let mut env = setup_env();
    env.write("invalid.ts", "export class NotAModule {}");
    env.write(
        "test.ts",
        r#"
          import {NgModule} from '@angular/core';
          import {NotAModule} from './invalid';

          @NgModule({
            imports: [NotAModule],
          })
          export class Module {}
        "#,
    );
    verify_ngmodule_invalid_error(
        &mut env,
        ErrorCode::NgModuleInvalidImport,
        "Is it missing an @NgModule annotation?",
    );
}

#[test]
fn ngmodule_invalid_import_should_report_if_ngmodule_imports_itself() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {NgModule} from '@angular/core';

          @NgModule({imports: [MyModule]})
          export class MyModule {}
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].flatten_message(), r#"NgModule "import" field contains a cycle"#);
}

#[test]
fn ngmodule_invalid_import_should_report_if_ngmodule_exports_itself() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {NgModule} from '@angular/core';

          @NgModule({exports: [MyModule]})
          export class MyModule {}
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].flatten_message(), r#"NgModule "export" field contains a cycle"#);
}

#[test]
fn ngmodule_invalid_import_should_report_if_ngmodule_imports_itself_transitively() {
    let mut env = setup_env();
    env.write(
        "dep-2.ts",
        r#"
          import {NgModule} from '@angular/core';
          import {MyModule} from './test';

          @NgModule({imports: [MyModule]})
          export class DepModule2 {}
        "#,
    );
    env.write(
        "dep.ts",
        r#"
          import {NgModule} from '@angular/core';
          import {DepModule2} from './dep-2';

          @NgModule({imports: [DepModule2]})
          export class DepModule {}
        "#,
    );
    env.write(
        "test.ts",
        r#"
          import {NgModule} from '@angular/core';
          import {DepModule} from './dep';

          @NgModule({imports: [DepModule]})
          export class MyModule {}
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 3, "{diags:#?}");
    assert!(diags
        .iter()
        .any(|d| d.flatten_message() == r#"NgModule "import" field contains a cycle"#));
}

#[test]
fn ngmodule_invalid_import_should_report_if_ngmodule_imports_itself_via_forward_ref() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {NgModule, forwardRef} from '@angular/core';

          @NgModule({imports: [forwardRef(() => MyModule)]})
          export class DepModule {}

          @NgModule({imports: [DepModule]})
          export class MyModule {}
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2, "{diags:#?}");
    assert_eq!(
        diags[0].flatten_message(),
        "This import contains errors, which may affect components that depend on this NgModule."
    );
    assert_eq!(diags[1].flatten_message(), r#"NgModule "import" field contains a cycle"#);
}

#[test]
fn ngmodule_invalid_import_should_report_if_ngmodule_imports_itself_via_nested_forward_ref() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {NgModule, forwardRef} from '@angular/core';

          @NgModule({imports: [forwardRef(() => ModB)]})
          class ModA {}

          @NgModule({imports: [forwardRef(() => ModC)]})
          class ModB {}

          @NgModule({imports: [ModB]})
          class ModC {}
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 3, "{diags:#?}");
    assert_eq!(diags[2].flatten_message(), r#"NgModule "import" field contains a cycle"#);
}

#[test]
fn external_directives_should_not_emit_multiple_references_to_the_same_directive() {
    let mut env = setup_env();
    env.write(
        "node_modules/external/index.d.ts",
        r#"
        import {ɵɵDirectiveDeclaration, ɵɵNgModuleDeclaration} from '@angular/core';

        export declare class ExternalDir {
          static ɵdir: ɵɵDirectiveDeclaration<ExternalDir, '[test]', never, never, never, never>;
        }

        export declare class ExternalModule {
          static ɵmod: ɵɵNgModuleDeclaration<ExternalModule, [typeof ExternalDir], never, [typeof ExternalDir]>;
        }
      "#,
    );
    env.write(
        "test.ts",
        r#"
        import {Component, NgModule} from '@angular/core';
        import {ExternalModule} from 'external';

        @Component({
          template: '<div test></div>',
          standalone: false,
        })
        class Cmp {}

        @NgModule({
          declarations: [Cmp],
          imports: [ExternalModule, ExternalModule],
        })
        class Module {}
      "#,
    );
    env.drive_main();
    assert!(env.get_contents("test.js").contains("dependencies: [i1.ExternalDir]"));
}

#[test]
fn external_directives_should_import_directives_by_their_external_name() {
    let mut env = setup_env();
    env.write(
        "node_modules/external/index.d.ts",
        r#"
        import {ɵɵDirectiveDeclaration, ɵɵNgModuleDeclaration} from '@angular/core';
        import {InternalDir} from './internal';

        export {InternalDir as ExternalDir} from './internal';

        export declare class ExternalModule {
          static ɵmod: ɵɵNgModuleDeclaration<ExternalModule, [typeof InternalDir], never, [typeof InternalDir]>;
        }
      "#,
    );
    env.write(
        "node_modules/external/internal.d.ts",
        r#"
        import {ɵɵDirectiveDeclaration} from '@angular/core';
        export declare class InternalDir {
          static ɵdir: ɵɵDirectiveDeclaration<InternalDir, '[test]', never, never, never, never>;
        }
      "#,
    );
    env.write(
        "test.ts",
        r#"
        import {Component, NgModule} from '@angular/core';
        import {ExternalModule} from 'external';

        @Component({
          template: '<div test></div>',
          standalone: false,
        })
        class Cmp {}

        @NgModule({
          declarations: [Cmp],
          imports: [ExternalModule],
        })
        class Module {}
      "#,
    );
    env.drive_main();
    assert!(env.get_contents("test.js").contains("dependencies: [i1.ExternalDir]"));
}

#[test]
fn preanalysis_phase_checks_should_throw_if_component_is_missing_template() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
            import {Component} from '@angular/core';

            @Component({
              selector: 'test',
            })
            export class TestCmp {}
          "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(
        diags[0].flatten_message(),
        "@Component is missing a template. Add either a `template` or `templateUrl`"
    );
    assert_eq!(diags[0].file.unwrap().file_name(), "/test.ts");
}

#[test]
fn preanalysis_phase_checks_should_throw_if_style_urls_is_defined_incorrectly() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
            import {Component} from '@angular/core';

            @Component({
              selector: 'test',
              template: '...',
              // @ts-ignore
              styleUrls: '...'
            })
            export class TestCmp {}
          "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    let msg = diags[0].flatten_message();
    assert!(msg.contains("styleUrls must be an array of strings"));
    assert!(msg.contains("Value is of type 'string'."));
    assert_eq!(diags[0].file.unwrap().file_name(), "/test.ts");
}

#[test]
fn flat_module_indices_should_generate_basic_flat_module_index() {
    let mut env = setup_env();
    env.tsconfig(json!({ "flatModuleOutFile": "flat.js" }), None, None);
    env.write("test.ts", r#"export const TEST = "this is a test";"#);

    env.drive_main();
    assert!(env.get_contents("flat.js").contains("export * from './test';"));
}

#[test]
fn flat_module_indices_should_determine_entrypoint_within_multiple_root_files() {
    let mut env = setup_env();
    env.tsconfig(json!({ "flatModuleOutFile": "flat.js" }), None, None);
    env.write("ignored.ts", r#"export const TEST = "this is ignored";"#);
    env.write("index.ts", r#"export const ENTRY = "this is the entry";"#);

    env.drive_main();
    assert!(env.get_contents("flat.js").contains("export * from './index';"));
}

#[test]
fn flat_module_indices_should_generate_flat_module_with_id() {
    let mut env = setup_env();
    env.tsconfig(json!({
            "flatModuleOutFile": "flat.js",
            "flatModuleId": "@mymodule"
        }), None, None);
    env.write("test.ts", r#"export const TEST = "this is a test";"#);

    env.drive_main();
    assert!(env
        .get_contents("flat.d.ts")
        .contains(r#"/// <amd-module name="@mymodule" />"#));
}

#[test]
fn flat_module_indices_should_generate_proper_flat_module_index_file_when_nested() {
    let mut env = setup_env();
    env.tsconfig(json!({ "flatModuleOutFile": "./public-api/index.js" }), None, None);
    env.write("test.ts", "export const SOME_EXPORT = 'some-export'");
    env.drive_main();
    assert!(env
        .get_contents("./public-api/index.js")
        .contains("export * from '../test';"));
}

#[test]
fn flat_module_indices_should_not_throw_if_flat_module_out_file_is_null() {
    let mut env = setup_env();
    env.tsconfig(json!({ "flatModuleOutFile": null }), None, None);
    env.write("test.ts", "export const SOME_EXPORT = 'some-export'");
    env.drive_main();
}

#[test]
fn flat_module_indices_should_not_produce_flat_module_index_if_flat_module_out_file_is_empty_string() {
    let mut env = setup_env();
    env.tsconfig(json!({ "flatModuleOutFile": "" }), None, None);
    env.write("test.ts", "export const SOME_EXPORT = 'some-export'");
    env.drive_main();
    env.assert_does_not_exist(".js");
    env.assert_does_not_exist(".d.ts");
}

#[test]
fn flat_module_indices_should_report_error_when_no_entrypoint_can_be_determined() {
    let mut env = setup_env();
    env.tsconfig(json!({ "flatModuleOutFile": "flat.js" }), None, None);
    env.write("test.ts", "export class Foo {}");
    env.write("test2.ts", "export class Bar {}");

    let errors = env.drive_diagnostics();
    assert_eq!(errors.len(), 1);
    assert_eq!(
        errors[0].flatten_message(),
        r#"Angular compiler option "flatModuleOutFile" requires one and only one .ts file in the "files" field."#
    );
}

#[test]
fn flat_module_indices_should_report_error_when_visible_directive_is_not_exported() {
    let mut env = setup_env();
    env.tsconfig(json!({ "flatModuleOutFile": "flat.js" }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Directive, NgModule} from '@angular/core';

        @Directive({
          selector: 'test',
          standalone: false,
        })
        class Dir {}

        @NgModule({declarations: [Dir], exports: [Dir]})
        export class Module {}
      "#,
    );
    let errors = env.drive_diagnostics();
    assert_eq!(errors.len(), 1);
    assert_eq!(
        errors[0].flatten_message(),
        "Unsupported private class Dir. This class is visible to consumers via Module -> Dir, but is not exported from the top-level library entrypoint."
    );
    assert_eq!(get_diagnostic_source_code(&errors[0]), "Dir");
}

#[test]
fn flat_module_indices_should_report_error_when_visible_host_directive_is_not_exported() {
    let mut env = setup_env();
    env.tsconfig(json!({ "flatModuleOutFile": "flat.js" }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Directive} from '@angular/core';

        @Directive()
        class HostDir {}

        @Directive({selector: 'test', hostDirectives: [HostDir]})
        export class Dir {}
      "#,
    );
    let errors = env.drive_diagnostics();
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].code, ng_error_code(ErrorCode::SymbolNotExported));
}

#[test]
fn flat_module_indices_should_report_error_when_deeply_visible_directive_is_not_exported() {
    let mut env = setup_env();
    env.tsconfig(json!({ "flatModuleOutFile": "flat.js" }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Directive, NgModule} from '@angular/core';

        @Directive({
          selector: 'test',
          standalone: false,
        })
        class Dir {}

        @NgModule({declarations: [Dir], exports: [Dir]})
        class DirModule {}

        @NgModule({exports: [DirModule]})
        export class Module {}
      "#,
    );
    let errors = env.drive_diagnostics();
    assert_eq!(errors.len(), 2);
    assert_eq!(
        errors[0].flatten_message(),
        "Unsupported private class DirModule. This class is visible to consumers via Module -> DirModule, but is not exported from the top-level library entrypoint."
    );
    assert_eq!(
        errors[1].flatten_message(),
        "Unsupported private class Dir. This class is visible to consumers via Module -> DirModule -> Dir, but is not exported from the top-level library entrypoint."
    );
}

#[test]
fn flat_module_indices_should_report_error_when_deeply_visible_module_is_not_exported() {
    let mut env = setup_env();
    env.tsconfig(json!({ "flatModuleOutFile": "flat.js" }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Directive, NgModule} from '@angular/core';

        @Directive({
          selector: 'test',
          standalone: false,
        })
        export class Dir {}

        @NgModule({declarations: [Dir], exports: [Dir]})
        class DirModule {}

        @NgModule({exports: [DirModule]})
        export class Module {}
      "#,
    );
    let errors = env.drive_diagnostics();
    assert_eq!(errors.len(), 1);
    assert_eq!(
        errors[0].flatten_message(),
        "Unsupported private class DirModule. This class is visible to consumers via Module -> DirModule, but is not exported from the top-level library entrypoint."
    );
}

#[test]
fn flat_module_indices_should_not_report_error_when_non_exported_module_is_imported_by_visible_one() {
    let mut env = setup_env();
    env.tsconfig(json!({ "flatModuleOutFile": "flat.js" }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Directive, NgModule} from '@angular/core';

        @Directive({
          selector: 'test',
          standalone: false,
        })
        class Dir {}

        @NgModule({declarations: [Dir], exports: [Dir]})
        class DirModule {}

        @NgModule({imports: [DirModule]})
        export class Module {}
      "#,
    );
    assert!(env.drive_diagnostics().is_empty());
}

#[test]
fn flat_module_indices_should_not_report_error_when_re_exporting_external_symbol() {
    let mut env = setup_env();
    env.tsconfig(json!({ "flatModuleOutFile": "flat.js" }), None, None);
    env.write(
        "test.ts",
        r#"
        import {NgModule} from '@angular/core';
        import {ExternalModule} from 'external';

        @NgModule({exports: [ExternalModule]})
        export class Module {}
      "#,
    );
    env.write(
        "node_modules/external/index.d.ts",
        r#"
        import {ɵɵDirectiveDeclaration, ɵɵNgModuleDeclaration} from '@angular/core';

        export declare class ExternalDir {
          static ɵdir: ɵɵDirectiveDeclaration<ExternalDir, '[test]', never, never, never, never>;
        }

        export declare class ExternalModule {
          static ɵmod: ɵɵNgModuleDeclaration<ExternalModule, [typeof ExternalDir], never, [typeof ExternalDir]>;
        }
      "#,
    );
    assert!(env.drive_diagnostics().is_empty());
}


#[test]
fn aliasing_reexports_should_reexport_directive_from_different_file_under_private_symbol_name() {
    let mut env = setup_env();
    env.tsconfig(json!({ "generateDeepReexports": true }), None, None);
    env.write(
        "dir.ts",
        r#"
          import {Directive} from '@angular/core';

          @Directive({
            selector: 'dir',
            standalone: false,
          })
          export class Dir {}
        "#,
    );
    env.write(
        "module.ts",
        r#"
          import {Directive, NgModule} from '@angular/core';
          import {Dir} from './dir';

          @Directive({
            selector: '[inline]',
            standalone: false,
          })
          export class InlineDir {}

          @NgModule({
            declarations: [Dir, InlineDir],
            exports: [Dir, InlineDir],
          })
          export class Module {}
        "#,
    );

    env.drive_main();
    let js = env.get_contents("module.js");
    let dts = env.get_contents("module.d.ts");
    assert!(js.contains(r#"export { Dir as ɵngExportɵModuleɵDir } from "./dir";"#), "{js}");
    assert!(!js.contains("ɵngExportɵModuleɵInlineDir"));
    assert!(dts.contains(r#"export { Dir as ɵngExportɵModuleɵDir } from "./dir";"#), "{dts}");
    assert!(!dts.contains("ɵngExportɵModuleɵInlineDir"));
}

#[test]
fn aliasing_reexports_should_reexport_directive_from_exported_ngmodule_under_private_symbol_name() {
    let mut env = setup_env();
    env.tsconfig(json!({ "generateDeepReexports": true }), None, None);
    env.write(
        "dir.ts",
        r#"
          import {Directive, NgModule} from '@angular/core';

          @Directive({
            selector: 'dir',
            standalone: false,
          })
          export class Dir {}

          @NgModule({
            declarations: [Dir],
            exports: [Dir],
          })
          export class DirModule {}
        "#,
    );
    env.write(
        "module.ts",
        r#"
          import {NgModule} from '@angular/core';
          import {DirModule} from './dir';

          @NgModule({
            exports: [DirModule],
          })
          export class Module {}
        "#,
    );

    env.drive_main();
    assert!(env
        .get_contents("module.js")
        .contains(r#"export { Dir as ɵngExportɵModuleɵDir } from "./dir";"#));
    assert!(env
        .get_contents("module.d.ts")
        .contains(r#"export { Dir as ɵngExportɵModuleɵDir } from "./dir";"#));
}

#[test]
fn aliasing_reexports_should_not_reexport_directive_not_exported_from_ngmodule() {
    let mut env = setup_env();
    env.tsconfig(json!({ "generateDeepReexports": true }), None, None);
    env.write(
        "dir.ts",
        r#"
             import {Directive} from '@angular/core';

             @Directive({
               selector: 'dir',
               standalone: false,
             })
             export class Dir {}
           "#,
    );
    env.write(
        "module.ts",
        r#"
             import {NgModule} from '@angular/core';
             import {Dir} from './dir';

             @NgModule({
               declarations: [Dir],
               exports: [],
             })
             export class Module {}
           "#,
    );

    env.drive_main();
    assert!(!env.get_contents("module.js").contains("ɵngExportɵModuleɵDir"));
    assert!(!env.get_contents("module.d.ts").contains("ɵngExportɵModuleɵDir"));
}

#[test]
fn aliasing_reexports_should_not_reexport_directive_already_exported() {
    let mut env = setup_env();
    env.tsconfig(json!({ "generateDeepReexports": true }), None, None);
    env.write(
        "dir.ts",
        r#"
          import {Directive} from '@angular/core';

          @Directive({
            selector: 'dir',
            standalone: false,
          })
          export class Dir {}
        "#,
    );
    env.write(
        "module.ts",
        r#"
          import {NgModule} from '@angular/core';
          import {Dir} from './dir';

          @NgModule({
            declarations: [Dir],
            exports: [Dir],
          })
          export class Module {}

          export {Dir};
        "#,
    );

    env.drive_main();
    assert!(!env.get_contents("module.js").contains("ɵngExportɵModuleɵDir"));
    assert!(!env.get_contents("module.d.ts").contains("ɵngExportɵModuleɵDir"));
}

#[test]
fn aliasing_reexports_should_not_reexport_directive_from_exported_external_ngmodule() {
    let mut env = setup_env();
    env.tsconfig(json!({ "generateDeepReexports": true }), None, None);
    env.write(
        "node_modules/external/index.d.ts",
        r#"
          import {ɵɵDirectiveDeclaration, ɵɵNgModuleDeclaration} from '@angular/core';

          export declare class ExternalDir {
            static ɵdir: ɵɵDirectiveDeclaration<ExternalDir, '[test]', never, never, never, never>;
          }

          export declare class ExternalModule {
            static ɵmod: ɵɵNgModuleDeclaration<ExternalModule, [typeof ExternalDir], never, [typeof ExternalDir]>;
          }
          "#,
    );
    env.write(
        "module.ts",
        r#"
          import {NgModule} from '@angular/core';
          import {ExternalModule} from 'external';

          @NgModule({
            exports: [ExternalModule],
          })
          export class Module {}
        "#,
    );

    env.drive_main();
    assert!(!env
        .get_contents("module.js")
        .contains("ɵngExportɵExternalModuleɵExternalDir"));
}

#[test]
fn aliasing_reexports_should_error_when_two_directives_with_same_declared_name_are_exported() {
    let mut env = setup_env();
    env.tsconfig(json!({ "generateDeepReexports": true }), None, None);
    env.write(
        "dir.ts",
        r#"
          import {Directive} from '@angular/core';
          @Directive({ selector: 'dir', standalone: false })
          export class Dir {}
        "#,
    );
    env.write(
        "dir2.ts",
        r#"
          import {Directive} from '@angular/core';
          @Directive({ selector: 'dir', standalone: false })
          export class Dir {}
        "#,
    );
    env.write(
        "module.ts",
        r#"
          import {NgModule} from '@angular/core';
          import {Dir} from './dir';
          import {Dir as Dir2} from './dir2';

          @NgModule({
            declarations: [Dir, Dir2],
            exports: [Dir, Dir2],
          })
          export class Module {}
        "#,
    );

    let diag = env.drive_diagnostics();
    assert_eq!(diag.len(), 1, "{diag:#?}");
    assert_eq!(diag[0].code, ng_error_code(ErrorCode::NgModuleReexportNameCollision));
}

#[test]
fn aliasing_reexports_should_not_error_when_one_is_exported_from_file_directly() {
    let mut env = setup_env();
    env.tsconfig(json!({ "generateDeepReexports": true }), None, None);
    env.write(
        "dir.ts",
        r#"
             import {Directive} from '@angular/core';
             @Directive({ selector: 'dir', standalone: false })
             export class Dir {}
           "#,
    );
    env.write(
        "dir2.ts",
        r#"
             import {Directive} from '@angular/core';
             @Directive({ selector: 'dir', standalone: false })
             export class Dir {}
           "#,
    );
    env.write(
        "module.ts",
        r#"
             import {NgModule} from '@angular/core';
             import {Dir} from './dir';
             import {Dir as Dir2} from './dir2';

             @NgModule({
               declarations: [Dir, Dir2],
               exports: [Dir, Dir2],
             })
             export class Module {}

             export {Dir} from './dir2';
           "#,
    );

    env.drive_main();
    assert!(env
        .get_contents("module.js")
        .contains(r#"export { Dir as ɵngExportɵModuleɵDir } from "./dir";"#));
}

#[test]
fn aliasing_reexports_should_choose_reexported_symbol_if_present() {
    let mut env = setup_env();
    env.tsconfig(json!({ "generateDeepReexports": true }), None, None);
    env.write(
        "node_modules/external/dir.d.ts",
        r#"
          import {ɵɵDirectiveDeclaration} from '@angular/core';
          export declare class ExternalDir {
            static ɵdir: ɵɵDirectiveDeclaration<ExternalDir, '[test]', never, never, never, never>;
          }
          "#,
    );
    env.write(
        "node_modules/external/module.d.ts",
        r#"
          import {ɵɵNgModuleDeclaration} from '@angular/core';
          import {ExternalDir} from './dir';

          export declare class ExternalModule {
            static ɵmod: ɵɵNgModuleDeclaration<ExternalModule, [typeof ExternalDir], never, [typeof ExternalDir]>;
          }

          export {ExternalDir as ɵngExportɵExternalModuleɵExternalDir};
        "#,
    );
    env.write(
        "test.ts",
        r#"
          import {Component, NgModule} from '@angular/core';
          import {ExternalModule} from 'external/module';

          @Component({
            selector: 'test-cmp',
            template: '<div test></div>',
            standalone: false,
          })
          class Cmp {}

          @NgModule({
            declarations: [Cmp],
            imports: [ExternalModule],
          })
          class Module {}
        "#,
    );

    env.drive_main();
    let js = env.get_contents("test.js");
    assert!(js.contains(r#"import * as i1 from "external/module";"#));
    assert!(js.contains("dependencies: [i1.ɵngExportɵExternalModuleɵExternalDir]"));
}

#[test]
fn aliasing_reexports_should_not_generate_reexports_when_disabled() {
    let mut env = setup_env();
    env.tsconfig_default();
    env.write(
        "dir.ts",
        r#"
          import {Directive} from '@angular/core';
          @Directive({ selector: 'dir', standalone: false })
          export class Dir {}
        "#,
    );
    env.write(
        "module.ts",
        r#"
          import {NgModule} from '@angular/core';
          import {Dir} from './dir';

          @NgModule({
            declarations: [Dir],
            exports: [Dir],
          })
          export class Module {}
        "#,
    );

    env.drive_main();
    assert!(!env.get_contents("module.js").contains("ɵngExportɵModuleɵDir"));
    assert!(!env.get_contents("module.d.ts").contains("ɵngExportɵModuleɵDir"));
}

#[test]
fn should_execute_custom_transformers() {
    let mut env = setup_env();
    let before_count = Arc::new(AtomicUsize::new(0));
    let after_count = Arc::new(AtomicUsize::new(0));

    env.write(
        "test.ts",
        r#"
      import {NgModule} from '@angular/core';

      @NgModule({})
      class Module {}
    "#,
    );

    let bc = Arc::clone(&before_count);
    let ac = Arc::clone(&after_count);
    let before_fn: CustomTsTransformer = Arc::new(move |sf, _ctx| {
        bc.fetch_add(1, Ordering::SeqCst);
        sf
    });
    let after_fn: CustomTsTransformer = Arc::new(move |sf, _ctx| {
        ac.fetch_add(1, Ordering::SeqCst);
        sf
    });

    env.drive_main_with_transformers(NgCustomTransformers {
        before_ts: vec![before_fn],
        after_ts: vec![after_fn],
    });

    assert_eq!(before_count.load(Ordering::SeqCst), 1);
    assert_eq!(after_count.load(Ordering::SeqCst), 1);
}

#[test]
fn sanitization_should_generate_sanitizers_for_unsafe_attributes_in_host_bindings_in_directives() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component, Directive, HostBinding, NgModule, Input} from '@angular/core';

        @Directive({
          selector: '[unsafeAttrs]',
          standalone: false,
        })
        class UnsafeAttrsDirective {
          @HostBinding('attr.href')
          attrHref!: string;

          @HostBinding('attr.src')
          attrSrc!: string;

          @HostBinding('attr.action')
          attrAction!: string;

          @HostBinding('attr.profile')
          attrProfile!: string;

          @HostBinding('attr.innerHTML')
          attrInnerHTML!: string;

          @HostBinding('attr.title')
          attrSafeTitle!: string;

          @Input() unsafeAttrs: any;
        }

        @Component({
          selector: 'foo',
          template: '<a [unsafeAttrs]="ctxProp">Link Title</a>',
          standalone: false,
        })
        class FooCmp {
          ctxProp = '';
        }

        @NgModule({declarations: [FooCmp, UnsafeAttrsDirective]})
        export class Module {}
      "#,
    );

    env.drive_main();
    let expected = trim(
        r#"
        hostVars: 6,
        hostBindings: function UnsafeAttrsDirective_HostBindings(rf, ctx) {
          if (rf & 2) {
            i0.ɵɵattribute("href", ctx.attrHref, i0.ɵɵsanitizeUrlOrResourceUrl)("src", ctx.attrSrc, i0.ɵɵsanitizeUrlOrResourceUrl)("action", ctx.attrAction, i0.ɵɵsanitizeUrlOrResourceUrl)("profile", ctx.attrProfile)("innerHTML", ctx.attrInnerHTML, i0.ɵɵsanitizeHtml)("title", ctx.attrSafeTitle);
          }
        }
      "#,
    );
    assert!(trim(&env.get_contents("test.js")).contains(&expected));
}

#[test]
fn sanitization_should_generate_sanitizers_for_unsafe_properties_in_host_bindings_in_directives() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component, Directive, HostBinding, Input} from '@angular/core';

        @Directive({
          selector: 'a[unsafeProps]',
        })
        class UnsafePropsDirective {
          @HostBinding('href')
          propHref!: string;

          @HostBinding('innerHTML')
          propInnerHTML!: string;

          @HostBinding('title')
          propSafeTitle!: string;

          @Input() unsafeProps: any;
        }

        @Component({
          selector: 'foo',
          template: '<a [unsafeProps]="ctxProp">Link Title</a>',
          imports: [UnsafePropsDirective]
        })
        class FooCmp {
          ctxProp = '';
        }
      "#,
    );

    env.drive_main();
    let expected = trim(
        r#"
        hostVars: 3,
        hostBindings: function UnsafePropsDirective_HostBindings(rf, ctx) {
          if (rf & 2) {
            i0.ɵɵdomProperty("href", ctx.propHref, i0.ɵɵsanitizeUrlOrResourceUrl)("innerHTML", ctx.propInnerHTML, i0.ɵɵsanitizeHtml)("title", ctx.propSafeTitle);
          }
        }
      "#,
    );
    assert!(trim(&env.get_contents("test.js")).contains(&expected));
}

#[test]
fn sanitization_should_generate_concrete_host_url_sanitizers_in_host_bindings_in_component() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'a[foo]',
          template: '<a href="example.com">Link Title</a>',
          host: {
            '[href]': 'hrefProp',
            '[title]': 'titleProp',
            '[attr.src]': 'srcAttr',
            '[attr.href]': 'hrefAttr',
            '[attr.title]': 'titleAttr',
          }
        })
        class FooCmp {
          hrefProp: any;
          titleProp: any;
          srcAttr: any;
          hrefAttr: any;
          titleAttr: any;
        }
      "#,
    );

    env.drive_main();
    let expected = trim(
        r#"
        hostVars: 5,
        hostBindings: function FooCmp_HostBindings(rf, ctx) {
          if (rf & 2) {
            i0.ɵɵdomProperty("href", ctx.hrefProp, i0.ɵɵsanitizeUrlOrResourceUrl)("title", ctx.titleProp);
            i0.ɵɵattribute("src", ctx.srcAttr, i0.ɵɵsanitizeUrlOrResourceUrl)("href", ctx.hrefAttr, i0.ɵɵsanitizeUrlOrResourceUrl)("title", ctx.titleAttr);
          }
        }
        "#,
    );
    assert!(trim(&env.get_contents("test.js")).contains(&expected));
}

#[test]
fn sanitization_should_generate_sanitizers_for_pure_not_selector_host_bindings() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: ':not(iframe)',
          template: '',
          host: {
            '[attr.srcdoc]': 'srcdoc',
          }
        })
        class FooCmp {
          srcdoc: any;
        }
      "#,
    );

    env.drive_main();
    let expected = trim(
        r#"
        hostVars: 1,
        hostBindings: function FooCmp_HostBindings(rf, ctx) {
          if (rf & 2) {
            i0.ɵɵattribute("srcdoc", ctx.srcdoc, i0.ɵɵsanitizeHtml);
          }
        }
      "#,
    );
    assert!(trim(&env.get_contents("test.js")).contains(&expected));
}

#[test]
fn ngmodule_export_aliasing_should_use_alias_when_use_host_for_import_and_alias_generation_is_set() {
    let mut env = setup_env();
    env.tsconfig(json!({ "_useHostForImportAndAliasGeneration": true }), None, None);
    env.write(
        "alpha.d.ts",
        r#"
        import {ɵɵDirectiveDeclaration, ɵɵNgModuleDeclaration} from '@angular/core';

        export declare class ExternalDir {
          static ɵdir: ɵɵDirectiveDeclaration<ExternalDir, '[test]', never, never, never, never>;
        }

        export declare class AlphaModule {
          static ɵmod: ɵɵNgModuleDeclaration<AlphaModule, [typeof ExternalDir], never, [typeof ExternalDir]>;
        }
      "#,
    );
    env.write(
        "beta.d.ts",
        r#"
        import {ɵɵNgModuleDeclaration} from '@angular/core';
        import {AlphaModule} from './alpha';

        export declare class BetaModule {
          static ɵmod: ɵɵNgModuleDeclaration<AlphaModule, never, never, [typeof AlphaModule]>;
        }
      "#,
    );
    env.write(
        "test.ts",
        r#"
        import {Component, NgModule} from '@angular/core';
        import {BetaModule} from './beta';

        @Component({
          selector: 'cmp',
          template: '<div test></div>',
          standalone: false,
        })
        export class Cmp {}

        @NgModule({
          declarations: [Cmp],
          imports: [BetaModule],
        })
        export class Module {}
      "#,
    );

    env.drive_main();
    let js = env.get_contents("test.js");
    assert!(js.contains(r#"import * as i1 from "root/beta";"#), "{js}");
    assert!(js.contains("dependencies: [i1.ɵng$root$alpha$$ExternalDir]"), "{js}");
}

#[test]
fn ngmodule_export_aliasing_should_directly_import_when_use_host_for_import_generation_is_set() {
    let mut env = setup_env();
    env.tsconfig(json!({ "_useHostForImportGeneration": true }), None, None);
    env.write(
        "alpha.d.ts",
        r#"
        import {ɵɵDirectiveDeclaration, ɵɵNgModuleDeclaration} from '@angular/core';

        export declare class ExternalDir {
          static ɵdir: ɵɵDirectiveDeclaration<ExternalDir, '[test]', never, never, never, never>;
        }

        export declare class AlphaModule {
          static ɵmod: ɵɵNgModuleDeclaration<AlphaModule, [typeof ExternalDir], never, [typeof ExternalDir]>;
        }
      "#,
    );
    env.write(
        "beta.d.ts",
        r#"
        import {ɵɵNgModuleDeclaration} from '@angular/core';
        import {AlphaModule} from './alpha';

        export declare class BetaModule {
          static ɵmod: ɵɵNgModuleDeclaration<AlphaModule, never, never, [typeof AlphaModule]>;
        }
      "#,
    );
    env.write(
        "test.ts",
        r#"
        import {Component, NgModule} from '@angular/core';
        import {BetaModule} from './beta';

        @Component({
          selector: 'cmp',
          template: '<div test></div>',
          standalone: false,
        })
        export class Cmp {}

        @NgModule({
          declarations: [Cmp],
          imports: [BetaModule],
        })
        export class Module {}
      "#,
    );

    env.drive_main();
    let js = env.get_contents("test.js");
    assert!(js.contains(r#"import * as i1 from "root/alpha";"#), "{js}");
    assert!(js.contains("dependencies: [i1.ExternalDir]"), "{js}");
}

#[test]
fn ngmodule_export_aliasing_should_write_alias_es2015_exports_when_use_host_for_import_and_alias_generation_is_set() {
    let mut env = setup_env();
    env.tsconfig(json!({ "_useHostForImportAndAliasGeneration": true }), None, None);
    env.write(
        "external.d.ts",
        r#"
        import {ɵɵDirectiveDeclaration, ɵɵNgModuleDeclaration} from '@angular/core';
        import {LibModule} from './lib';

        export declare class ExternalDir {
          static ɵdir: ɵɵDirectiveDeclaration<ExternalDir, '[test]', never, never, never, never>;
        }

        export declare class ExternalModule {
          static ɵmod: ɵɵNgModuleDeclaration<ExternalModule, [typeof ExternalDir], never, [typeof ExternalDir, typeof LibModule]>;
        }
      "#,
    );
    env.write(
        "lib.d.ts",
        r#"
        import {ɵɵDirectiveDeclaration, ɵɵNgModuleDeclaration} from '@angular/core';

        export declare class LibDir {
          static ɵdir: ɵɵDirectiveDeclaration<LibDir, '[lib]', never, never, never, never>;
        }

        export declare class LibModule {
          static ɵmod: ɵɵNgModuleDeclaration<LibModule, [typeof LibDir], never, [typeof LibDir]>;
        }
      "#,
    );
    env.write(
        "foo.ts",
        r#"
        import {Directive, NgModule} from '@angular/core';
        import {ExternalModule} from './external';

        @Directive({
          selector: '[foo]',
          standalone: false,
        })
        export class FooDir {}

        @NgModule({
          declarations: [FooDir],
          exports: [FooDir, ExternalModule]
        })
        export class FooModule {}
      "#,
    );
    env.write(
        "index.ts",
        r#"
        import {Component, NgModule} from '@angular/core';
        import {FooModule} from './foo';

        @Component({
          selector: 'index',
          template: '<div foo test lib></div>',
          standalone: false,
        })
        export class IndexCmp {}

        @NgModule({
          declarations: [IndexCmp],
          exports: [FooModule],
        })
        export class IndexModule {}
      "#,
    );

    env.drive_main();
    assert!(env
        .get_contents("index.js")
        .contains(r#"export { FooDir as ɵng$root$foo$$FooDir } from "root/foo";"#));
}

#[test]
fn ngmodule_export_aliasing_should_not_write_alias_es2015_exports_when_use_host_for_import_generation_is_set() {
    let mut env = setup_env();
    env.tsconfig(json!({ "_useHostForImportGeneration": true }), None, None);
    env.write(
        "external.d.ts",
        r#"
        import {ɵɵDirectiveDeclaration, ɵɵNgModuleDeclaration} from '@angular/core';
        import {LibModule} from './lib';

        export declare class ExternalDir {
          static ɵdir: ɵɵDirectiveDeclaration<ExternalDir, '[test]', never, never, never, never>;
        }

        export declare class ExternalModule {
          static ɵmod: ɵɵNgModuleDeclaration<ExternalModule, [typeof ExternalDir], never, [typeof ExternalDir, typeof LibModule]>;
        }
      "#,
    );
    env.write(
        "lib.d.ts",
        r#"
        import {ɵɵDirectiveDeclaration, ɵɵNgModuleDeclaration} from '@angular/core';

        export declare class LibDir {
          static ɵdir: ɵɵDirectiveDeclaration<LibDir, '[lib]', never, never, never, never>;
        }

        export declare class LibModule {
          static ɵmod: ɵɵNgModuleDeclaration<LibModule, [typeof LibDir], never, [typeof LibDir]>;
        }
      "#,
    );
    env.write(
        "foo.ts",
        r#"
        import {Directive, NgModule} from '@angular/core';
        import {ExternalModule} from './external';

        @Directive({
          selector: '[foo]',
          standalone: false,
        })
        export class FooDir {}

        @NgModule({
          declarations: [FooDir],
          exports: [FooDir, ExternalModule]
        })
        export class FooModule {}
      "#,
    );
    env.write(
        "index.ts",
        r#"
        import {Component, NgModule} from '@angular/core';
        import {FooModule} from './foo';

        @Component({
          selector: 'index',
          template: '<div foo test lib></div>',
          standalone: false,
        })
        export class IndexCmp {}

        @NgModule({
          declarations: [IndexCmp],
          exports: [FooModule],
        })
        export class IndexModule {}
      "#,
    );

    env.drive_main();
    assert!(!env.get_contents("index.js").contains("ɵng$root$foo$$FooDir"));
}

#[test]
fn ngmodule_export_aliasing_should_escape_unusual_characters_in_aliased_filenames() {
    let mut env = setup_env();
    env.tsconfig(json!({ "_useHostForImportAndAliasGeneration": true }), None, None);
    env.write(
        "other._$test.ts",
        r#"
        import {Directive, NgModule} from '@angular/core';

        @Directive({
          selector: 'test',
          standalone: false,
        })
        export class TestDir {}

        @NgModule({
          declarations: [TestDir],
          exports: [TestDir],
        })
        export class OtherModule {}
      "#,
    );
    env.write(
        "index.ts",
        r#"
        import {NgModule} from '@angular/core';
        import {OtherModule} from './other._$test';

        @NgModule({
          exports: [OtherModule],
        })
        export class IndexModule {}
      "#,
    );

    env.drive_main();
    assert!(env
        .get_contents("index.js")
        .contains(r#"export { TestDir as ɵng$root$other___test$$TestDir } from "root/other._$test";"#));
}

#[test]
fn disable_type_script_version_check_tests() {
    // 1. Produces an error when not supported and version check is enabled
    {
        set_type_script_version_for_testing("3.4.0");
        let mut env = setup_env();
        env.tsconfig(json!({ "disableTypeScriptVersionCheck": false }), None, None);
        env.write("empty.ts", "");
        let diags = env.drive_diagnostics();
        restore_type_script_version_for_testing();
        assert_eq!(diags.len(), 1, "{diags:#?}");
        assert!(diags[0].flatten_message().contains("but 3.4.0 was found instead"));
    }
    // 2. Does not produce an error when supported and version check is enabled
    {
        restore_type_script_version_for_testing();
        let mut env = setup_env();
        env.tsconfig(json!({ "disableTypeScriptVersionCheck": false }), None, None);
        env.write("empty.ts", "");
        assert!(env.drive_diagnostics().is_empty());
    }
    // 3. Does not produce an error when not supported but version check is disabled
    {
        set_type_script_version_for_testing("3.4.0");
        let mut env = setup_env();
        env.tsconfig(json!({ "disableTypeScriptVersionCheck": true }), None, None);
        env.write("empty.ts", "");
        let diags = env.drive_diagnostics();
        restore_type_script_version_for_testing();
        assert!(diags.is_empty(), "{diags:#?}");
    }
    // 4. Produces an error when not supported using default configuration
    {
        set_type_script_version_for_testing("3.4.0");
        let mut env = setup_env();
        env.write("empty.ts", "");
        let diags = env.drive_diagnostics();
        restore_type_script_version_for_testing();
        assert_eq!(diags.len(), 1, "{diags:#?}");
        assert!(diags[0].flatten_message().contains("but 3.4.0 was found instead"));
    }
}

fn setup_inherited_directives_env() -> NgtscTestEnvironment {
    let mut env = setup_env();
    env.write(
        "local.ts",
        r#"
          import {Component, Directive, ElementRef} from '@angular/core';

          export class BasePlain {}

          export class BasePlainWithBlankConstructor {
            constructor() {}
          }

          export class BasePlainWithConstructorParameters {
            constructor(elementRef: ElementRef) {}
          }

          @Component({
            selector: 'base-cmp',
            template: 'BaseCmp',
          })
          export class BaseCmp {}

          @Directive({
            selector: '[base]',
          })
          export class BaseDir {}
        "#,
    );
    env.write(
        "lib.d.ts",
        r#"
          import {ɵɵComponentDeclaration, ɵɵDirectiveDeclaration, ElementRef} from '@angular/core';

          export declare class BasePlain {}

          export declare class BasePlainWithBlankConstructor {
            constructor() {}
          }

          export declare class BasePlainWithConstructorParameters {
            constructor(elementRef: ElementRef) {}
          }

          export declare class BaseCmp {
            static ɵcmp: ɵɵComponentDeclaration<BaseCmp, "base-cmp", never, {}, {}, never>
          }

          export declare class BaseDir {
            static ɵdir: ɵɵDirectiveDeclaration<BaseDir, '[base]', never, never, never, never>;
          }
        "#,
    );
    env
}

#[test]
fn inherited_directives_should_not_error_when_inheriting_from_decorated_directive_class() {
    let mut env = setup_inherited_directives_env();
    env.write(
        "test.ts",
        r#"
          import {Directive, Component} from '@angular/core';
          import {BaseDir, BaseCmp} from './local';

          @Directive({ selector: '[dir]' })
          export class Dir extends BaseDir {}

          @Component({ selector: 'test-cmp', template: 'TestCmp' })
          export class Cmp extends BaseCmp {}
        "#,
    );
    assert!(env.drive_diagnostics().is_empty());
}

#[test]
fn inherited_directives_should_not_error_when_inheriting_constructor_without_parameters() {
    let mut env = setup_inherited_directives_env();
    env.write(
        "test.ts",
        r#"
          import {Directive, Component} from '@angular/core';
          import {BasePlainWithBlankConstructor} from './local';

          @Directive({ selector: '[dir]' })
          export class Dir extends BasePlainWithBlankConstructor {}

          @Component({ selector: 'test-cmp', template: 'TestCmp' })
          export class Cmp extends BasePlainWithBlankConstructor {}
        "#,
    );
    assert!(env.drive_diagnostics().is_empty());
}

#[test]
fn inherited_directives_should_not_error_when_inheriting_from_class_without_constructor() {
    let mut env = setup_inherited_directives_env();
    env.write(
        "test.ts",
        r#"
          import {Directive, Component} from '@angular/core';
          import {BasePlain} from './local';

          @Directive({ selector: '[dir]' })
          export class Dir extends BasePlain {}

          @Component({ selector: 'test-cmp', template: 'TestCmp' })
          export class Cmp extends BasePlain {}
        "#,
    );
    assert!(env.drive_diagnostics().is_empty());
}

#[test]
fn inherited_directives_should_error_when_inheriting_constructor_from_undecorated_class() {
    let mut env = setup_inherited_directives_env();
    env.write(
        "test.ts",
        r#"
          import {Directive, Component} from '@angular/core';
          import {BasePlainWithConstructorParameters} from './local';

          @Directive({ selector: '[dir]' })
          export class Dir extends BasePlainWithConstructorParameters {}

          @Component({ selector: 'test-cmp', template: 'TestCmp' })
          export class Cmp extends BasePlainWithConstructorParameters {}
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2, "{diags:#?}");
    assert!(diags[0].flatten_message().contains("Dir"));
    assert!(diags[0].flatten_message().contains("BasePlainWithConstructorParameters"));
    assert!(diags[1].flatten_message().contains("Cmp"));
    assert!(diags[1].flatten_message().contains("BasePlainWithConstructorParameters"));
}

#[test]
fn inherited_directives_should_error_when_inheriting_constructor_from_undecorated_grand_super_class() {
    let mut env = setup_inherited_directives_env();
    env.write(
        "test.ts",
        r#"
          import {Directive, Component} from '@angular/core';
          import {BasePlainWithConstructorParameters} from './local';

          class Parent extends BasePlainWithConstructorParameters {}

          @Directive({ selector: '[dir]' })
          export class Dir extends Parent {}

          @Component({ selector: 'test-cmp', template: 'TestCmp' })
          export class Cmp extends Parent {}
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2, "{diags:#?}");
    assert!(diags[0].flatten_message().contains("Dir"));
    assert!(diags[0].flatten_message().contains("BasePlainWithConstructorParameters"));
    assert!(diags[1].flatten_message().contains("Cmp"));
    assert!(diags[1].flatten_message().contains("BasePlainWithConstructorParameters"));
}

#[test]
fn inherited_directives_should_error_when_inheriting_constructor_from_undecorated_grand_grand_super_class() {
    let mut env = setup_inherited_directives_env();
    env.write(
        "test.ts",
        r#"
              import {Directive, Component} from '@angular/core';
              import {BasePlainWithConstructorParameters} from './local';

              class GrandParent extends BasePlainWithConstructorParameters {}

              class Parent extends GrandParent {}

              @Directive({ selector: '[dir]' })
              export class Dir extends Parent {}

              @Component({ selector: 'test-cmp', template: 'TestCmp' })
              export class Cmp extends Parent {}
            "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2, "{diags:#?}");
    assert!(diags[0].flatten_message().contains("Dir"));
    assert!(diags[1].flatten_message().contains("Cmp"));
}

#[test]
fn inherited_directives_should_not_error_when_inheriting_from_decorated_classes_in_dts() {
    let mut env = setup_inherited_directives_env();
    env.write(
        "test.ts",
        r#"
              import {Component, Directive} from '@angular/core';
              import {BaseDir, BaseCmp} from './lib';

              @Directive({ selector: '[dir]' })
              export class Dir extends BaseDir {}

              @Component({ selector: 'test-cmp', template: 'TestCmp' })
              export class Cmp extends BaseCmp {}
           "#,
    );
    assert!(env.drive_diagnostics().is_empty());
}

#[test]
fn inherited_directives_should_error_when_inheriting_from_undecorated_class_in_dts() {
    let mut env = setup_inherited_directives_env();
    env.write(
        "test.ts",
        r#"
              import {Directive} from '@angular/core';
              import {BasePlainWithConstructorParameters} from './lib';

              @Directive({ selector: '[dir]' })
              export class Dir extends BasePlainWithConstructorParameters {}
            "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "{diags:#?}");
    assert!(diags[0].flatten_message().contains("Dir"));
    assert!(diags[0].flatten_message().contains("Base"));
}

#[test]
fn inherited_directives_should_produce_diagnostic_if_inherited_required_input_is_not_bound() {
    let mut env = setup_inherited_directives_env();
    env.write(
        "test.ts",
        r#"
          import {Directive, Component, Input} from '@angular/core';

          @Directive()
          export class BaseDir {
            @Input({required: true}) input: any;
          }

          @Directive({selector: '[dir]'})
          export class Dir extends BaseDir {}

          @Component({
            selector: 'test-cmp',
            template: '<div dir></div>',
            imports: [Dir]
          })
          export class Cmp {}
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "{diags:#?}");
    assert_eq!(
        diags[0].flatten_message(),
        "Required input 'input' from directive Dir must be specified."
    );
}

#[test]
fn inherited_directives_should_not_produce_diagnostic_if_inherited_required_input_is_bound() {
    let mut env = setup_inherited_directives_env();
    env.write(
        "test.ts",
        r#"
          import {Directive, Component, Input} from '@angular/core';

          @Directive()
          export class BaseDir {
            @Input({required: true}) input: any;
          }

          @Directive({selector: '[dir]'})
          export class Dir extends BaseDir {}

          @Component({
            selector: 'test-cmp',
            template: '<div dir [input]="value"></div>',
            imports: [Dir]
          })
          export class Cmp {
            value = 123;
          }
        "#,
    );
    assert!(env.drive_diagnostics().is_empty());
}


#[test]
fn inherited_directives_should_emit_declare_fields_without_runtime_initialization_in_decorated_classes() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Directive} from '@angular/core';

          function Log(target: any, key: string): void {}

          @Directive({selector: '[child]'})
          export class Child {
            @Log declare value: string;
          }
        "#,
    );

    env.drive_main();
    let js_contents = trim(&env.get_contents("test.js"));
    assert!(
        Regex::new(r#"import \{ Directive \} from ['"]@angular/core['"];"#)
            .unwrap()
            .is_match(&js_contents)
    );
    assert!(
        js_contents.contains(&trim(
            r#"
            import * as i0 from "@angular/core";
            function Log(target, key) { }
            export class Child {
            }
            Child.ɵfac = function Child_Factory(__ngFactoryType__) { return new (__ngFactoryType__ || Child)(); };
            Child.ɵdir = /*@__PURE__*/ i0.ɵɵdefineDirective({ type: Child, selectors: [["", "child", ""]] });
            __decorate([
                Log
            ], Child.prototype, "value", void 0);
          "#
        )),
        "{js_contents}"
    );
}

#[test]
fn svg_animation_processing_should_generate_svg_animation_validation_instruction() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
            import {Component} from '@angular/core';

            @Component({
              selector: 'test-cmp',
              template: '<svg><animate [attr.attributeName]="attr"></animate></svg>',
              standalone: false,
            })
            export class TestCmp {
              attr = 'opacity';
            }
          "#,
    );

    env.drive_main();
    assert!(env
        .get_contents("test.js")
        .contains(r#"i0.ɵɵattribute("attributeName", ctx.attr, i0.ɵɵvalidateAttribute);"#));
}

#[test]
fn inline_resources_should_process_inline_style_tags() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test',
          template: '<style>h1 {font-size: larger}</style>',
          styles: ['h2 {width: 10px}']
        })
        export class TestCmp {}
      "#,
    );

    env.drive_main();
    assert!(env.get_contents("test.js").contains(
        r#"styles: ["h2[_ngcontent-%COMP%] {width: 10px}", "h1[_ngcontent-%COMP%] {font-size: larger}"]"#
    ));
}

#[test]
fn inline_resources_should_process_inline_link_tags() {
    let mut env = setup_env();
    env.write("style.css", "h1 {font-size: larger}");
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test',
          template: '<link rel="stylesheet" href="./style.css">',
        })
        export class TestCmp {}
      "#,
    );

    env.drive_main();
    assert!(env
        .get_contents("test.js")
        .contains(r#"styles: ["h1[_ngcontent-%COMP%] {font-size: larger}"]"#));
}

#[test]
fn inline_resources_should_share_same_styles_declared_in_different_components_in_same_file() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'comp-a',
            template: 'Comp A',
            styles: [
              'span { font-size: larger; }',
              'div { background: url(/some-very-very-long-path.png); }',
              'img { background: url(/a/some-very-very-long-path.png); }'
            ]
          })
          export class CompA {}

          @Component({
            selector: 'comp-b',
            template: 'Comp B',
            styles: [
              'span { font-size: larger; }',
              'div { background: url(/some-very-very-long-path.png); }',
              'img { background: url(/b/some-very-very-long-path.png); }'
            ]
          })
          export class CompB {}
        "#,
    );

    env.drive_main();
    let js = env.get_contents("test.js");
    assert!(js.contains(
        r#"_c0 = "div[_ngcontent-%COMP%] { background: url(/some-very-very-long-path.png); }";"#
    ));
    assert!(js.contains(
        r#"styles: ["span[_ngcontent-%COMP%] { font-size: larger; }", _c0, "img[_ngcontent-%COMP%] { background: url(/a/some-very-very-long-path.png); }"]"#
    ));
    assert!(js.contains(
        r#"styles: ["span[_ngcontent-%COMP%] { font-size: larger; }", _c0, "img[_ngcontent-%COMP%] { background: url(/b/some-very-very-long-path.png); }"]"#
    ));
}

#[test]
fn inline_resources_large_strings_are_wrapped_in_a_function_for_closure() {
    let mut env = setup_env();
    env.tsconfig(json!({ "annotateForClosureCompiler": true }), None, None);
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'comp-a',
            template: 'Comp A',
            styles: [
              'div { background: url(/a.png); }',
              'div { background: url(/some-very-very-long-path.png); }',
            ]
          })
          export class CompA {}

          @Component({
            selector: 'comp-b',
            template: 'Comp B',
            styles: [
              'div { background: url(/b.png); }',
              'div { background: url(/some-very-very-long-path.png); }',
            ]
          })
          export class CompB {}
        "#,
    );

    env.drive_main();
    let js = env.get_contents("test.js");
    assert!(
        Regex::new(r#"_c0 = function \(\) \{\s*return "div\[_ngcontent-%COMP%\] \{ background: url\(/some-very-very-long-path\.png\); \}";\s*\};"#)
            .unwrap()
            .is_match(&js),
        "{js}"
    );
    assert!(js.contains(r#"styles: ["div[_ngcontent-%COMP%] { background: url(/a.png); }", _c0()]"#));
    assert!(js.contains(r#"styles: ["div[_ngcontent-%COMP%] { background: url(/b.png); }", _c0()]"#));
}

#[test]
fn inline_resources_should_process_styles_as_a_string() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          template: '',
          styles: 'h2 {width: 10px}'
        })
        export class TestCmp {}
      "#,
    );
    env.drive_main();
    assert!(env
        .get_contents("test.js")
        .contains(r#"styles: ["h2[_ngcontent-%COMP%] {width: 10px}"]"#));
}

#[test]
fn inline_resources_should_process_style_url() {
    let mut env = setup_env();
    env.write("dir/styles.css", "h2 {width: 10px}");
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            styleUrl: 'dir/styles.css',
            template: '',
          })
          export class TestCmp {}
        "#,
    );
    env.drive_main();
    let js = env.get_contents("test.js");
    assert!(!js.contains("styleUrl"));
    assert!(js.contains(r#"styles: ["h2[_ngcontent-%COMP%] {width: 10px}"]"#));
}

#[test]
fn inline_resources_should_produce_diagnostic_if_both_style_urls_and_style_url_are_defined() {
    let mut env = setup_env();
    env.write("dir/styles.css", "h2 {width: 10px}");
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            styleUrl: 'dir/styles.css',
            styleUrls: ['dir/styles.css'],
            template: '',
          })
          export class TestCmp {}
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(diags[0]
        .flatten_message()
        .contains("@Component cannot define both `styleUrl` and `styleUrls`"));
}

#[test]
fn empty_resources_should_not_include_empty_inline_styles() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          const someStyle = ' ';

          @Component({
            selector: 'test-cmp',
            styles: ['', someStyle, '      '],
            template: '',
          })
          export class TestCmp {}
      "#,
    );
    env.drive_main();
    let js = env.get_contents("test.js");
    assert!(!js.contains("styles"));
    assert!(!js.contains("styleUrls"));
}

#[test]
fn empty_resources_should_not_include_empty_external_styles() {
    let mut env = setup_env();
    env.write("dir/a.css", "");
    env.write("dir/b.css", "                ");
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            styleUrls: ['./dir/a.css', './dir/b.css'],
            template: '',
          })
          export class TestCmp {}
        "#,
    );
    env.drive_main();
    let js = env.get_contents("test.js");
    assert!(!js.contains("styles"));
    assert!(!js.contains("styleUrls"));
}

#[test]
fn empty_resources_should_not_include_empty_link_tags() {
    let mut env = setup_env();
    env.write("dir/a.css", "");
    env.write("dir/b.css", "                ");
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test',
          template: `
            <link rel="stylesheet" href="./dir/a.css">
            <link rel="stylesheet" href="./dir/b.css">
          `,
        })
        export class TestCmp {}
      "#,
    );
    env.drive_main();
    let js = Regex::new(r"<link [^>]*>")
        .unwrap()
        .replace_all(&env.get_contents("test.js"), "")
        .into_owned();
    assert!(!js.contains("styles"));
    assert!(!js.contains("styleUrls"));
}

#[test]
fn non_exported_classes_tests() {
    // 1. Not emit directive definitions for non-exported non-standalone classes
    {
        let mut env = setup_env();
        env.tsconfig(json!({ "compileNonExportedClasses": false }), None, None);
        env.write(
            "test.ts",
            r#"
          import {Directive} from '@angular/core';
          @Directive({ selector: '[test]', standalone: false })
          class TestDirective {}
        "#,
        );
        env.drive_main();
        let js = env.get_contents("test.js");
        assert!(!js.contains("defineDirective("));
        assert!(js.contains("Directive({"));
    }
    // 2. Emit directive definitions for non-exported standalone classes by default
    {
        let mut env = setup_env();
        env.tsconfig(json!({ "compileNonExportedClasses": false }), None, None);
        env.write(
            "test.ts",
            r#"
          import {Directive} from '@angular/core';
          @Directive({ selector: '[test]' })
          class TestDirective {}
        "#,
        );
        env.drive_main();
        assert!(env.get_contents("test.js").contains("defineDirective("));
    }
    // 3. Not emit component definitions for non-exported non-standalone classes
    {
        let mut env = setup_env();
        env.tsconfig(json!({ "compileNonExportedClasses": false }), None, None);
        env.write(
            "test.ts",
            r#"
          import {Component} from '@angular/core';
          @Component({ selector: 'test', template: 'hello', standalone: false })
          class TestComponent {}
        "#,
        );
        env.drive_main();
        let js = env.get_contents("test.js");
        assert!(!js.contains("defineComponent("));
        assert!(js.contains("Component({"));
    }
    // 4. Emit component definitions for non-exported standalone classes by default
    {
        let mut env = setup_env();
        env.tsconfig(json!({ "compileNonExportedClasses": false }), None, None);
        env.write(
            "test.ts",
            r#"
          import {Component} from '@angular/core';
          @Component({ selector: 'test', template: 'hello' })
          class TestComponent {}
        "#,
        );
        env.drive_main();
        assert!(env.get_contents("test.js").contains("defineComponent("));
    }
    // 5. Not emit module definitions for non-exported classes
    {
        let mut env = setup_env();
        env.tsconfig(json!({ "compileNonExportedClasses": false }), None, None);
        env.write(
            "test.ts",
            r#"
          import {NgModule} from '@angular/core';
          @NgModule({ declarations: [] })
          class TestModule {}
        "#,
        );
        env.drive_main();
        let js = env.get_contents("test.js");
        assert!(!js.contains("defineNgModule("));
        assert!(js.contains("NgModule({"));
    }
    // 6. Not emit pipe definitions for non-exported non-standalone classes
    {
        let mut env = setup_env();
        env.tsconfig(json!({ "compileNonExportedClasses": false }), None, None);
        env.write(
            "test.ts",
            r#"
          import {Pipe} from '@angular/core';
          @Pipe({ name: 'test', standalone: false })
          class TestPipe {}
        "#,
        );
        env.drive_main();
        let js = env.get_contents("test.js");
        assert!(!js.contains("definePipe("));
        assert!(js.contains("Pipe({"));
    }
    // 7. Emit pipe definitions for non-exported standalone classes by default
    {
        let mut env = setup_env();
        env.tsconfig(json!({ "compileNonExportedClasses": false }), None, None);
        env.write(
            "test.ts",
            r#"
          import {Pipe} from '@angular/core';
          @Pipe({ name: 'test' })
          class TestPipe {}
        "#,
        );
        env.drive_main();
        assert!(env.get_contents("test.js").contains("definePipe("));
    }
    // 8. Still compile class that is indirectly exported
    {
        let mut env = setup_env();
        env.tsconfig(json!({ "compileNonExportedClasses": false }), None, None);
        env.write(
            "test.ts",
            r#"
          import {Component} from '@angular/core';
          @Component({ selector: 'test-cmp', template: 'Test Cmp', standalone: false })
          class TestCmp {}
          export {TestCmp};
        "#,
        );
        env.drive_main();
        assert!(env.get_contents("test.js").contains("defineComponent"));
    }
}

#[test]
fn iframe_processing_tests() {
    // 1. Attribute & property bindings on <iframe>
    {
        let mut env = setup_env();
        env.write(
            "test.ts",
            r#"
                import {Component} from '@angular/core';
                @Component({
                  template: `<iframe src="http://angular.io" [sandbox]="''" [attr.allow]="''" [title]="'Hi!'"></iframe>`
                })
                export class SomeComponent {}
              "#,
        );
        env.drive_main();
        let js = env.get_contents("test.js");
        assert!(js.contains(r#"ɵɵdomProperty("sandbox", "", i0.ɵɵvalidateAttribute)("title", "Hi!")"#));
        assert!(js.contains(r#"ɵɵattribute("allow", "", i0.ɵɵvalidateAttribute)"#));
    }
    // 2. credentialless on <iframe>
    {
        let mut env = setup_env();
        env.write(
            "test.ts",
            r#"
                import {Component} from '@angular/core';
                @Component({
                  template: `<iframe src="http://angular.io" [credentialless]="true" [attr.credentialless]="''"></iframe>`
                })
                export class SomeComponent {}
              "#,
        );
        env.drive_main();
        let js = env.get_contents("test.js");
        assert!(js.contains(r#"ɵɵdomProperty("credentialless", true, i0.ɵɵvalidateAttribute)"#));
        assert!(js.contains(r#"ɵɵattribute("credentialless", "", i0.ɵɵvalidateAttribute)"#));
    }
    // 3. Case-insensitive <IFRAME [attr.SANDBOX]="''">
    {
        let mut env = setup_env();
        env.write(
            "test.ts",
            r#"
              import {Component} from '@angular/core';
              @Component({
                template: `<IFRAME src="http://angular.io" [attr.SANDBOX]="''"></IFRAME>`
              })
              export class SomeComponent {}
            "#,
        );
        env.drive_main();
        assert!(env
            .get_contents("test.js")
            .contains(r#"ɵɵattribute("SANDBOX", "", i0.ɵɵvalidateAttribute)"#));
    }
    // 4. Not on <iframe>
    {
        let mut env = setup_env();
        env.write(
            "test.ts",
            r#"
                import {Component, Directive} from '@angular/core';
                @Directive({ selector: '[sandbox]', inputs: ['sandbox'] })
                class Dir {}
                @Component({
                  imports: [Dir],
                  template: `<div [sandbox]="''" [title]="'Hi!'"></div>`
                })
                export class SomeComponent {}
              "#,
        );
        env.drive_main();
        assert!(env
            .get_contents("test.js")
            .contains(r#"ɵɵproperty("sandbox", "")("title", "Hi!")"#));
    }
    // 5. Directive host bindings on iframe
    {
        let mut env = setup_env();
        env.write(
            "test.ts",
            r#"
              import {Directive} from '@angular/core';
              @Directive({
                selector: 'iframe[someDir]',
                host: { '[sandbox]': "''", '[attr.allow]': "''", 'src': 'http://angular.io' }
              })
              export class SomeDir {}
            "#,
        );
        env.drive_main();
        let js = env.get_contents("test.js");
        assert!(js.contains(r#"ɵɵdomProperty("sandbox", "", i0.ɵɵvalidateAttribute)"#));
        assert!(js.contains(r#"ɵɵattribute("allow", "", i0.ɵɵvalidateAttribute)"#));
    }
    // 6. credentialless host bindings on directive
    {
        let mut env = setup_env();
        env.write(
            "test.ts",
            r#"
              import {Directive} from '@angular/core';
              @Directive({
                selector: 'iframe[someDir]',
                host: { '[credentialless]': 'true', '[attr.credentialless]': "''", 'src': 'http://angular.io' }
              })
              export class SomeDir {}
            "#,
        );
        env.drive_main();
        let js = env.get_contents("test.js");
        assert!(js.contains(r#"ɵɵdomProperty("credentialless", true, i0.ɵɵvalidateAttribute)"#));
        assert!(js.contains(r#"ɵɵattribute("credentialless", "", i0.ɵɵvalidateAttribute)"#));
    }
    // 7. Case-insensitive SANDBOX host binding
    {
        let mut env = setup_env();
        env.write(
            "test.ts",
            r#"
              import {Directive} from '@angular/core';
              @Directive({ host: { '[attr.SANDBOX]': "''" } })
              export class SomeDir {}
            "#,
        );
        env.drive_main();
        assert!(env
            .get_contents("test.js")
            .contains(r#"ɵɵattribute("SANDBOX", "", i0.ɵɵvalidateAttribute)"#));
    }
}

#[test]
fn undecorated_providers_tests() {
    let error_cases = [
        r#"
            import {NgModule, NgZone} from '@angular/core';
            class NotAService { constructor(ngZone: NgZone) {} }
            @NgModule({ providers: [NotAService] })
            export class SomeModule {}
        "#,
        r#"
            import {NgModule, Injectable, NgZone} from '@angular/core';
            @Injectable({providedIn: 'root'}) class Service {}
            class NotAService { constructor(ngZone: NgZone) {} }
            @NgModule({ providers: [{provide: Service, useClass: NotAService}] })
            export class SomeModule {}
        "#,
        r#"
            import {NgModule, Injectable, NgZone} from '@angular/core';
            @Injectable({providedIn: 'root'}) class Service {}
            class NotAService { constructor(ngZone: NgZone) {} }
            @NgModule({ providers: [Service, [NotAService]] })
            export class SomeModule {}
        "#,
        r#"
            import {NgModule, Directive, NgZone} from '@angular/core';
            class NotAService { constructor(ngZone: NgZone) {} }
            @Directive({ selector: '[some-dir]', providers: [NotAService], standalone: false })
            class SomeDirective {}
            @NgModule({ declarations: [SomeDirective] })
            export class SomeModule {}
        "#,
        r#"
            import {NgModule, Component, NgZone} from '@angular/core';
            class NotAService { constructor(ngZone: NgZone) {} }
            @Component({ selector: 'some-comp', template: '', providers: [NotAService], standalone: false })
            class SomeComponent {}
            @NgModule({ declarations: [SomeComponent] })
            export class SomeModule {}
        "#,
        r#"
            import {NgModule, Component, NgZone} from '@angular/core';
            class NotAService { constructor(ngZone: NgZone) {} }
            @Component({ selector: 'some-comp', template: '', viewProviders: [NotAService], standalone: false })
            class SomeComponent {}
            @NgModule({ declarations: [SomeComponent] })
            export class SomeModule {}
        "#,
    ];
    for src in error_cases {
        let mut env = setup_env();
        env.write("test.ts", src);
        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "{diags:#?}");
        assert!(diags[0]
            .flatten_message()
            .contains("cannot be created via dependency injection"));
    }

    let ok_cases: &[(&[(&str, &str)], &str)] = &[
        (
            &[],
            r#"
            import {NgModule, Injectable, NgZone} from '@angular/core';
            @Injectable({providedIn: 'root'}) class Service {}
            class NotAService { constructor(ngZone: NgZone) {} }
            @NgModule({ providers: [{provide: Service, useClass: NotAService, deps: [NgZone]}] })
            export class SomeModule {}
            "#,
        ),
        (
            &[],
            r#"
            import {NgModule, Pipe} from '@angular/core';
            @Pipe({ name: 'some-pipe', standalone: false }) class SomePipe {}
            @NgModule({ declarations: [SomePipe], providers: [SomePipe] })
            export class SomeModule {}
            "#,
        ),
        (
            &[],
            r#"
            import {Injectable, NgModule} from '@angular/core';
            @Injectable() export class Service {}
            @NgModule({}) class SomeModule { constructor(dep: Service) {} }
            @NgModule({ providers: [SomeModule] }) export class Module {}
            "#,
        ),
        (
            &[(
                "node_modules/@angular/core/testing/index.d.ts",
                "export declare class Testability {}",
            )],
            r#"
            import {NgModule} from '@angular/core';
            import {Testability} from '@angular/core/testing';
            @NgModule({ providers: [Testability] })
            export class SomeModule {}
            "#,
        ),
        (
            &[(
                "node_modules/@angular/core/testing/index.d.ts",
                "export declare class Testability {}",
            )],
            r#"
            import {NgModule, Injectable} from '@angular/core';
            import {Testability} from '@angular/core/testing';
            @Injectable() class TestingService {}
            @NgModule({ providers: [{provide: TestingService, useClass: Testability}] })
            export class SomeModule {}
            "#,
        ),
        (
            &[],
            r#"
            import {NgModule} from '@angular/core';
            class NoConstructorService {}
            class BlankConstructorService { constructor() {} }
            @NgModule({ providers: [NoConstructorService, BlankConstructorService] })
            export class SomeModule {}
            "#,
        ),
        (
            &[(
                "node_modules/@angular/core/testing/index.d.ts",
                "import * as i0 from '@angular/core';\nexport declare class NgZone {}\nexport declare class Testability { static ɵfac: i0.ɵɵFactoryDeclaration<Testability, never>; constructor(ngZone: NgZone); }",
            )],
            r#"
            import {NgModule, Injectable} from '@angular/core';
            import {Testability} from '@angular/core/testing';
            @Injectable() class TestingService {}
            @NgModule({ providers: [{provide: TestingService, useClass: Testability}] })
            export class SomeModule {}
            "#,
        ),
    ];

    for (extra_files, src) in ok_cases {
        let mut env = setup_env();
        for (path, content) in *extra_files {
            env.write(path, content);
        }
        env.write("test.ts", src);
        let diags = env.drive_diagnostics();
        assert!(diags.is_empty(), "{diags:#?}");
    }
}

#[test]
fn template_parsing_diagnostics_tests() {
    {
        let mut env = setup_env();
        env.write(
            "test.ts",
            r#"
            import {Component} from '@angular/core';
            @Component({ template: '<div></span>', selector: 'test-cmp' })
            export class TestCmp {}
          "#,
        );
        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1);
        assert_eq!(get_diagnostic_source_code(&diags[0]), "</span>");
    }
    {
        let mut env = setup_env();
        env.write(
            "test.ts",
            r#"
            import {Component} from '@angular/core';
            @Component({ template: '<input [value]="x ? y"/>', selector: 'test-cmp' })
            export class TestCmp { x = null; y = null; }
          "#,
        );
        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1);
        assert_eq!(get_diagnostic_source_code(&diags[0]), "x ? y");
    }
    {
        let mut env = setup_env();
        env.write(
            "test.ts",
            r#"
              import {Component} from '@angular/core';
              @Component({ template: '<input [value]="x/>', selector: 'test-cmp' })
              export class TestCmp { x = null; }
            "#,
        );
        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1);
        assert_eq!(get_diagnostic_source_code(&diags[0]), "'");
    }
    {
        let mut env = setup_env();
        env.write(
            "test.ts",
            r#"
              import {Component} from '@angular/core';
              @Component({
                template: `<input (click)="x = 'invalid'"/> {{x = 2}}`,
                selector: 'test-cmp',
              })
              export class TestCmp { x: number = 1; }
            "#,
        );
        let mut diags = env.drive_diagnostics();
        diags.sort_by_key(|d| d.start.unwrap_or(0));
        assert_eq!(diags.len(), 2, "{diags:#?}");
        assert_eq!(
            diags[0].flatten_message(),
            "Type 'string' is not assignable to type 'number'."
        );
        assert!(diags[1]
            .flatten_message()
            .contains("Parser Error: Bindings cannot contain assignments at column 5 in [x = 2]"));
    }
    {
        let mut env = setup_env();
        env.write(
            "test.ts",
            r#"
              import {Component} from '@angular/core';
              @Component({
                template: '{{ `Hello, ${first last}!` }}',
                selector: 'test-cmp',
              })
              export class TestCmp { first = 'Jane'; last = 'Doe'; }
            "#,
        );
        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1);
        assert!(diags[0]
            .flatten_message()
            .contains("Parser Error: Missing expected }"));
    }
}

#[test]
fn shadow_dom_selector_diagnostics_tests() {
    let error_cases = [
        (
            "cmp",
            "Selector of a component that uses ViewEncapsulation.ShadowDom must contain a hyphen.",
        ),
        (
            "my-Comp",
            "Selector of a ShadowDom-encapsulated component must all be in lower case.",
        ),
        (
            "123-comp",
            "Selector of a ShadowDom-encapsulated component must start with a lower case letter.",
        ),
        (
            "-comp",
            "Selector of a ShadowDom-encapsulated component must start with a lower case letter.",
        ),
    ];
    for (sel, msg) in error_cases {
        let mut env = setup_env();
        env.write(
            "test.ts",
            &format!(
                r#"
            import {{Component, ViewEncapsulation}} from '@angular/core';
            @Component({{
              template: '',
              selector: '{sel}',
              encapsulation: ViewEncapsulation.ShadowDom
            }})
            export class TestCmp {{}}
          "#
            ),
        );
        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "{diags:#?}");
        assert!(diags[0].flatten_message().contains(msg));
        assert_eq!(get_diagnostic_source_code(&diags[0]), format!("'{sel}'"));
    }

    for ok_sel in ["[button]", ".button"] {
        let mut env = setup_env();
        env.write(
            "test.ts",
            &format!(
                r#"
            import {{Component, ViewEncapsulation}} from '@angular/core';
            @Component({{
              template: '',
              selector: '{ok_sel}',
              encapsulation: ViewEncapsulation.ShadowDom
            }})
            export class TestCmp {{}}
          "#
            ),
        );
        assert!(env.drive_diagnostics().is_empty());
    }
}

#[test]
fn i18n_nested_sections_diagnostics_tests() {
    let cases = [
        ("<div i18n><div i18n>Content</div></div>", "<div i18n>Content</div>"),
        (
            "<div i18n><div><div i18n>Content</div></div></div>",
            "<div i18n>Content</div>",
        ),
        (
            "<div i18n><div><ng-container i18n>Content</ng-container></div></div>",
            "<ng-container i18n>Content</ng-container>",
        ),
    ];
    for (tmpl, expected_span) in cases {
        let mut env = setup_env();
        env.write(
            "test.ts",
            &format!(
                r#"
            import {{Component}} from '@angular/core';
            @Component({{
              selector: 'test-component',
              template: '{tmpl}'
            }})
            class TestComponent {{}}
            "#
            ),
        );
        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "{diags:#?}");
        assert_eq!(
            diags[0].flatten_message(),
            "Cannot mark an element as translatable inside of a translatable section. Please remove the nested i18n marker."
        );
        assert_eq!(get_diagnostic_source_code(&diags[0]), expected_span);
    }
}

#[test]
fn component_resource_not_found_tests() {
    // 1. templateUrl not found
    {
        let mut env = setup_env();
        env.write(
            "test.ts",
            r#"
              import {Component} from '@angular/core';
              @Component({ selector: 'test-component', templateUrl: './non-existent-file.html' })
              class TestComponent {}
            "#,
        );
        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].code, ng_error_code(ErrorCode::ComponentResourceNotFound));
        assert_eq!(
            diags[0].flatten_message(),
            "Could not find template file './non-existent-file.html'."
        );
    }
    // 2. <link rel="stylesheet"> in template not found
    {
        let mut env = setup_env();
        env.write(
            "test.ts",
            r#"
              import {Component} from '@angular/core';
              @Component({ selector: 'test-component', templateUrl: './test.html' })
              class TestComponent {}
            "#,
        );
        env.write("test.html", r#"<link rel="stylesheet" href="./non-existent-file.css">"#);
        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].code, ng_error_code(ErrorCode::ComponentResourceNotFound));
        assert_eq!(
            diags[0].flatten_message(),
            "Could not find stylesheet file './non-existent-file.css' linked from the template."
        );
    }
    // 3. styleUrls spread not found
    {
        let mut env = setup_env();
        env.write(
            "test.ts",
            r#"
              import {Component} from '@angular/core';
              @Component({ selector: 'test-component', template: '', styleUrls: [...['./non-existent-file.css']] })
              class TestComponent {}
            "#,
        );
        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].code, ng_error_code(ErrorCode::ComponentResourceNotFound));
        assert_eq!(
            diags[0].flatten_message(),
            "Could not find stylesheet file './non-existent-file.css'."
        );
    }
}

#[test]
fn passes_the_build_when_only_warnings_are_emitted() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({
          selector: 'test-component',
          template: '<div ([foo])="bar"></div>',
        })
        class TestComponent {
          bar = 'test';
        }
      "#,
    );

    let diagnostics = env.drive_diagnostics_with_exit_code(0);
    let codes: Vec<i32> = diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(codes, vec![ng_error_code(ErrorCode::InvalidBananaInBox)]);
}

#[test]
fn standalone_component_in_ngmodule_bootstrap_errors() {
    for bootstrap_expr in ["StandaloneComponent", "forwardRef(() => StandaloneComponent)"] {
        let mut env = setup_env();
        env.write(
            "test.ts",
            &format!(
                r#"
        import {{Component, NgModule, forwardRef}} from '@angular/core';

        @Component({{ selector: 'standalone-component', template: '...' }})
        class StandaloneComponent {{}}

        @NgModule({{ bootstrap: [{bootstrap_expr}] }})
        class BootstrapModule {{}}
      "#
            ),
        );
        let diagnostics = env.drive_diagnostics();
        let codes: Vec<i32> = diagnostics.iter().map(|d| d.code).collect();
        assert_eq!(codes, vec![ng_error_code(ErrorCode::NgModuleBootstrapIsStandalone)]);
    }
}

#[test]
fn complex_generic_component_and_directive_type_parameters_compile() {
    for strict_templates in [true, false] {
        {
            let mut env = setup_env();
            env.tsconfig(json!({ "strictTemplates": strict_templates }), None, None);
            env.write(
                "test.ts",
                r#"
          import {Component} from '@angular/core';

          @Component({ selector: 'app-root', template: '' })
          export class App<
            T extends object = object,
            TOptions extends { [K in keyof T]?: T[K] } = object
          > {}
        "#,
            );
            assert!(env.drive_diagnostics().is_empty());
        }
        {
            let mut env = setup_env();
            env.tsconfig(json!({ "strictTemplates": strict_templates }), None, None);
            env.write(
                "test.ts",
                r#"
            import {Directive} from '@angular/core';

            type Foo<T> = {prop: T};

            @Directive({
              host: { '[class.some-class]': 'foo || bar' },
            })
            export class TestDir<T, U = T extends Foo<infer V> ? V : never> {
              foo?: T;
              bar?: U;
            }
        "#,
            );
            assert!(env.drive_diagnostics().is_empty());
        }
    }
}


#[test]
fn injector_def_emit_optimizations_should_not_filter_components_out_of_ngmodule_imports() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Component, Injectable, NgModule} from '@angular/core';

          @Injectable()
          export class Service {}

          @NgModule({ providers: [Service] })
          export class DepModule {}

          @Component({
            selector: 'standalone-cmp',
            imports: [DepModule],
            template: '',
          })
          export class StandaloneCmp {}

          @NgModule({
            imports: [StandaloneCmp],
            exports: [StandaloneCmp],
          })
          export class Module {}
        "#,
    );
    env.drive_main();
    assert!(env
        .get_contents("test.js")
        .contains("i0.ɵɵdefineInjector({ imports: [StandaloneCmp] })"));
}

#[test]
fn injector_def_emit_optimizations_should_filter_directives_and_pipes_out_of_ngmodule_imports() {
    let mut env = setup_env();
    env.write(
        "test.ts",
        r#"
          import {Directive, ModuleWithProviders, NgModule, Pipe} from '@angular/core';
          @Directive({standalone: true})
          export class StandaloneDir {}

          @NgModule({})
          export class SubModule {};

          declare function SubModuleWithProviders(): ModuleWithProviders<SubModule>;

          @Pipe({standalone: true, name: 'st'})
          export class StandalonePipe {}

          export const LOCAL_ARRAY = [StandaloneDir, StandalonePipe, SubModule];

          export const ARRAY_WITH_MWP = [StandalonePipe, SubModuleWithProviders()];

          @NgModule({
            imports: [
              StandaloneDir,
              ...LOCAL_ARRAY,
              SubModule,
              SubModuleWithProviders(),
              ARRAY_WITH_MWP,
            ],
          })
          export class Module {}
        "#,
    );
    env.drive_main();
    let no_ws: String = env
        .get_contents("test.js")
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    assert!(
        no_ws.contains(
            "Module.ɵinj=/*@__PURE__*/i0.ɵɵdefineInjector({imports:[SubModule,SubModule,SubModuleWithProviders(),ARRAY_WITH_MWP]});"
        ),
        "{no_ws}"
    );
}

#[test]
fn input_transforms_should_compile_directive_input_with_transform_function() {
    let mut env = setup_env();
    env.write(
        "/test.ts",
        r#"
          import {Directive, Input} from '@angular/core';

          function toNumber(value: boolean | string) { return 1; }

          @Directive({standalone: true})
          export class Dir {
            @Input({transform: toNumber}) value!: number;
          }
        "#,
    );
    env.drive_main();
    assert!(env
        .get_contents("test.js")
        .contains(r#"inputs: { value: [2, "value", "value", toNumber] }"#));
    assert!(env
        .get_contents("test.d.ts")
        .contains("static ngAcceptInputType_value: boolean | string;"));
}

#[test]
fn input_transforms_should_compile_component_input_with_transform_function() {
    let mut env = setup_env();
    env.write(
        "/test.ts",
        r#"
          import {Component, Input} from '@angular/core';

          function toNumber(value: boolean | string) { return 1; }

          @Component({standalone: true, template: 'hello'})
          export class Dir {
            @Input({transform: toNumber}) value!: number;
          }
        "#,
    );
    env.drive_main();
    assert!(env
        .get_contents("test.js")
        .contains(r#"inputs: { value: [2, "value", "value", toNumber] }"#));
    assert!(env
        .get_contents("test.d.ts")
        .contains("static ngAcceptInputType_value: boolean | string;"));
}

#[test]
fn input_transforms_should_compile_input_with_generic_parameter() {
    let mut env = setup_env();
    env.write("types.ts", "export interface GenericWrapper<T> { value: T; }");
    env.write(
        "/test.ts",
        r#"
            import {Directive, Input} from '@angular/core';
            import {GenericWrapper} from './types';

            function toNumber(value: boolean | string | GenericWrapper<string>) { return 1; }

            @Directive({standalone: true})
            export class Dir {
              @Input({transform: toNumber}) value!: number;
            }
          "#,
    );
    env.drive_main();
    let dts = env.get_contents("test.d.ts");
    assert!(env
        .get_contents("test.js")
        .contains(r#"inputs: { value: [2, "value", "value", toNumber] }"#));
    assert!(dts.contains(r#"import * as i1 from "./types""#));
    assert!(dts.contains("static ngAcceptInputType_value: boolean | string | i1.GenericWrapper<string>;"));
}

#[test]
fn input_transforms_should_compile_input_with_nested_generic_parameters() {
    let mut env = setup_env();
    env.write("types.ts", "export interface GenericWrapper<T> { value: T; }");
    env.write("other-types.ts", "export class GenericClass<T> { foo!: T; }");
    env.write(
        "/test.ts",
        r#"
              import {Directive, Input} from '@angular/core';
              import {GenericWrapper} from './types';
              import {GenericClass} from './other-types';

              function toNumber(value: boolean | string | GenericWrapper<GenericClass<string>>) { return 1; }

              @Directive({standalone: true})
              export class Dir {
                @Input({transform: toNumber}) value!: number;
              }
            "#,
    );
    env.drive_main();
    let dts = env.get_contents("test.d.ts");
    assert!(dts.contains(r#"import * as i1 from "./types""#));
    assert!(dts.contains(r#"import * as i2 from "./other-types""#));
    assert!(dts.contains(
        "static ngAcceptInputType_value: boolean | string | i1.GenericWrapper<i2.GenericClass<string>>;"
    ));
}

#[test]
fn input_transforms_should_compile_input_with_external_transform_function() {
    let mut env = setup_env();
    env.write(
        "node_modules/external/index.d.ts",
        r#"
          export interface ExternalObj { foo: boolean; }
          export type ExternalToNumberType = string | boolean | ExternalObj;
          export declare function externalToNumber(val: ExternalToNumberType): number;
        "#,
    );
    env.write(
        "/test.ts",
        r#"
          import {Directive, Input} from '@angular/core';
          import {externalToNumber} from 'external';

          @Directive({standalone: true})
          export class Dir {
            @Input({transform: externalToNumber}) value!: number;
          }
        "#,
    );
    env.drive_main();
    let js = env.get_contents("test.js");
    let dts = env.get_contents("test.d.ts");
    assert!(js.contains("externalToNumber"));
    assert!(js.contains(r#"inputs: { value: [2, "value", "value", externalToNumber] }"#));
    assert!(dts.contains(r#"import * as i1 from "external";"#));
    assert!(dts.contains("static ngAcceptInputType_value: i1.ExternalToNumberType;"));
}

#[test]
fn input_transforms_should_compile_input_with_inline_transform_function() {
    let mut env = setup_env();
    env.write(
        "node_modules/external/index.d.ts",
        r#"
          export interface ExternalObj { foo: boolean; }
          export type ExternalToNumberType = string | boolean | ExternalObj;
        "#,
    );
    env.write(
        "/test.ts",
        r#"
          import {Directive, Input} from '@angular/core';
          import {ExternalToNumberType} from 'external';

          @Directive({standalone: true})
          export class Dir {
            @Input({transform: (value: ExternalToNumberType) => value ? 1 : 0}) value!: number;
          }
        "#,
    );
    env.drive_main();
    let js = env.get_contents("test.js");
    let dts = env.get_contents("test.d.ts");
    assert!(js.contains(r#"inputs: { value: [2, "value", "value", (value) => value ? 1 : 0] }"#));
    assert!(dts.contains(r#"import * as i1 from "external";"#));
    assert!(dts.contains("static ngAcceptInputType_value: i1.ExternalToNumberType;"));
}

#[test]
fn input_transforms_should_compile_input_referencing_imported_function_with_literal_types() {
    let mut env = setup_env();
    env.write(
        "/transforms.ts",
        r#"
          export function toBoolean(value: boolean | '' | 'true' | 'false'): boolean {
            return !!value;
          }
        "#,
    );
    env.write(
        "/test.ts",
        r#"
          import {Directive, Input} from '@angular/core';
          import {toBoolean} from './transforms';

          @Directive({standalone: true})
          export class Dir {
            @Input({transform: toBoolean}) value!: number;
          }
        "#,
    );
    env.drive_main();
    assert!(env
        .get_contents("test.js")
        .contains(r#"inputs: { value: [2, "value", "value", toBoolean] }"#));
    assert!(env
        .get_contents("test.d.ts")
        .contains(r#"static ngAcceptInputType_value: boolean | "" | "true" | "false";"#));
}

#[test]
fn input_transforms_should_compile_directive_input_with_this_typing() {
    let mut env = setup_env();
    env.write(
        "/test.ts",
        r#"
          import {Directive, Input} from '@angular/core';

          function toNumber(this: Dir, value: boolean | string) { return 1; }

          @Directive({standalone: true})
          export class Dir {
            @Input({transform: toNumber}) value!: number;
          }
        "#,
    );
    env.drive_main();
    assert!(env
        .get_contents("test.js")
        .contains(r#"inputs: { value: [2, "value", "value", toNumber] }"#));
    assert!(env
        .get_contents("test.d.ts")
        .contains("static ngAcceptInputType_value: boolean | string;"));
}

#[test]
fn input_transforms_should_treat_only_this_parameter_as_unknown() {
    let mut env = setup_env();
    env.write(
        "/test.ts",
        r#"
          import {Directive, Input} from '@angular/core';

          function toNumber(this: Dir) { return 1; }

          @Directive({standalone: true})
          export class Dir {
            @Input({transform: toNumber}) value!: number;
          }
        "#,
    );
    env.drive_main();
    assert!(env
        .get_contents("test.js")
        .contains(r#"inputs: { value: [2, "value", "value", toNumber] }"#));
    assert!(env
        .get_contents("test.d.ts")
        .contains("static ngAcceptInputType_value: unknown;"));
}

#[test]
fn input_transforms_should_compile_input_using_ambient_type() {
    let mut env = setup_env();
    env.write(
        "node_modules/external/index.d.ts",
        r#"
          import {ElementRef} from '@angular/core';
          export declare function coerceElement(value: HTMLElement | ElementRef<HTMLElement>): HTMLElement;
        "#,
    );
    env.write(
        "/test.ts",
        r#"
          import {Directive, Input} from '@angular/core';
          import {coerceElement} from 'external';

          @Directive({standalone: true})
          export class Dir {
            @Input({transform: coerceElement}) element!: HTMLElement;
          }
        "#,
    );
    env.drive_main();
    assert!(env
        .get_contents("test.js")
        .contains(r#"inputs: { element: [2, "element", "element", coerceElement] }"#));
    assert!(env
        .get_contents("test.d.ts")
        .contains("static ngAcceptInputType_element: HTMLElement | i0.ElementRef<HTMLElement>;"));
}

#[test]
fn input_transforms_should_compile_input_whose_name_needs_to_be_quoted() {
    let mut env = setup_env();
    env.write(
        "/test.ts",
        r#"
          import {Directive, Input} from '@angular/core';

          @Directive({selector: '[dir]'})
          export class Dir {
            @Input({transform: (value: string) => value}) 'aria-label': string = '';
          }
        "#,
    );
    env.drive_main();
    assert!(env
        .get_contents("test.d.ts")
        .contains(r#"static "ngAcceptInputType_aria-label": string;"#));
}

#[test]
fn input_transforms_should_compile_input_in_inputs_array_referenced_via_constant() {
    let mut env = setup_env();
    env.write(
        "/test.ts",
        r#"
          import {Directive} from '@angular/core';

          const INPUT_CONFIG = {
            name: 'value',
            transform: (value: boolean | string) => 1,
          };

          @Directive({
            selector: '[dir]',
            inputs: [INPUT_CONFIG],
          })
          export class Dir {
            value!: number;
          }
        "#,
    );
    env.drive_main();
    assert!(env
        .get_contents("test.js")
        .contains(r#"inputs: { value: [2, "value", "value", (value) => 1] }"#));
    assert!(env
        .get_contents("test.d.ts")
        .contains("static ngAcceptInputType_value: boolean | string;"));
}

#[test]
fn debug_info_forbid_orphan_rendering_tests() {
    // 1 & 2: forbidOrphanComponents: true
    for _ in 0..2 {
        let mut env = setup_env();
        env.write(
            "tsconfig.json",
            &serde_json::to_string_pretty(&json!({
                "extends": "./tsconfig-base.json",
                "angularCompilerOptions": { "forbidOrphanComponents": true }
            }))
            .unwrap(),
        );
        env.write(
            "test.ts",
            r#"
            import {Component} from '@angular/core';
            @Component({ template: '...' })
            export class Comp {}
            "#,
        );
        env.drive_main();
        assert!(env
            .get_contents("test.js")
            .contains("forbidOrphanRendering: true"));
    }
    // 3: not set
    {
        let mut env = setup_env();
        env.write(
            "test.ts",
            r#"
          import {Component} from '@angular/core';
          @Component({ template: '...' })
          export class Comp {}
      "#,
        );
        env.drive_main();
        assert!(!env
            .get_contents("test.js")
            .contains("forbidOrphanRendering:"));
    }
}

#[test]
fn tsickle_compatibility_should_preserve_fileoverview_comments() {
    let mut env = setup_env();
    env.tsconfig(json!({ "annotateForClosureCompiler": true }), None, None);
    env.write(
        "test.ts",
        r#"
          // type-only import that will be elided.
          import {SimpleChanges} from '@angular/core';

          export class X {
            p: SimpleChanges = null!;
          }
        "#,
    );

    let fake_tsickle_transform: CustomTsTransformer = Arc::new(|sf, ctx| {
        let factory = ctx.factory.as_node_factory();
        let not_emitted = ctx.new_not_emitted_statement(sf.as_node());
        ctx.add_synthetic_leading_comment(
            not_emitted,
            tsrs_ast::Kind::MultiLineCommentTrivia,
            "*\n * @fileoverview Closure comment\n * @suppress bla1\n * @suppress bla2\n",
            true,
        );
        let mut stmts = vec![not_emitted];
        stmts.extend_from_slice(sf.statements().nodes());
        let list = factory.new_node_list(stmts);
        factory
            .update_source_file(sf.as_node(), list, sf.end_of_file_token)
            .as_source_file_p()
    });

    env.drive_main_with_transformers(NgCustomTransformers {
        before_ts: vec![fake_tsickle_transform],
        after_ts: Vec::new(),
    });
    assert!(
        env.get_contents("test.js")
            .contains("* @fileoverview Closure comment"),
        "{}",
        env.get_contents("test.js")
    );
}

#[test]
fn standalone_by_default_opt_out_tests() {
    let standalone_by_default_src = r#"
            import {Directive, Component, Pipe, NgModule} from '@angular/core';

            @Directive()
            export class TestDir {}

            @Component({template: ''})
            export class TestComp {}

            @Pipe({name: 'test'})
            export class TestPipe {}

            @NgModule({
              declarations: [TestDir, TestComp, TestPipe]
            })
            export class TestModule {}
          "#;

    // 1. Default
    {
        let mut env = setup_env();
        env.write("/test.ts", standalone_by_default_src);
        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 3, "{diags:#?}");
        assert!(diags[0]
            .flatten_message()
            .contains("Directive TestDir is standalone, and cannot be declared in an NgModule."));
        assert!(diags[1]
            .flatten_message()
            .contains("Component TestComp is standalone, and cannot be declared in an NgModule."));
        assert!(diags[2]
            .flatten_message()
            .contains("Pipe TestPipe is standalone, and cannot be declared in an NgModule."));
    }
    // 2. v19 pre-release
    {
        let mut env = setup_env();
        env.tsconfig(json!({ "_angularCoreVersion": "19.1.0-next.0" }), None, None);
        env.write("/test.ts", standalone_by_default_src);
        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 3, "{diags:#?}");
    }
    // 3. v18.2.10 disables standalone by default
    {
        let mut env = setup_env();
        env.tsconfig(json!({ "_angularCoreVersion": "18.2.10" }), None, None);
        env.write(
            "/test.ts",
            r#"
            import {Directive, Component, Pipe, NgModule} from '@angular/core';

            @Directive()
            export class TestDir {}

            @Component({template: ''})
            export class TestComp {}

            @Pipe({name: 'test'})
            export class TestPipe {}

            @NgModule({
              imports: [TestDir, TestComp, TestPipe]
            })
            export class TestModule {}
          "#,
        );
        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 3, "{diags:#?}");
        assert!(diags[0]
            .flatten_message()
            .contains("The directive 'TestDir' appears in 'imports', but is not standalone"));
        assert!(diags[1]
            .flatten_message()
            .contains("The component 'TestComp' appears in 'imports', but is not standalone"));
        assert!(diags[2]
            .flatten_message()
            .contains("The pipe 'TestPipe' appears in 'imports', but is not standalone"));
    }
    // 4. Not recurse when non-standalone component is both declared and imported
    {
        let mut env = setup_env();
        env.write(
            "/test.ts",
            r#"
            import {Component, NgModule} from '@angular/core';

            @Component({standalone: false, template: ''})
            export class TestComp {}

            @NgModule({
              declarations: [TestComp],
              imports: [TestComp],
            })
            export class TestModule {}
          "#,
        );
        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "{diags:#?}");
        assert!(diags[0]
            .flatten_message()
            .contains("The component 'TestComp' appears in 'imports', but is not standalone"));
    }
}
