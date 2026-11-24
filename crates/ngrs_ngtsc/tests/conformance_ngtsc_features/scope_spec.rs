//! 1:1 Rust port of `_submodules/angular/packages/compiler-cli/test/ngtsc/scope_spec.ts` (18 tests).

use std::collections::HashSet;

use ngrs_ngtsc::diagnostics::{ErrorCode, ng_error_code};
use serde_json::json;
use tsrs_ast::{Node, get_source_file_of_node, is_identifier};
use tsrs_core::P;

use crate::test_env::{
    NgtscTestEnvironment, TestEnvOptions, diagnostic_to_node, extract_message,
    find_containing_class, related_to_identifier_node,
};

fn setup_env() -> NgtscTestEnvironment {
    let env = NgtscTestEnvironment::setup(TestEnvOptions::with_fake_common());
    env.tsconfig(json!({}));
    env
}

fn trimmed_node_text(node: P<Node>) -> String {
    let sf = get_source_file_of_node(node).expect("source file");
    let start = node.pos().source_offset().unwrap() as usize;
    let end = node.end().source_offset().unwrap() as usize;
    sf.text()[start..end].trim().to_owned()
}

mod diagnostics {
    use super::*;

    mod declarations {
        use super::*;

        #[test]
        fn should_detect_when_a_random_class_is_declared() {
            let env = setup_env();
            env.write(
                "test.ts",
                r"
            import {NgModule} from '@angular/core';

            export class RandomClass {}

            @NgModule({
              declarations: [RandomClass],
            })
            export class Module {}
          ",
            );

            let diags = env.drive_diagnostics();
            assert_eq!(diags.len(), 1, "diags: {diags:#?}");
            let node = diagnostic_to_node(&diags[0], is_identifier);
            assert_eq!(node.text(), "RandomClass");
            assert!(
                extract_message(&diags[0]).contains("is not a directive, a component, or a pipe."),
                "actual: {}",
                extract_message(&diags[0])
            );
        }

        #[test]
        fn should_detect_when_a_declaration_lives_outside_the_current_compilation() {
            let env = setup_env();
            env.write(
                "dir.d.ts",
                r"
            import {ɵɵDirectiveDeclaration} from '@angular/core';

            export declare class ExternalDir {
              static ɵdir: ɵɵDirectiveDeclaration<ExternalDir, '[test]', never, never, never, never>;
            }
          ",
            );
            env.write(
                "test.ts",
                r"
            import {NgModule} from '@angular/core';
            import {ExternalDir} from './dir';

            @NgModule({
              declarations: [ExternalDir],
            })
            export class Module {}
          ",
            );
            let diags = env.drive_diagnostics();
            assert_eq!(diags.len(), 1, "diags: {diags:#?}");
            let node = diagnostic_to_node(&diags[0], is_identifier);
            assert_eq!(node.text(), "ExternalDir");
            assert!(
                extract_message(&diags[0]).contains("not a part of the current compilation"),
                "actual: {}",
                extract_message(&diags[0])
            );
        }

        #[test]
        fn should_detect_when_a_declaration_is_shared_between_two_modules() {
            let env = setup_env();
            env.write(
                "test.ts",
                r"
            import {Directive, NgModule} from '@angular/core';

            @Directive({
              selector: '[test]',
              standalone: false,
            })
            export class TestDir {}

            @NgModule({
              declarations: [TestDir]
            })
            export class ModuleA {}

            @NgModule({
              declarations: [TestDir],
            })
            export class ModuleB {}
          ",
            );
            let diags = env.drive_diagnostics();
            assert_eq!(diags.len(), 1, "diags: {diags:#?}");
            let node = find_containing_class(diagnostic_to_node(&diags[0], is_identifier));
            assert_eq!(node.name().unwrap().text(), "TestDir");

            let related_nodes: HashSet<String> = diags[0]
                .related_information
                .iter()
                .map(|related| {
                    find_containing_class(related_to_identifier_node(related))
                        .name()
                        .unwrap()
                        .text()
                        .to_owned()
                })
                .collect();
            assert!(related_nodes.contains("ModuleA"), "related: {related_nodes:?}");
            assert!(related_nodes.contains("ModuleB"), "related: {related_nodes:?}");
            assert_eq!(related_nodes.len(), 2);
        }

