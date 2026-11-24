//! 1:1 Rust port of `_submodules/angular/packages/compiler-cli/test/ngtsc/standalone_spec.ts` (40 tests).

use ngrs_ngtsc::diagnostics::{ErrorCode, ng_error_code};
use serde_json::json;
use tsrs_ast::{Node, get_source_file_of_node, is_identifier};
use tsrs_core::P;

use crate::test_env::{
    NgtscTestEnvironment, TestEnvOptions, collapse_ws, diagnostic_to_node, extract_message,
    get_diagnostic_source_code, get_related_source_code,
};

fn setup_env() -> NgtscTestEnvironment {
    let env = NgtscTestEnvironment::setup(TestEnvOptions::with_fake_common());
    env.tsconfig(json!({ "strictTemplates": true }));
    env
}

fn trimmed_node_text(node: P<Node>) -> String {
    let sf = get_source_file_of_node(node).expect("source file");
    let start = node.pos().source_offset().unwrap() as usize;
    let end = node.end().source_offset().unwrap() as usize;
    sf.text()[start..end].trim().to_owned()
}

mod component_side {
    use super::*;

    #[test]
    fn should_compile_a_basic_standalone_component() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
              import {Component, Directive} from '@angular/core';

              @Directive({
                selector: '[dir]',
              })
              export class TestDir {}

