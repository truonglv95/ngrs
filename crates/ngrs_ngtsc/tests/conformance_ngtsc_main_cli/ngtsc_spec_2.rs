//! 1:1 port of `@angular/compiler-cli/test/ngtsc/ngtsc_spec.ts` (Part 2: lines 2464-3780).

use ngrs_ngtsc::diagnostics::{ErrorCode, ng_error_code};
use serde_json::json;

use crate::env::{NgtscTestEnvironment, get_diagnostic_source_code, trim, Regex};

fn setup_env() -> NgtscTestEnvironment {
    let mut env = NgtscTestEnvironment::setup();
    env.tsconfig_default();
    env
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