        #[test]
        fn should_detect_when_a_declaration_is_repeated_within_the_same_module() {
            let env = setup_env();
            env.write(
                "test.ts",
                r"
            import {Directive, NgModule} from '@angular/core';

            @Directive({
              selector: '[test]',
              standalone: false,
            })
            export class TestDir {}


            @NgModule({
              declarations: [TestDir, TestDir],
            })
            export class Module {}
          ",
            );

            let diags = env.drive_diagnostics();
            assert_eq!(diags.len(), 0, "diags: {diags:#?}");
        }

        #[test]
        fn should_detect_when_a_declaration_is_shared_between_two_modules_and_is_repeated_within_them()
         {
            let env = setup_env();
            env.write(
                "test.ts",
                r"
              import {Directive, NgModule} from '@angular/core';

              @Directive({
                selector: '[test]',
                standalone: false,
              })
              export class TestDir {}

              @NgModule({
                declarations: [TestDir, TestDir]
              })
              export class ModuleA {}

              @NgModule({
                declarations: [TestDir, TestDir],
              })
              export class ModuleB {}
            ",
            );
            let diags = env.drive_diagnostics();
            assert_eq!(diags.len(), 1, "diags: {diags:#?}");
            let node = find_containing_class(diagnostic_to_node(&diags[0], is_identifier));
            assert_eq!(node.name().unwrap().text(), "TestDir");

            let related_nodes: HashSet<String> = diags[0]
                .related_information
                .iter()
                .map(|related| {
                    find_containing_class(related_to_identifier_node(related))
                        .name()
                        .unwrap()
                        .text()
                        .to_owned()
                })
                .collect();
            assert!(related_nodes.contains("ModuleA"), "related: {related_nodes:?}");
            assert!(related_nodes.contains("ModuleB"), "related: {related_nodes:?}");
            assert_eq!(related_nodes.len(), 2);
        }
    }

    mod imports {
        use super::*;

        #[test]
        fn should_emit_imports_in_a_pure_function_call() {
            let env = setup_env();
            env.write(
                "test.ts",
                r"
          import {NgModule} from '@angular/core';

          @NgModule({})
          export class OtherModule {}

          @NgModule({imports: [OtherModule]})
          export class TestModule {}
        ",
            );

            env.drive_main();

            let js_contents = env.get_contents("test.js");
            assert!(
                js_contents.contains("i0.ɵɵdefineNgModule({ type: TestModule });"),
                "js:\n{js_contents}"
            );
            assert!(
                js_contents.contains(
                    r#"function () { (typeof ngJitMode === "undefined" || ngJitMode) && i0.ɵɵsetNgModuleScope(TestModule, { imports: [OtherModule] }); })();"#
                ),
                "js:\n{js_contents}"
            );

            let dts_contents = env.get_contents("test.d.ts");
            assert!(
                dts_contents.contains(
                    "static ɵmod: i0.ɵɵNgModuleDeclaration<TestModule, never, [typeof OtherModule], never>"
                ),
                "dts:\n{dts_contents}"
            );
        }

        #[test]
        fn should_produce_an_error_when_an_invalid_class_is_imported() {
            let env = setup_env();
            env.write(
                "test.ts",
                r"
          import {NgModule} from '@angular/core';

          class NotAModule {}

          @NgModule({imports: [NotAModule]})
          class IsAModule {}
        ",
            );
            let diags = env.drive_diagnostics();
            assert_eq!(diags.len(), 1, "diags: {diags:#?}");
            let error = &diags[0];
            assert_eq!(error.code, ng_error_code(ErrorCode::NgModuleInvalidImport));
            let gp = diagnostic_to_node(error, is_identifier)
                .parent()
                .unwrap()
                .parent()
                .unwrap();
            assert_eq!(trimmed_node_text(gp), "imports: [NotAModule]");
        }

        #[test]
        fn should_produce_an_error_when_a_non_class_is_imported_from_a_dts_dependency() {
            let env = setup_env();
            env.write("dep.d.ts", "export declare let NotAClass: Function;");
            env.write(
                "test.ts",
                r"
          import {NgModule} from '@angular/core';
          import {NotAClass} from './dep';

          // @ts-ignore
          @NgModule({imports: [NotAClass]})
          class IsAModule {}
        ",
            );
            let diags = env.drive_diagnostics();
            assert_eq!(diags.len(), 1, "diags: {diags:#?}");
            let error = &diags[0];
            let message_text = error.flatten_message();
            assert!(
                message_text.contains(
                    "Value at position 0 in the NgModule.imports of IsAModule is not a class"
                ),
                "actual: {message_text}"
            );
            assert!(
                message_text.contains("Value is a reference to 'NotAClass'."),
                "actual: {message_text}"
            );
            assert_eq!(error.code, ng_error_code(ErrorCode::ValueHasWrongType));
            assert_eq!(diagnostic_to_node(error, is_identifier).text(), "NotAClass");
        }