              @Component({
                selector: 'test-cmp',
                template: '<div dir></div>',
                imports: [TestDir],
              })
              export class TestCmp {}
            ",
        );
        env.drive_main();
        let js_code = env.get_contents("test.js");
        assert!(
            js_code.contains("dependencies: [TestDir]"),
            "js:\n{js_code}"
        );

        let dts_code = env.get_contents("test.d.ts");
        assert!(
            dts_code.contains(
                r#"i0.ɵɵDirectiveDeclaration<TestDir, "[dir]", never, {}, {}, never, never, true, never>;"#
            ),
            "dts:\n{dts_code}"
        );
        assert!(
            dts_code.contains(
                r#"i0.ɵɵComponentDeclaration<TestCmp, "test-cmp", never, {}, {}, never, never, true, never>;"#
            ),
            "dts:\n{dts_code}"
        );
    }

    #[test]
    fn should_compile_a_recursive_standalone_component() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
              import {Component, Directive} from '@angular/core';

              @Component({
                selector: 'test-cmp',
                template: '<test-cmp></test-cmp>',
              })
              export class TestCmp {}
            ",
        );
        env.drive_main();
        let js_code = env.get_contents("test.js");
        assert!(
            js_code.contains("dependencies: [TestCmp]"),
            "js:\n{js_code}"
        );
    }

    #[test]
    fn should_compile_a_basic_standalone_pipe() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Pipe} from '@angular/core';

          @Pipe({name: 'test'})
          export class TestPipe {
            transform(value: any): any {}
          }
        ",
        );
        env.drive_main();
        let _js_code = env.get_contents("test.js");

        let dts_code = env.get_contents("test.d.ts");
        assert!(
            dts_code.contains(r#"i0.ɵɵPipeDeclaration<TestPipe, "test", true>"#),
            "dts:\n{dts_code}"
        );
    }

    #[test]
    fn should_use_existing_imports_for_dependencies() {
        let env = setup_env();
        env.write(
            "dep.ts",
            r"
          import {Directive} from '@angular/core';

          @Directive({selector: '[dir]'})
          export class TestDir {}
        ",
        );
        env.write(
            "test.ts",
            r"
          import {Component} from '@angular/core';
          import {TestDir} from './dep';

          @Component({
            imports: [TestDir],
            selector: 'test-cmp',
            template: '<div dir></div>',
          })
          export class TestCmp {}
        ",
        );

        env.drive_main();

        let js_contents = env.get_contents("test.js");
        assert!(
            js_contents.contains("dependencies: [TestDir]"),
            "js:\n{js_contents}"
        );
    }

    #[test]
    fn should_compile_a_standalone_component_even_in_the_presence_of_cycles() {
        let env = setup_env();
        env.write(
            "dep.ts",
            r"
          import {Directive, Input} from '@angular/core';

          // This import creates a cycle, since 'test.ts' imports 'dir.ts'.
          import {TestType} from './test';

          @Directive({selector: '[dir]'})
          export class TestDir {
            @Input() value?: TestType;
          }
        ",
        );
        env.write(
            "test.ts",
            r"
          import {Component} from '@angular/core';
          import {TestDir} from './dep';

          export interface TestType {
            value: string;
          }

          @Component({
            imports: [TestDir],
            selector: 'test-cmp',
            template: '<div dir></div>',
          })
          export class TestCmp {}
        ",
        );

        env.drive_main();

        let js_contents = env.get_contents("test.js");
        assert!(
            js_contents.contains("dependencies: [TestDir]"),
            "js:\n{js_contents}"
        );
    }

    #[test]
    fn should_compile_a_standalone_component_in_a_cycle_with_its_module() {
        let env = setup_env();
        env.write(
            "module.ts",
            r"
          import {Component, NgModule, forwardRef} from '@angular/core';

          import {StandaloneCmp} from './component';

          @Component({
            selector: 'module-cmp',
            template: '<standalone-cmp></standalone-cmp>',
            standalone: false,
          })
          export class ModuleCmp {}

          @NgModule({
            declarations: [ModuleCmp],
            exports: [ModuleCmp],
            imports: [forwardRef(() => StandaloneCmp)],
          })
          export class Module {}
        ",
        );

        env.write(
            "component.ts",
            r"
          import {Component, forwardRef} from '@angular/core';

          import {Module} from './module';

          @Component({
            imports: [forwardRef(() => Module)],
            selector: 'standalone-cmp',
            template: '<module-cmp></module-cmp>',
          })
          export class StandaloneCmp {}
        ",
        );
        env.drive_main();

        let module_js = collapse_ws(&env.get_contents("module.js"));
        assert!(
            module_js.contains(
                "i0.ɵɵsetComponentScope(ModuleCmp, function () { return [i1.StandaloneCmp]; }, []);"
            ) || module_js.contains(
                "i0.ɵɵsetComponentScope( ModuleCmp, function () { return [i1.StandaloneCmp]; }, [] );"
            ),
            "module.js:\n{module_js}"
        );

        let cmp_js = env.get_contents("component.js");
        assert!(
            cmp_js.contains("dependencies: () => [Module, i1.ModuleCmp]"),
            "component.js:\n{cmp_js}"
        );
    }

    #[test]
    fn should_error_when_a_non_standalone_component_tries_to_use_imports() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
              import {Component, Directive} from '@angular/core';

              @Directive({selector: '[dir]'})
              export class TestDir {}

              @Component({
                selector: 'test-cmp',
                template: '<div dir></div>',
                imports: [TestDir],
                standalone: false,
              })
              export class TestCmp {}
            ",
        );
        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert_eq!(diags[0].code, ng_error_code(ErrorCode::ComponentNotStandalone));
        assert_eq!(get_diagnostic_source_code(&diags[0]), "[TestDir]");
    }

    #[test]
    fn should_compile_a_standalone_component_with_schema_support() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
              import {Component, NO_ERRORS_SCHEMA} from '@angular/core';

              @Component({
                selector: 'test-cmp',
                template: '<is-unknown></is-unknown>',
                schemas: [NO_ERRORS_SCHEMA],
              })
              export class TestCmp {}
            ",
        );
        env.drive_main();

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 0, "diags: {diags:#?}");

        let js_code = env.get_contents("test.js");
        assert!(
            js_code.contains(r#"i0.ɵɵdomElement(0, "is-unknown");"#),
            "js:\n{js_code}"
        );

        let aot_end = js_code
            .find(r#"(() => { (typeof ngDevMode === "undefined" || ngDevMode)"#)
            .unwrap_or(js_code.len());
        let js_code_aot = &js_code[..aot_end];
        assert!(
            !js_code_aot.contains("schemas: [NO_ERRORS_SCHEMA]"),
            "js_aot:\n{js_code_aot}"
        );
    }

    #[test]
    fn should_error_when_a_non_standalone_component_tries_to_use_schemas() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
              import {Component, NO_ERRORS_SCHEMA} from '@angular/core';

              @Component({
                selector: 'test-cmp',
                template: '<div></div>',
                schemas: [NO_ERRORS_SCHEMA],
                standalone: false,
              })
              export class TestCmp {}
            ",
        );
        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert_eq!(diags[0].code, ng_error_code(ErrorCode::ComponentNotStandalone));
        assert_eq!(
            extract_message(&diags[0]),
            "'schemas' is only valid on a component that is standalone."
        );
        assert_eq!(get_diagnostic_source_code(&diags[0]), "[NO_ERRORS_SCHEMA]");
    }

    #[test]
    fn should_compile_a_standalone_component_that_imports_an_ng_module() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
              import {Component, Directive, NgModule} from '@angular/core';

              @Directive({
                selector: '[dir]',
                standalone: false,
              })
              export class TestDir {}

              @NgModule({
                declarations: [TestDir],
                exports: [TestDir],
              })
              export class TestModule {}

              @Component({
                selector: 'test-cmp',
                template: '<div dir></div>',
                imports: [TestModule],
              })
              export class TestCmp {}
            ",
        );
        env.drive_main();
        let js = env.get_contents("test.js");
        assert!(
            js.contains("dependencies: [TestModule, TestDir]"),
            "js:\n{js}"
        );
    }

    #[test]
    fn should_allow_nested_arrays_in_standalone_component_imports() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
              import {Component, Directive} from '@angular/core';

              @Directive({
                selector: '[dir]',
              })
              export class TestDir {}

              export const DIRECTIVES = [TestDir];

              @Component({
                selector: 'test-cmp',
                template: '<div dir></div>',
                imports: [DIRECTIVES],
              })
              export class TestCmp {}
            ",
        );
        env.drive_main();
        let js = env.get_contents("test.js");
        assert!(js.contains("dependencies: [TestDir]"), "js:\n{js}");
    }

    #[test]
    fn should_deduplicate_standalone_component_imports() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
              import {Component, Directive} from '@angular/core';

              @Directive({selector: '[dir]'})
              export class TestDir {}

              export const DIRECTIVES = [TestDir];

              @Component({
                selector: 'test-cmp',
                template: '<div dir></div>',
                imports: [TestDir, DIRECTIVES],
              })
              export class TestCmp {}
            ",
        );
        env.drive_main();
        let js = env.get_contents("test.js");
        assert!(js.contains("dependencies: [TestDir]"), "js:\n{js}");
    }

    #[test]
    fn should_error_when_a_standalone_component_imports_a_non_standalone_entity() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Component, Directive, NgModule} from '@angular/core';

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class TestDir {}

          @NgModule({
            declarations: [TestDir],
            exports: [TestDir],
          })
          export class TestModule {}

          @Component({
            selector: 'test-cmp',
            template: '<div dir></div>',
            imports: [TestDir],
          })
          export class TestCmp {}
        ",
        );
        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert_eq!(
            diags[0].code,
            ng_error_code(ErrorCode::ComponentImportNotStandalone)
        );
        assert_eq!(get_diagnostic_source_code(&diags[0]), "TestDir");

        assert!(!diags[0].related_information.is_empty());
        assert_eq!(
            get_related_source_code(&diags[0].related_information[0]),
            "TestModule"
        );
        let rel_msg = &diags[0].related_information[0].message_text;
        assert!(
            rel_msg.starts_with("It can be imported using its '")
                && rel_msg.ends_with("' NgModule instead."),
            "rel_msg: {rel_msg}"
        );
    }

    #[test]
    fn should_error_when_a_standalone_component_imports_a_module_with_providers_using_a_foreign_function()
     {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
             import {Component, ModuleWithProviders, NgModule} from '@angular/core';

             @NgModule({})
             export class TestModule {}

             declare function moduleWithProviders(): ModuleWithProviders<TestModule>;

             @Component({
               selector: 'test-cmp',
               template: '<div></div>',
               // @ts-ignore
               imports: [moduleWithProviders()],
             })
             export class TestCmpWithLiteralImports {}

             const IMPORTS = [moduleWithProviders()];

             @Component({
               selector: 'test-cmp',
               template: '<div></div>',
               // @ts-ignore
               imports: IMPORTS,
             })
             export class TestCmpWithReferencedImports {}
           ",
        );
        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 2, "diags: {diags:#?}");
        assert_eq!(
            diags[0].code,
            ng_error_code(ErrorCode::ComponentUnknownImport)
        );
        assert_eq!(
            get_diagnostic_source_code(&diags[0]),
            "moduleWithProviders()"
        );

        assert_eq!(
            diags[1].code,
            ng_error_code(ErrorCode::ComponentUnknownImport)
        );
        assert_eq!(get_diagnostic_source_code(&diags[1]), "IMPORTS");
    }

    #[test]
    fn should_error_when_a_standalone_component_imports_a_module_with_providers() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Component, ModuleWithProviders, NgModule} from '@angular/core';

          @NgModule({})
          export class TestModule {
            static forRoot(): ModuleWithProviders<TestModule> {
              return {ngModule: TestModule};
            }
          }

          @Component({
            selector: 'test-cmp',
            template: '<div></div>',
            // @ts-ignore
            imports: [TestModule.forRoot()],
          })
          export class TestCmp {}
        ",
        );
        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert_eq!(
            diags[0].code,
            ng_error_code(ErrorCode::ComponentUnknownImport)
        );
        assert_eq!(
            get_diagnostic_source_code(&diags[0]),
            "[TestModule.forRoot()]"
        );
    }

    #[test]
    fn should_error_when_a_standalone_component_imports_a_non_standalone_entity_with_a_specific_error_when_that_entity_is_not_exported()
     {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
            import {Component, Directive, NgModule} from '@angular/core';

            @Directive({
              selector: '[dir]',
              standalone: false,
            })
            export class TestDir {}

            @NgModule({
              declarations: [TestDir],
            })
            export class TestModule {}

            @Component({
              selector: 'test-cmp',
              template: '<div dir></div>',
              imports: [TestDir],
            })
            export class TestCmp {}
          ",
        );
        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert_eq!(
            diags[0].code,
            ng_error_code(ErrorCode::ComponentImportNotStandalone)
        );
        assert_eq!(get_diagnostic_source_code(&diags[0]), "TestDir");

        assert!(!diags[0].related_information.is_empty());
        assert_eq!(
            get_related_source_code(&diags[0].related_information[0]),
            "TestModule"
        );
        assert_eq!(
            diags[0].related_information[0].message_text,
            "It's declared in the 'TestModule' NgModule, but is not exported. Consider exporting it and importing the NgModule instead."
        );
    }

    #[test]
    fn should_type_check_standalone_component_templates() {
        let env = setup_env();
        env.write(
            "test.ts",
            r#"
          import {Component, Input, NgModule} from '@angular/core';

          @Component({
            selector: 'not-standalone',
            template: '',
            standalone: false,
          })
          export class NotStandaloneCmp {
            @Input() value!: string;
          }

          @NgModule({
            declarations: [NotStandaloneCmp],
            exports: [NotStandaloneCmp],
          })
          export class NotStandaloneModule {}

          @Component({
            selector: 'is-standalone',
            template: '',
          })
          export class IsStandaloneCmp {
            @Input() value!: string;
          }

          @Component({
            selector: 'test-cmp',
            imports: [NotStandaloneModule, IsStandaloneCmp],
            template: '<not-standalone [value]="3"></not-standalone><is-standalone [value]="true"></is-standalone>',
          })
          export class TestCmp {}
        "#,
        );

        let raw = env.drive_diagnostics();
        let diags: Vec<&str> = raw.iter().map(extract_message).collect();
        assert_eq!(diags.len(), 2, "diags: {diags:#?}");
        assert!(diags.contains(&"Type 'number' is not assignable to type 'string'."));
        assert!(diags.contains(&"Type 'boolean' is not assignable to type 'string'."));
    }

    #[test]
    fn should_not_spam_errors_if_imports_is_misconfigured() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Component, Input} from '@angular/core';

          @Component({
            selector: 'dep-cmp',
            template: '',
          })
          export class DepCmp {}

          @Component({
            imports: [DepCmp],
            selector: 'test-cmp',
            template: '<dep-cmp></dep-cmp>',
            standalone: false,
          })
          export class TestCmp {}
        ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert!(extract_message(&diags[0]).contains("imports"));
    }

    #[test]
    fn should_handle_a_forward_ref_used_inside_imports() {
        let env = setup_env();
        env.write(
            "test.ts",
            r#"
          import {Component, forwardRef} from '@angular/core';

          @Component({
            selector: 'test',
            imports: [forwardRef(() => StandaloneComponent)],
            template: "<other-standalone></other-standalone>"
          })
          class TestComponent {
          }

          @Component({selector: 'other-standalone', template: ""})
          class StandaloneComponent {
          }
        "#,
        );
        env.drive_main();
        let js_code = env.get_contents("test.js");
        assert!(
            js_code.contains("dependencies: () => [StandaloneComponent]"),
            "js:\n{js_code}"
        );
    }
}

