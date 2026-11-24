//! 1:1 port of `@angular/compiler-cli/test/ngtsc/ngtsc_spec.ts` (Part 7: lines 9583-11226).

use ngrs_ngtsc::diagnostics::{ErrorCode, ng_error_code};
use serde_json::json;

use crate::env::{NgtscTestEnvironment, get_diagnostic_source_code, trim, Regex};

fn setup_env() -> NgtscTestEnvironment {
    let mut env = NgtscTestEnvironment::setup();
    env.tsconfig_default();
    env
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