        #[test]
        fn should_resolve_an_imports_entry_that_references_a_constant_resolving_to_a_tuple_of_modules_in_a_dts_dependency()
         {
            let env = setup_env();
            env.write(
                "dep.d.ts",
                r"
            import {ɵɵNgModuleDeclaration, ɵɵComponentDeclaration} from '@angular/core';
            export declare class CompA {
              static ɵcmp: ɵɵComponentDeclaration<CompA, 'comp-a', never, {}, {}, never, never, true, never>;
            }
            export declare class ModuleA {
              static ɵmod: ɵɵNgModuleDeclaration<ModuleA, [typeof CompA], never, [typeof CompA]>;
            }
            export declare const FOO: readonly [typeof ModuleA];
          ",
            );
            env.write(
                "lib.d.ts",
                r"
            import {ɵɵNgModuleDeclaration} from '@angular/core';
            import {FOO} from './dep';
            export declare class LibModule {
              static ɵmod: ɵɵNgModuleDeclaration<LibModule, never, never, typeof FOO>;
            }
          ",
            );
            env.write(
                "test.ts",
                r"
            import {Component, NgModule} from '@angular/core';
            import {LibModule} from './lib';

            @Component({
              selector: 'test-cmp',
              template: '<comp-a></comp-a>',
              standalone: false,
            })
            export class TestCmp {}

            @NgModule({
              declarations: [TestCmp],
              imports: [LibModule],
            })
            export class AppModule {}
          ",
            );

            let diags = env.drive_diagnostics();
            assert_eq!(diags.len(), 0, "diags: {diags:#?}");
        }

        #[test]
        fn should_resolve_return_type_typeof_foo_for_root_entries_from_a_dts_dependency() {
            let env = setup_env();
            env.write(
                "dep.d.ts",
                r"
            import {ɵɵNgModuleDeclaration, ɵɵComponentDeclaration, ModuleWithProviders} from '@angular/core';
            export declare class CompA {
              static ɵcmp: ɵɵComponentDeclaration<CompA, 'comp-a', never, {}, {}, never, never, true, never>;
            }
            export declare class ModuleA {
              static ɵmod: ɵɵNgModuleDeclaration<ModuleA, [typeof CompA], never, [typeof CompA]>;
            }
            export declare class FooModule {
              static forRoot(): ModuleWithProviders<ModuleA>;
            }
          ",
            );
            env.write(
                "lib.d.ts",
                r"
            import {ɵɵNgModuleDeclaration} from '@angular/core';
            import {FooModule} from './dep';
            export declare class LibModule {
              static ɵmod: ɵɵNgModuleDeclaration<LibModule, never, never, [ReturnType<typeof FooModule.forRoot>]>;
            }
          ",
            );
            env.write(
                "test.ts",
                r"
            import {Component, NgModule} from '@angular/core';
            import {LibModule} from './lib';

            @Component({
              selector: 'test-cmp',
              template: '<comp-a></comp-a>',
              standalone: false,
            })
            export class TestCmp {}

            @NgModule({
              declarations: [TestCmp],
              imports: [LibModule],
            })
            export class AppModule {}
          ",
            );

            let diags = env.drive_diagnostics();
            assert_eq!(diags.len(), 0, "diags: {diags:#?}");
        }

        #[test]
        fn should_resolve_return_type_typeof_foo_for_root_when_module_with_providers_wraps_an_import_type()
         {
            let env = setup_env();
            env.write(
                "module_a.d.ts",
                r"
            import {ɵɵNgModuleDeclaration, ɵɵComponentDeclaration} from '@angular/core';
            export declare class CompA {
              static ɵcmp: ɵɵComponentDeclaration<CompA, 'comp-a', never, {}, {}, never, never, true, never>;
            }
            export declare class ModuleA {
              static ɵmod: ɵɵNgModuleDeclaration<ModuleA, [typeof CompA], never, [typeof CompA]>;
            }
          ",
            );
            env.write(
                "dep.d.ts",
                r#"
            import {ModuleWithProviders} from '@angular/core';
            export declare class FooModule {
              static forRoot(): ModuleWithProviders<import("./module_a").ModuleA>;
            }
          "#,
            );
            env.write(
                "lib.d.ts",
                r"
            import {ɵɵNgModuleDeclaration} from '@angular/core';
            import {FooModule} from './dep';
            export declare class LibModule {
              static ɵmod: ɵɵNgModuleDeclaration<LibModule, never, never, [ReturnType<typeof FooModule.forRoot>]>;
            }
          ",
            );
            env.write(
                "test.ts",
                r"
            import {Component, NgModule} from '@angular/core';
            import {LibModule} from './lib';

            @Component({
              selector: 'test-cmp',
              template: '<comp-a></comp-a>',
              standalone: false,
            })
            export class TestCmp {}

            @NgModule({
              declarations: [TestCmp],
              imports: [LibModule],
            })
            export class AppModule {}
          ",
            );

            let diags = env.drive_diagnostics();
            assert_eq!(diags.len(), 0, "diags: {diags:#?}");
        }