mod ng_module_side {
    use super::*;

    #[test]
    fn should_not_allow_a_standalone_component_to_be_declared_in_an_ng_module() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
              import {Component, NgModule} from '@angular/core';

              @Component({
                selector: 'test-cmp',
                template: 'Test',
              })
              export class TestCmp {}

              @NgModule({
                declarations: [TestCmp],
              })
              export class TestModule {}
            ",
        );
        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert_eq!(
            diags[0].code,
            ng_error_code(ErrorCode::NgModuleDeclarationIsStandalone)
        );
        assert!(extract_message(&diags[0]).contains("Component TestCmp is standalone"));
        assert_eq!(get_diagnostic_source_code(&diags[0]), "TestCmp");
    }

    #[test]
    fn should_not_allow_a_standalone_pipe_to_be_declared_in_an_ng_module() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Pipe, NgModule} from '@angular/core';

          @Pipe({name: 'test'})
          export class TestPipe {}

          @NgModule({
            declarations: [TestPipe],
          })
          export class TestModule {}
        ",
        );
        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert_eq!(
            diags[0].code,
            ng_error_code(ErrorCode::NgModuleDeclarationIsStandalone)
        );
        assert!(extract_message(&diags[0]).contains("Pipe TestPipe is standalone"));
        assert_eq!(get_diagnostic_source_code(&diags[0]), "TestPipe");
    }

    #[test]
    fn should_allow_a_standalone_component_to_be_imported_by_an_ng_module() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Component, NgModule} from '@angular/core';

          @Component({
            selector: 'st-cmp',
            template: 'Test',
          })
          export class StandaloneCmp {}

          @Component({
            selector: 'test-cmp',
            template: '<st-cmp></st-cmp>',
            standalone: false,
          })
          export class TestCmp {}

          @NgModule({
            declarations: [TestCmp],
            imports: [StandaloneCmp],
          })
          export class TestModule {}
        ",
        );
        env.drive_main();
        let js = env.get_contents("test.js");
        assert!(js.contains("dependencies: [StandaloneCmp]"), "js:\n{js}");
    }

    #[test]
    fn should_allow_a_standalone_directive_to_be_imported_by_an_ng_module() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Component, Directive, NgModule} from '@angular/core';

          @Directive({selector: '[st-dir]'})
          export class StandaloneDir {}

          @Component({
            selector: 'test-cmp',
            template: '<div st-dir></div>',
            standalone: false,
          })
          export class TestCmp {}

          @NgModule({
            declarations: [TestCmp],
            imports: [StandaloneDir],
          })
          export class TestModule {}
        ",
        );
        env.drive_main();
        let js = env.get_contents("test.js");
        assert!(js.contains("dependencies: [StandaloneDir]"), "js:\n{js}");
    }

    #[test]
    fn should_allow_a_standalone_pipe_to_be_imported_by_an_ng_module() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Component, Pipe, NgModule} from '@angular/core';

          @Pipe({name: 'stpipe'})
          export class StandalonePipe {
            transform(value: any): any {
              return value;
            }
          }

          @Component({
            selector: 'test-cmp',
            template: '{{data | stpipe}}',
            standalone: false,
          })
          export class TestCmp {
            data = 'test';
          }

          @NgModule({
            declarations: [TestCmp],
            imports: [StandalonePipe],
          })
          export class TestModule {}
        ",
        );
        env.drive_main();
        let js = env.get_contents("test.js");
        assert!(js.contains("dependencies: [StandalonePipe]"), "js:\n{js}");
    }

    #[test]
    fn should_error_when_a_standalone_entity_is_exported_by_an_ng_module_without_importing_it_first() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Component, Directive, NgModule} from '@angular/core';

          @Directive({selector: '[dir]'})
          export class TestDir {}

          @NgModule({
            exports: [TestDir],
          })
          export class TestModule {}
        ",
        );
        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert_eq!(
            diags[0].code,
            ng_error_code(ErrorCode::NgModuleInvalidReexport)
        );
        assert!(extract_message(&diags[0]).contains("it must be imported first"));
        let gp = diagnostic_to_node(&diags[0], is_identifier)
            .parent()
            .unwrap()
            .parent()
            .unwrap();
        assert_eq!(trimmed_node_text(gp), "exports: [TestDir]");
    }

    #[test]
    fn should_error_when_a_non_standalone_entity_is_imported_into_an_ng_module() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Component, Directive, NgModule} from '@angular/core';

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class TestDir {}

          @NgModule({
            imports: [TestDir],
          })
          export class TestModule {}
        ",
        );
        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert!(extract_message(&diags[0]).contains("is not standalone"));
        let gp = diagnostic_to_node(&diags[0], is_identifier)
            .parent()
            .unwrap()
            .parent()
            .unwrap();
        assert_eq!(trimmed_node_text(gp), "imports: [TestDir]");
    }
}

mod from_libraries {
    use super::*;

    #[test]
    fn should_consume_standalone_directives_from_libraries() {
        let env = setup_env();
        env.write(
            "lib.d.ts",
            r#"
          import {ɵɵDirectiveDeclaration} from '@angular/core';

          export declare class StandaloneDir {
            static ɵdir: ɵɵDirectiveDeclaration<StandaloneDir, "[dir]", never, {}, {}, never, never, true>;
          }
        "#,
        );
        env.write(
            "test.ts",
            r"
          import {Component} from '@angular/core';
          import {StandaloneDir} from './lib';

          @Component({
            selector: 'test-cmp',
            template: '<div dir></div>',
            imports: [StandaloneDir],
          })
          export class TestCmp {}
        ",
        );
        env.drive_main();

        let js_code = env.get_contents("test.js");
        assert!(
            js_code.contains("dependencies: [StandaloneDir]"),
            "js:\n{js_code}"
        );
    }

    #[test]
    fn should_consume_standalone_components_from_libraries() {
        let env = setup_env();
        env.write(
            "lib.d.ts",
            r#"
          import {ɵɵComponentDeclaration} from '@angular/core';

          export declare class StandaloneCmp {
            static ɵcmp: ɵɵComponentDeclaration<StandaloneCmp, "standalone-cmp", never, {}, {}, never, never, true>;
          }
        "#,
        );
        env.write(
            "test.ts",
            r"
          import {Component} from '@angular/core';
          import {StandaloneCmp} from './lib';

          @Component({
            selector: 'test-cmp',
            template: '<standalone-cmp></standalone-cmp>',
            imports: [StandaloneCmp],
          })
          export class TestCmp {}
        ",
        );
        env.drive_main();

        let js_code = env.get_contents("test.js");
        assert!(
            js_code.contains("dependencies: [StandaloneCmp]"),
            "js:\n{js_code}"
        );
    }