        mod return_type_failures {
            use super::*;

            #[test]
            fn should_produce_an_error_when_return_type_references_a_function_returning_an_invalid_type()
             {
                let env = setup_env();
                env.write(
                    "dep.d.ts",
                    r"
              export declare class FooModule {
                static forRoot(): string;
              }
            ",
                );
                env.write(
                    "lib.d.ts",
                    r"
              import {ɵɵNgModuleDeclaration} from '@angular/core';
              import {FooModule} from './dep';
              export declare class LibModule {
                static ɵmod: ɵɵNgModuleDeclaration<LibModule, never, never, [ReturnType<typeof FooModule.forRoot>]>;
              }
            ",
                );
                env.write(
                    "test.ts",
                    r"
              import {Component, NgModule} from '@angular/core';
              import {LibModule} from './lib';

              @Component({
                selector: 'test-cmp',
                template: '...',
                standalone: false,
              })
              export class TestCmp {}

              @NgModule({
                declarations: [TestCmp],
                imports: [LibModule],
              })
              export class AppModule {}
            ",
                );

                let diags = env.drive_diagnostics();
                assert_eq!(diags.len(), 1, "diags: {diags:#?}");
                assert_eq!(diags[0].code, ng_error_code(ErrorCode::NgModuleInvalidImport));
            }

            #[test]
            fn should_produce_an_error_when_return_type_references_a_non_function() {
                let env = setup_env();
                env.write(
                    "dep.d.ts",
                    r"
              export declare const FooModule: string;
            ",
                );
                env.write(
                    "lib.d.ts",
                    r"
              import {ɵɵNgModuleDeclaration} from '@angular/core';
              import {FooModule} from './dep';
              export declare class LibModule {
                static ɵmod: ɵɵNgModuleDeclaration<LibModule, never, never, [ReturnType<typeof FooModule>]>;
              }
            ",
                );
                env.write(
                    "test.ts",
                    r"
              import {Component, NgModule} from '@angular/core';
              import {LibModule} from './lib';

              @Component({
                selector: 'test-cmp',
                template: '...',
                standalone: false,
              })
              export class TestCmp {}

              @NgModule({
                declarations: [TestCmp],
                imports: [LibModule],
              })
              export class AppModule {}
            ",
                );

                let diags = env.drive_diagnostics();
                assert_eq!(diags.len(), 1, "diags: {diags:#?}");
                assert_eq!(diags[0].code, ng_error_code(ErrorCode::NgModuleInvalidImport));
            }
        }
    }

    mod exports {
        use super::*;

        #[test]
        fn should_emit_exports_in_a_pure_function_call() {
            let env = setup_env();
            env.write(
                "test.ts",
                r"
          import {NgModule} from '@angular/core';

          @NgModule({})
          export class OtherModule {}

          @NgModule({exports: [OtherModule]})
          export class TestModule {}
        ",
            );

            env.drive_main();

            let js_contents = env.get_contents("test.js");
            assert!(
                js_contents.contains("i0.ɵɵdefineNgModule({ type: TestModule });"),
                "js:\n{js_contents}"
            );
            assert!(
                js_contents.contains(
                    r#"(function () { (typeof ngJitMode === "undefined" || ngJitMode) && i0.ɵɵsetNgModuleScope(TestModule, { exports: [OtherModule] }); })();"#
                ),
                "js:\n{js_contents}"
            );

            let dts_contents = env.get_contents("test.d.ts");
            assert!(
                dts_contents.contains(
                    "static ɵmod: i0.ɵɵNgModuleDeclaration<TestModule, never, never, [typeof OtherModule]>"
                ),
                "dts:\n{dts_contents}"
            );
        }