    #[test]
    fn should_consume_standalone_pipes_from_libraries() {
        let env = setup_env();
        env.write(
            "lib.d.ts",
            r#"
          import {ɵɵPipeDeclaration} from '@angular/core';

          export declare class StandalonePipe {
            transform(value: any): any;
            static ɵpipe: ɵɵPipeDeclaration<StandalonePipe, "standalone", true>;
          }
        "#,
        );
        env.write(
            "test.ts",
            r"
          import {Component} from '@angular/core';
          import {StandalonePipe} from './lib';

          @Component({
            selector: 'test-cmp',
            template: '{{value | standalone}}',
            imports: [StandalonePipe],
          })
          export class StandaloneComponent {
            value!: string;
          }
        ",
        );
        env.drive_main();

        let js_code = env.get_contents("test.js");
        assert!(
            js_code.contains("dependencies: [StandalonePipe]"),
            "js:\n{js_code}"
        );
    }

    #[test]
    fn should_compile_imports_using_a_const_tuple_in_external_library() {
        let env = setup_env();
        env.write(
            "node_modules/external/index.d.ts",
            r#"
          import {ɵɵDirectiveDeclaration} from '@angular/core';

          export declare class StandaloneDir {
            static ɵdir: ɵɵDirectiveDeclaration<StandaloneDir, "[dir]", never, {}, {}, never, never, true>;
          }

          export declare const DECLARATIONS: readonly [typeof StandaloneDir];
        "#,
        );
        env.write(
            "test.ts",
            r"
          import {Component, Directive} from '@angular/core';
          import {DECLARATIONS} from 'external';

          @Component({
            selector: 'test-cmp',
            template: '<div dir></div>',
            imports: [DECLARATIONS],
          })
          export class TestCmp {}
        ",
        );
        env.drive_main();

        let js_code = env.get_contents("test.js");
        assert!(
            js_code.contains(r#"import * as i1 from "external";"#),
            "js:\n{js_code}"
        );
        assert!(
            js_code.contains("dependencies: [i1.StandaloneDir]"),
            "js:\n{js_code}"
        );
    }
}

mod optimizations {
    use super::*;

    #[test]
    fn does_emit_standalone_components_in_injector_imports_if_they_contain_providers() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Component, Injectable, NgModule} from '@angular/core';

          @Injectable()
          export class Service {}

          @NgModule({
            providers: [Service],
          })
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
        ",
        );
        env.drive_main();

        let js_code = env.get_contents("test.js");
        assert!(
            js_code.contains("i0.ɵɵdefineInjector({ imports: [StandaloneCmp] });"),
            "js:\n{js_code}"
        );
    }

    #[test]
    fn does_emit_standalone_components_in_injector_imports_if_they_import_a_ng_module_from_dts() {
        let env = setup_env();
        env.write(
            "dep.d.ts",
            r"
            import {ɵɵNgModuleDeclaration} from '@angular/core';

            export declare class DepModule {
              static ɵmod: ɵɵNgModuleDeclaration<DepModule, never, never, never>;
            }
          ",
        );

        env.write(
            "test.ts",
            r"
            import {Component, Injectable, NgModule} from '@angular/core';
            import {DepModule} from './dep';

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
          ",
        );
        env.drive_main();

        let js_code = env.get_contents("test.js");
        assert!(
            js_code.contains("i0.ɵɵdefineInjector({ imports: [StandaloneCmp] });"),
            "js:\n{js_code}"
        );
    }

    #[test]
    fn does_emit_standalone_components_in_injector_imports_if_they_import_a_component_from_dts() {
        let env = setup_env();
        env.write(
            "dep.d.ts",
            r#"
              import {ɵɵComponentDeclaration} from '@angular/core';

              export declare class DepCmp {
                static ɵcmp: ɵɵComponentDeclaration<DepCmp, "dep-cmp", never, {}, {}, never, never, true>
              }
            "#,
        );

        env.write(
            "test.ts",
            r"
              import {Component, Injectable, NgModule} from '@angular/core';
              import {DepCmp} from './dep';

              @Component({
                selector: 'standalone-cmp',
                imports: [DepCmp],
                template: '<dep-cmp/>',
              })
              export class StandaloneCmp {}

              @NgModule({
                imports: [StandaloneCmp],
                exports: [StandaloneCmp],
              })
              export class Module {}
            ",
        );
        env.drive_main();

        let js_code = env.get_contents("test.js");
        assert!(
            js_code.contains("i0.ɵɵdefineInjector({ imports: [StandaloneCmp] });"),
            "js:\n{js_code}"
        );
    }

    #[test]
    fn does_not_emit_standalone_directives_or_pipes_in_injector_imports() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Directive, NgModule, Pipe} from '@angular/core';

          @Directive({selector: '[dir]'})
          export class StandaloneDir {}

          @Pipe({name: 'standalone'})
          export class StandalonePipe {
            transform(value: any): any {}
          }

          @NgModule({
            imports: [StandaloneDir, StandalonePipe],
            exports: [StandaloneDir, StandalonePipe],
          })
          export class Module {}
        ",
        );
        env.drive_main();

        let js_code = env.get_contents("test.js");
        assert!(
            js_code.contains("i0.ɵɵdefineInjector({});"),
            "js:\n{js_code}"
        );
    }

    #[test]
    fn should_exclude_directives_from_ng_module_imports_if_they_expose_no_providers() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
            import {Component, NgModule} from '@angular/core';

            @NgModule({})
            export class DepModule {}

            @Component({
              selector: 'test-cmp',
              imports: [DepModule],
              template: '',
            })
            export class TestCmp {}

            @NgModule({
              imports: [TestCmp],
              exports: [TestCmp],
            })
            export class TestModule {}
          ",
        );

        env.drive_main();
        let js_code = env.get_contents("test.js");
        assert!(
            js_code.contains("i0.ɵɵdefineInjector({});"),
            "js:\n{js_code}"
        );
    }
}