        #[test]
        fn should_produce_an_error_when_a_non_ng_module_class_is_exported() {
            let env = setup_env();
            env.write(
                "test.ts",
                r"
          import {NgModule} from '@angular/core';

          class NotAModule {}

          @NgModule({exports: [NotAModule]})
          class IsAModule {}
        ",
            );
            let diags = env.drive_diagnostics();
            assert_eq!(diags.len(), 1, "diags: {diags:#?}");
            let error = &diags[0];
            assert_eq!(error.code, ng_error_code(ErrorCode::NgModuleInvalidExport));
            let gp = diagnostic_to_node(error, is_identifier)
                .parent()
                .unwrap()
                .parent()
                .unwrap();
            assert_eq!(trimmed_node_text(gp), "exports: [NotAModule]");
        }

        #[test]
        fn should_produce_a_transitive_error_when_an_invalid_ng_module_is_exported() {
            let env = setup_env();
            env.write(
                "test.ts",
                r"
          import {NgModule} from '@angular/core';

          export class NotAModule {}

          @NgModule({
            imports: [NotAModule],
          })
          class InvalidModule {}

          @NgModule({exports: [InvalidModule]})
          class IsAModule {}
        ",
            );

            let diags = env.drive_diagnostics();
            let error = diags
                .iter()
                .find(|err| diagnostic_to_node(err, is_identifier).text() == "InvalidModule")
                .expect("Expected to find a diagnostic referencing InvalidModule");
            assert_eq!(error.code, ng_error_code(ErrorCode::NgModuleInvalidExport));
            let gp = diagnostic_to_node(error, is_identifier)
                .parent()
                .unwrap()
                .parent()
                .unwrap();
            assert_eq!(trimmed_node_text(gp), "exports: [InvalidModule]");
        }
    }

    mod re_exports {
        use super::*;

        #[test]
        fn should_produce_an_error_when_a_non_declared_imported_class_is_re_exported() {
            let env = setup_env();
            env.write(
                "test.ts",
                r"
          import {Directive, NgModule} from '@angular/core';

          @Directive({selector: 'test'})
          class Dir {}

          @NgModule({exports: [Dir]})
          class IsAModule {}
        ",
            );
            let diags = env.drive_diagnostics();
            assert_eq!(diags.len(), 1, "diags: {diags:#?}");
            let error = &diags[0];
            assert_eq!(
                error.code,
                ng_error_code(ErrorCode::NgModuleInvalidReexport)
            );
            let gp = diagnostic_to_node(error, is_identifier)
                .parent()
                .unwrap()
                .parent()
                .unwrap();
            assert_eq!(trimmed_node_text(gp), "exports: [Dir]");
        }
    }

    #[test]
    fn should_not_produce_component_template_type_check_errors_if_its_module_is_invalid() {
        let env = setup_env();
        env.tsconfig(json!({ "strictTemplates": true }));

        env.write(
            "invalid-declaration.ts",
            r"
          import {Component, NgModule} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template: '<doesnt-exist></doesnt-exist>',
          })
          export class TestCmp {}

          export class NotACmp {}

          @NgModule({declarations: [TestCmp, NotACmp]})
          export class Module {}
        ",
        );

        env.write(
            "invalid-import.ts",
            r"
          import {Component, NgModule} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template: '<doesnt-exist></doesnt-exist>',
          })
          export class TestCmp {}

          export class NotAModule {}

          @NgModule({
            declarations: [TestCmp],
            imports: [NotAModule],
          })
          export class Module {}
        ",
        );

        env.write(
            "transitive-error-in-import.ts",
            r"
          import {Component, NgModule} from '@angular/core';

          @Component({
            selector: 'test-cmp',
            template: '<doesnt-exist></doesnt-exist>',
          })
          export class TestCmp {}

          export class NotACmp {}

          @NgModule({
            declarations: [NotACmp],
            exports: [NotACmp],
          })
          export class DepModule {}

          @NgModule({
            declarations: [TestCmp],
            imports: [DepModule],
          })
          export class Module {}
        ",
        );

        let diags = env.drive_diagnostics();
        assert!(!diags.is_empty(), "expected module diagnostics");
        for diag in &diags {
            assert!(
                !diag.flatten_message().contains("doesnt-exist"),
                "Template type-checking ran for a component when it shouldn't have: {}",
                diag.flatten_message()
            );
        }
    }
}