mod strict_standalone_flag {
    use super::*;

    fn setup_strict_env() -> NgtscTestEnvironment {
        let env = NgtscTestEnvironment::setup(TestEnvOptions::with_fake_common());
        env.tsconfig(json!({ "strictTemplates": true, "strictStandalone": true }));
        env
    }

    #[test]
    fn should_not_allow_a_non_standalone_component() {
        let env = setup_strict_env();
        env.write(
            "app.ts",
            r"
        import {Component} from '@angular/core';

        @Component({standalone: false, template: ''})
        export class TestCmp {}
      ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert_eq!(
            diags[0].code,
            ng_error_code(ErrorCode::NonStandaloneNotAllowed)
        );
        assert!(extract_message(&diags[0]).contains("component"));
    }

    #[test]
    fn should_retain_metadata_for_non_standalone_declarations() {
        let env = setup_strict_env();
        env.write(
            "app.ts",
            r"
        import {Component, NgModule, Pipe, PipeTransform} from '@angular/core';

        @Component({selector: 'legacy-cmp', standalone: false, template: ''})
        export class LegacyCmp {}

        @Pipe({name: 'legacy', standalone: false})
        export class LegacyPipe implements PipeTransform {
          transform(value: unknown): unknown { return value; }
        }

        @NgModule({
          declarations: [LegacyCmp, LegacyPipe],
          exports: [LegacyCmp, LegacyPipe],
        })
        export class LegacyModule {}

        @Component({imports: [LegacyModule], template: '<legacy-cmp />{{value | legacy}}'})
        export class TestCmp { value = ''; }
      ",
        );

        let diags = env.drive_diagnostics();
        let codes: Vec<i32> = diags.iter().map(|d| d.code).collect();
        assert_eq!(
            codes,
            vec![
                ng_error_code(ErrorCode::NonStandaloneNotAllowed),
                ng_error_code(ErrorCode::NonStandaloneNotAllowed),
            ]
        );
    }

    #[test]
    fn should_not_allow_a_non_standalone_directive() {
        let env = setup_strict_env();
        env.write(
            "app.ts",
            r"
        import {Directive} from '@angular/core';

        @Directive({standalone: false})
        export class TestDir {}
      ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert_eq!(
            diags[0].code,
            ng_error_code(ErrorCode::NonStandaloneNotAllowed)
        );
        assert!(extract_message(&diags[0]).contains("directive"));
    }

    #[test]
    fn should_allow_a_no_arg_directive() {
        let env = setup_strict_env();
        env.write(
            "app.ts",
            r"
        import {Directive} from '@angular/core';

        @Directive()
        export class TestDir {}
      ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 0, "diags: {diags:#?}");
    }

    #[test]
    fn should_not_allow_a_non_standalone_pipe() {
        let env = setup_strict_env();
        env.write(
            "app.ts",
            r"
        import {Pipe} from '@angular/core';

        @Pipe({name: 'test', standalone: false})
        export class TestPipe {}
      ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert_eq!(
            diags[0].code,
            ng_error_code(ErrorCode::NonStandaloneNotAllowed)
        );
        assert!(extract_message(&diags[0]).contains("pipe"));
    }
}
