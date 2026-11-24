//! 1:1 Rust port of `_submodules/angular/packages/compiler-cli/test/ngtsc/defer_spec.ts` (Part 2: tests 32–62 of 62).

use ngrs_ngtsc::diagnostics::{ErrorCode, ng_error_code};
use serde_json::json;

use crate::test_env::{NgtscTestEnvironment, TestEnvOptions, clean_newlines, extract_message};

fn setup_env() -> NgtscTestEnvironment {
    let env = NgtscTestEnvironment::setup(TestEnvOptions::with_fake_common());
    env.tsconfig(json!({}));
    env
}

fn contains_any(haystack: &str, patterns: &[&str]) -> bool {
    patterns.iter().any(|p| haystack.contains(p))
}

mod block_specific_deferred_imports_mapping_part2 {
    use super::*;

    fn setup_explicit_env() -> NgtscTestEnvironment {
        let env = NgtscTestEnvironment::setup(TestEnvOptions::with_fake_common());
        env.tsconfig(json!({ "onlyExplicitDeferDependencyImports": true }));
        env
    }

    #[test]
    fn should_remove_the_import_statement_for_explicitly_deferred_imports_even_in_local_compilation_mode()
     {
        let env = setup_explicit_env();
        env.tsconfig(json!({
            "onlyExplicitDeferDependencyImports": true,
            "compilationMode": "local",
        }));
        env.write(
            "my-cmp.ts",
            r"
            import {Component} from '@angular/core';
            @Component({
              selector: 'my-cmp',
              template: 'MyCmp',
              standalone: true
            })
            export class MyCmp {}
          ",
        );
        env.write(
            "test.ts",
            r"
            import {Component} from '@angular/core';
            import {MyCmp} from './my-cmp';
            @Component({
              selector: 'app-root',
              standalone: true,
              // @ts-ignore
              deferredImports: { block1: [MyCmp] },
              template: `
                @defer (name block1) {
                  <my-cmp />
                }
              `
            })
            export class AppRoot {}
          ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            !js_contents.contains(r#"import { MyCmp } from "./my-cmp""#),
            "js:\n{js_contents}"
        );
        assert!(
            !js_contents.contains(r#"import {MyCmp} from "./my-cmp""#),
            "js:\n{js_contents}"
        );
    }

    #[test]
    fn should_report_exactly_one_error_no_duplicates_when_an_import_is_used_in_deferred_imports_but_also_provides_eager_symbols()
     {
        let env = setup_explicit_env();
        env.write(
            "my-cmp.ts",
            r"
            import {Component, Directive} from '@angular/core';
            @Component({
              selector: 'my-cmp',
              template: 'MyCmp',
              standalone: true
            })
            export class MyCmp {}

            @Directive({
              selector: '[my-dir]',
              standalone: true
            })
            export class MyDir {}
          ",
        );

        env.write(
            "test.ts",
            r"
            import {Component} from '@angular/core';
            import {MyCmp, MyDir} from './my-cmp';
            @Component({
              selector: 'app-root',
              standalone: true,
              imports: [MyDir],
              // @ts-ignore
              deferredImports: { block1: [MyCmp] },
              template: `
                <div my-dir></div>
                @defer (name block1) {
                  <my-cmp />
                }
              `
            })
            export class AppRoot {}
          ",
        );

        let diags = env.drive_diagnostics();

        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert!(
            extract_message(&diags[0]).contains(
                "This import contains symbols that are used both inside and outside of the `@Component.deferredImports`"
            ),
            "actual: {}",
            extract_message(&diags[0])
        );
    }

    #[test]
    fn should_handle_block_specific_mapping_in_local_compilation_mode() {
        let env = setup_explicit_env();
        env.tsconfig(json!({
            "onlyExplicitDeferDependencyImports": true,
            "compilationMode": "experimental-local",
        }));

        env.write(
            "deferred-a.ts",
            r"
            import {Component} from '@angular/core';
            @Component({
              selector: 'deferred-cmp-a',
              template: 'DeferredCmpA contents',
            })
            export class DeferredCmpA {}
          ",
        );

        env.write(
            "deferred-b.ts",
            r"
            import {Component} from '@angular/core';
            @Component({
              selector: 'deferred-cmp-b',
              template: 'DeferredCmpB contents',
            })
            export class DeferredCmpB {}
          ",
        );

        env.write(
            "test.ts",
            r"
            import {Component} from '@angular/core';
            import {DeferredCmpA} from './deferred-a';
            import {DeferredCmpB} from './deferred-b';
            @Component({
              // @ts-ignore
              deferredImports: {
                blockA: [DeferredCmpA],
                blockB: [DeferredCmpB],
              },
              template: `
                @defer (name blockA) {
                  <deferred-cmp-a />
                }
                @defer (name blockB) {
                  <deferred-cmp-b />
                }
              `,
            })
            export class AppCmp {}
          ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");
        let cleaned = clean_newlines(&js_contents);

        assert!(
            contains_any(
                &cleaned,
                &[
                    r#"const AppCmp_Defer_1_DepsFn = () => [import("./deferred-a").then((m) => m.DeferredCmpA)];"#,
                    r#"const AppCmp_Defer_1_DepsFn = () => [import("./deferred-a").then(m => m.DeferredCmpA)];"#,
                    r#"const AppCmp_Defer_1_DepsFn = () => [/* @ts-ignore */ import("./deferred-a").then((m) => m.DeferredCmpA)];"#,
                    r#"const AppCmp_Defer_1_DepsFn = () => [/* @ts-ignore */ import("./deferred-a").then(m => m.DeferredCmpA)];"#,
                ]
            ),
            "cleaned:\n{cleaned}"
        );
        assert!(
            contains_any(
                &cleaned,
                &[
                    r#"const AppCmp_Defer_4_DepsFn = () => [import("./deferred-b").then((m) => m.DeferredCmpB)];"#,
                    r#"const AppCmp_Defer_4_DepsFn = () => [import("./deferred-b").then(m => m.DeferredCmpB)];"#,
                    r#"const AppCmp_Defer_4_DepsFn = () => [/* @ts-ignore */ import("./deferred-b").then((m) => m.DeferredCmpB)];"#,
                    r#"const AppCmp_Defer_4_DepsFn = () => [/* @ts-ignore */ import("./deferred-b").then(m => m.DeferredCmpB)];"#,
                ]
            ),
            "cleaned:\n{cleaned}"
        );
    }

    #[test]
    fn should_report_error_when_defer_block_has_no_name_parameter_but_deferred_imports_is_an_object()
     {
        let env = setup_explicit_env();
        env.write(
            "deferred-a.ts",
            r"
            import {Component} from '@angular/core';
            @Component({
              selector: 'deferred-cmp-a',
              template: 'DeferredCmpA contents',
            })
            export class DeferredCmpA {}
          ",
        );

        env.write(
            "test.ts",
            r"
            import {Component} from '@angular/core';
            import {DeferredCmpA} from './deferred-a';
            @Component({
              // @ts-ignore
              deferredImports: {
                blockA: [DeferredCmpA],
              },
              template: `
                @defer {}
              `,
            })
            export class AppCmp {}
          ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert!(
            extract_message(&diags[0]).contains("@defer block must specify a 'name' parameter"),
            "actual: {}",
            extract_message(&diags[0])
        );
    }

    #[test]
    fn should_report_error_when_name_parameter_references_missing_block_in_deferred_imports() {
        let env = setup_explicit_env();
        env.write(
            "deferred-a.ts",
            r"
            import {Component} from '@angular/core';
            @Component({
              selector: 'deferred-cmp-a',
              template: 'DeferredCmpA contents',
            })
            export class DeferredCmpA {}
          ",
        );

        env.write(
            "test.ts",
            r"
            import {Component} from '@angular/core';
            import {DeferredCmpA} from './deferred-a';
            @Component({
              // @ts-ignore
              deferredImports: {
                blockA: [DeferredCmpA],
              },
              template: `
                @defer (name blockB) {}
              `,
            })
            export class AppCmp {}
          ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert!(
            extract_message(&diags[0]).contains(
                "The 'name' parameter references block 'blockB' which is missing from '@Component.deferredImports'"
            ),
            "actual: {}",
            extract_message(&diags[0])
        );
    }

    #[test]
    fn should_report_error_when_name_parameter_is_used_but_component_has_no_deferred_imports_in_standard_compilation()
     {
        let env = setup_explicit_env();
        env.write(
            "deferred-a.ts",
            r"
            import {Component} from '@angular/core';
            @Component({
              selector: 'deferred-cmp-a',
              template: 'DeferredCmpA contents',
            })
            export class DeferredCmpA {}
          ",
        );

        env.write(
            "test.ts",
            r"
            import {Component} from '@angular/core';
            import {DeferredCmpA} from './deferred-a';
            @Component({
              imports: [DeferredCmpA],
              template: `
                @defer (name blockA) {
                  <deferred-cmp-a />
                }
              `,
            })
            export class AppCmp {}
          ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert_eq!(
            diags[0].code,
            ng_error_code(ErrorCode::DeferBlockInvalidNameParameter)
        );
        assert!(
            extract_message(&diags[0]).contains(
                "The 'name' parameter can only be used when '@Component.deferredImports' is defined."
            ),
            "actual: {}",
            extract_message(&diags[0])
        );
    }

    #[test]
    fn should_report_error_when_name_parameter_is_used_but_component_has_no_deferred_imports_in_local_compilation()
     {
        let env = setup_explicit_env();
        env.tsconfig(json!({
            "onlyExplicitDeferDependencyImports": true,
            "compilationMode": "experimental-local",
        }));

        env.write(
            "deferred-a.ts",
            r"
            import {Component} from '@angular/core';
            @Component({
              selector: 'deferred-cmp-a',
              template: 'DeferredCmpA contents',
            })
            export class DeferredCmpA {}
          ",
        );

        env.write(
            "test.ts",
            r"
            import {Component} from '@angular/core';
            import {DeferredCmpA} from './deferred-a';
            @Component({
              imports: [DeferredCmpA],
              template: `
                @defer (name blockA) {
                  <deferred-cmp-a />
                }
              `,
            })
            export class AppCmp {}
          ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert_eq!(
            diags[0].code,
            ng_error_code(ErrorCode::DeferBlockInvalidNameParameter)
        );
        assert!(
            extract_message(&diags[0]).contains(
                "The 'name' parameter can only be used when '@Component.deferredImports' is defined."
            ),
            "actual: {}",
            extract_message(&diags[0])
        );
    }

    #[test]
    fn should_disallow_quoted_block_names_in_deferred_blocks() {
        let env = setup_explicit_env();
        env.write(
            "test.ts",
            r#"
            import {Component} from '@angular/core';
            @Component({
              template: `
                @defer (name 'blockA') {
                  <div>A</div>
                }
                @defer (name "blockB") {
                  <div>B</div>
                }
              `,
            })
            export class AppCmp {}
          "#,
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 2, "diags: {diags:#?}");
        assert!(extract_message(&diags[0]).contains("Block names cannot be quoted in @defer blocks"));
        assert!(extract_message(&diags[1]).contains("Block names cannot be quoted in @defer blocks"));
    }
}

mod set_class_metadata_async {
    use super::*;

    #[test]
    fn should_generate_set_class_metadata_async_for_components_with_defer_blocks() {
        let env = setup_env();
        env.write(
            "cmp-a.ts",
            r"
          import {Component} from '@angular/core';

          @Component({
            selector: 'cmp-a',
            template: 'CmpA!'
          })
          export class CmpA {}
        ",
        );

        env.write(
            "/test.ts",
            r"
          import {Component} from '@angular/core';
          import {CmpA} from './cmp-a';

          @Component({
            selector: 'local-dep',
            template: 'Local dependency',
          })
          export class LocalDep {}

          @Component({
            selector: 'test-cmp',
            imports: [CmpA, LocalDep],
            template: `
              @defer {
                <cmp-a />
                <local-dep />
              }
            `,
          })
          export class TestCmp {}
        ",
        );

        env.drive_main();

        let js_contents = env.get_contents("test.js");
        let cleaned = clean_newlines(&js_contents);

        assert!(
            js_contents.contains("ɵɵdefer(1, 0, TestCmp_Defer_1_DepsFn)"),
            "js:\n{js_contents}"
        );
        assert!(
            cleaned.contains(r#"(() => { (typeof ngDevMode === "undefined" || ngDevMode) && i0.ɵsetClassMetadataAsync(TestCmp, () => ["#)
                && cleaned.contains("=> { i0.ɵsetClassMetadata(TestCmp"),
            "cleaned:\n{cleaned}"
        );
    }

    #[test]
    fn should_not_generate_set_class_metadata_async_for_components_with_defer_blocks_when_dependencies_are_eagerly_referenced_as_well()
     {
        let env = setup_env();
        env.write(
            "cmp-a.ts",
            r"
            import {Component} from '@angular/core';

            @Component({
              selector: 'cmp-a',
              template: 'CmpA!'
            })
            export class CmpA {}
          ",
        );

        env.write(
            "/test.ts",
            r"
            import {Component} from '@angular/core';
            import {CmpA} from './cmp-a';

            @Component({
              selector: 'test-cmp',
              imports: [CmpA],
              template: `
                @defer {
                  <cmp-a />
                }
              `,
            })
            export class TestCmp {
              constructor() {
                console.log(CmpA);
              }
            }
          ",
        );

        env.drive_main();

        let js_contents = env.get_contents("test.js");
        assert!(js_contents.contains("() => [CmpA]"), "js:\n{js_contents}");
        assert!(
            !js_contents.contains("setClassMetadataAsync"),
            "js:\n{js_contents}"
        );
        assert!(
            js_contents.contains("setClassMetadata"),
            "js:\n{js_contents}"
        );
    }
}

#[test]
fn should_generate_set_class_metadata_async_for_default_imports() {
    let env = setup_env();
    env.write(
        "cmp-a.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          selector: 'cmp-a',
          template: 'CmpA!'
        })
        export default class CmpA {}
      ",
    );

    env.write(
        "/test.ts",
        r"
        import {Component} from '@angular/core';
        import CmpA from './cmp-a';

        @Component({
          selector: 'local-dep',
          template: 'Local dependency',
        })
        export class LocalDep {}

        @Component({
          selector: 'test-cmp',
          imports: [CmpA, LocalDep],
          template: `
            @defer {
              <cmp-a />
              <local-dep />
            }
          `,
        })
        export class TestCmp {}
      ",
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    let cleaned = clean_newlines(&js_contents);

    assert!(
        js_contents.contains("ɵɵdefer(1, 0, TestCmp_Defer_1_DepsFn)"),
        "js:\n{js_contents}"
    );
    assert!(
        contains_any(
            &cleaned,
            &[
                r#"(() => { (typeof ngDevMode === "undefined" || ngDevMode) && i0.ɵsetClassMetadataAsync(TestCmp, () => [import("./cmp-a").then((m) => m.default)], (CmpA) => { i0.ɵsetClassMetadata(TestCmp"#,
                r#"(() => { (typeof ngDevMode === "undefined" || ngDevMode) && i0.ɵsetClassMetadataAsync(TestCmp, () => [import("./cmp-a").then(m => m.default)], CmpA => { i0.ɵsetClassMetadata(TestCmp"#,
                r#"(() => { (typeof ngDevMode === "undefined" || ngDevMode) && i0.ɵsetClassMetadataAsync(TestCmp, () => [/* @ts-ignore */ import("./cmp-a").then((m) => m.default)], (CmpA) => { i0.ɵsetClassMetadata(TestCmp"#,
                r#"(() => { (typeof ngDevMode === "undefined" || ngDevMode) && i0.ɵsetClassMetadataAsync(TestCmp, () => [/* @ts-ignore */ import("./cmp-a").then(m => m.default)], CmpA => { i0.ɵsetClassMetadata(TestCmp"#,
            ]
        ),
        "cleaned:\n{cleaned}"
    );
}

mod trigger_validation {
    use super::*;

    #[test]
    fn should_report_if_reference_based_trigger_has_no_reference_and_there_is_no_placeholder_block_but_a_hydrate_trigger_exists()
     {
        let env = setup_env();
        env.write(
            "/test.ts",
            r"
          import {Component} from '@angular/core';

          @Component({template: '@defer (on viewport; hydrate on immediate) {hello}'})
          export class TestCmp {}
        ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert_eq!(
            extract_message(&diags[0]),
            "Trigger with no target can only be placed on an @defer that has a @placeholder block"
        );
    }

    #[test]
    fn should_report_if_reference_based_trigger_has_no_reference_and_there_is_no_placeholder_block_but_a_hydrate_trigger_exists_and_it_is_also_viewport()
     {
        let env = setup_env();
        env.write(
            "/test.ts",
            r"
          import {Component} from '@angular/core';

          @Component({template: '@defer (on viewport; hydrate on viewport) {hello}'})
          export class TestCmp {}
        ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert_eq!(
            extract_message(&diags[0]),
            "Trigger with no target can only be placed on an @defer that has a @placeholder block"
        );
    }

    #[test]
    fn should_report_if_reference_based_trigger_has_no_reference_and_the_placeholder_is_empty() {
        let env = setup_env();
        env.write(
            "/test.ts",
            r"
          import {Component} from '@angular/core';

          @Component({template: '@defer (on viewport) {hello} @placeholder {}'})
          export class TestCmp {}
        ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert_eq!(
            extract_message(&diags[0]),
            "Trigger with no target can only be placed on an @defer that has a @placeholder block with exactly one root element node"
        );
    }

    #[test]
    fn should_report_if_reference_based_trigger_has_no_reference_and_the_placeholder_with_text_at_the_root()
     {
        let env = setup_env();
        env.write(
            "/test.ts",
            r"
          import {Component} from '@angular/core';

          @Component({template: '@defer (on viewport) {hello} @placeholder {placeholder}'})
          export class TestCmp {}
        ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert_eq!(
            extract_message(&diags[0]),
            "Trigger with no target can only be placed on an @defer that has a @placeholder block with exactly one root element node"
        );
    }

    #[test]
    fn should_report_if_reference_based_trigger_has_no_reference_and_there_is_no_placeholder_block() {
        let env = setup_env();
        env.write(
            "/test.ts",
            r"
          import {Component} from '@angular/core';

          @Component({template: '@defer (on viewport) {hello}'})
          export class TestCmp {}
        ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert_eq!(
            extract_message(&diags[0]),
            "Trigger with no target can only be placed on an @defer that has a @placeholder block"
        );
    }

    #[test]
    fn should_report_if_reference_based_trigger_has_no_reference_and_the_placeholder_has_multiple_root_elements()
     {
        let env = setup_env();
        env.write(
            "/test.ts",
            r"
          import {Component} from '@angular/core';

          @Component({template: '@defer (on viewport) {hello} @placeholder {<div></div><span></span>}'})
          export class TestCmp {}
        ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert_eq!(
            extract_message(&diags[0]),
            "Trigger with no target can only be placed on an @defer that has a @placeholder block with exactly one root element node"
        );
    }

    #[test]
    fn should_report_if_reference_based_trigger_has_no_reference_and_the_placeholder_has_one_root_element_and_some_text()
     {
        let env = setup_env();
        env.write(
            "/test.ts",
            r"
          import {Component} from '@angular/core';

          @Component({template: '@defer (on viewport) {hello} @placeholder {<div></div> hi}'})
          export class TestCmp {}
        ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert_eq!(
            extract_message(&diags[0]),
            "Trigger with no target can only be placed on an @defer that has a @placeholder block with exactly one root element node"
        );
    }

    #[test]
    fn should_count_whitespace_as_a_root_node_when_preserve_whitespaces_is_enabled() {
        let env = setup_env();
        env.write(
            "/test.ts",
            r"
          import {Component} from '@angular/core';

          @Component({
            preserveWhitespaces: true,
            template: '@defer (on viewport) {hello} @placeholder {<div></div>  }'
          })
          export class TestCmp {}
        ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert_eq!(
            extract_message(&diags[0]),
            "Trigger with no target can only be placed on an @defer that has a @placeholder block with exactly one root element node"
        );
    }
}

mod block_specific_deferred_imports_type_checking {
    use super::*;

    #[test]
    fn should_pass_type_checking_when_a_deferred_component_is_used_in_its_declared_block() {
        let env = setup_env();
        env.write(
            "cmp-a.ts",
            r"
          import { Component } from '@angular/core';
          @Component({ selector: 'cmp-a', template: 'CmpA!' })
          export class CmpA {}
        ",
        );

        env.write(
            "/test.ts",
            r"
          import { Component } from '@angular/core';
          import { CmpA } from './cmp-a';

          @Component({
            selector: 'test-cmp',
            // @ts-ignore
            deferredImports: {
              blockA: [CmpA],
            },
            template: `
              @defer (name blockA) {
                <cmp-a />
              }
            `,
          })
          export class TestCmp {}
        ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 0, "diags: {diags:#?}");
    }

    #[test]
    fn should_report_an_error_when_a_deferred_component_is_used_in_a_defer_block_that_does_not_include_it()
     {
        let env = setup_env();
        env.write(
            "cmps.ts",
            r"
          import { Component } from '@angular/core';
          @Component({ selector: 'cmp-a', template: 'CmpA!' })
          export class CmpA {}

          @Component({ selector: 'cmp-b', template: 'CmpB!' })
          export class CmpB {}
        ",
        );

        env.write(
            "/test.ts",
            r"
          import { Component } from '@angular/core';
          import { CmpA, CmpB } from './cmps';

          @Component({
            selector: 'test-cmp',
            // @ts-ignore
            deferredImports: {
              blockA: [CmpA],
              blockB: [CmpB],
            },
            template: `
              @defer (name blockA) {
                <cmp-b />
              }
            `,
          })
          export class TestCmp {}
        ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert!(
            extract_message(&diags[0]).contains(
                "Component 'CmpB' (used as element 'cmp-b') was imported via `@Component.deferredImports` under block 'blockB', but is used in a `@defer` block configured for 'blockA'"
            ),
            "actual: {}",
            extract_message(&diags[0])
        );
    }

    #[test]
    fn should_allow_nested_defer_blocks_to_inherit_dependencies_from_parent_defer_blocks() {
        let env = setup_env();
        env.write(
            "cmps.ts",
            r"
          import { Component } from '@angular/core';
          @Component({ selector: 'outer-cmp', template: 'Outer!' })
          export class OuterCmp {}

          @Component({ selector: 'inner-cmp', template: 'Inner!' })
          export class InnerCmp {}
        ",
        );

        env.write(
            "/test.ts",
            r"
          import { Component } from '@angular/core';
          import { OuterCmp, InnerCmp } from './cmps';

          @Component({
            selector: 'test-cmp',
            // @ts-ignore
            deferredImports: {
              outerBlock: [OuterCmp],
              innerBlock: [InnerCmp],
            },
            template: `
              @defer (name outerBlock) {
                <outer-cmp />
                @defer (name innerBlock) {
                  <outer-cmp />
                  <inner-cmp />
                }
              }
            `,
          })
          export class TestCmp {}
        ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 0, "diags: {diags:#?}");
    }

    #[test]
    fn should_report_an_error_in_nested_defer_block_when_using_a_component_from_an_unassociated_block()
     {
        let env = setup_env();
        env.write(
            "cmps.ts",
            r"
          import { Component } from '@angular/core';
          @Component({ selector: 'outer-cmp', template: 'Outer!' })
          export class OuterCmp {}

          @Component({ selector: 'inner-cmp', template: 'Inner!' })
          export class InnerCmp {}

          @Component({ selector: 'other-cmp', template: 'Other!' })
          export class OtherCmp {}
        ",
        );

        env.write(
            "/test.ts",
            r"
          import { Component } from '@angular/core';
          import { OuterCmp, InnerCmp, OtherCmp } from './cmps';

          @Component({
            selector: 'test-cmp',
            // @ts-ignore
            deferredImports: {
              outerBlock: [OuterCmp],
              innerBlock: [InnerCmp],
              otherBlock: [OtherCmp],
            },
            template: `
              @defer (name outerBlock) {
                @defer (name innerBlock) {
                  <other-cmp />
                }
              }
            `,
          })
          export class TestCmp {}
        ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert!(
            extract_message(&diags[0]).contains(
                "Component 'OtherCmp' (used as element 'other-cmp') was imported via `@Component.deferredImports` under block 'otherBlock', but is used in a `@defer` block configured for 'innerBlock'"
            ),
            "actual: {}",
            extract_message(&diags[0])
        );
    }

    #[test]
    fn should_report_an_error_when_a_deferred_pipe_is_used_in_a_defer_block_that_does_not_include_it()
     {
        let env = setup_env();
        env.write(
            "pipe-b.ts",
            r"
          import { Pipe, PipeTransform } from '@angular/core';
          @Pipe({ name: 'pipeb' })
          export class PipeB implements PipeTransform {
            transform(val: string) { return val; }
          }
        ",
        );

        env.write(
            "cmp-a.ts",
            r"
          import { Component } from '@angular/core';
          @Component({ selector: 'cmp-a', template: 'CmpA!' })
          export class CmpA {}
        ",
        );

        env.write(
            "/test.ts",
            r"
          import { Component } from '@angular/core';
          import { CmpA } from './cmp-a';
          import { PipeB } from './pipe-b';

          @Component({
            selector: 'test-cmp',
            // @ts-ignore
            deferredImports: {
              blockA: [CmpA],
              blockB: [PipeB],
            },
            template: `
              @defer (name blockA) {
                <cmp-a />
                {{ 'hello' | pipeb }}
              }
            `,
          })
          export class TestCmp {}
        ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert!(
            extract_message(&diags[0]).contains(
                "Pipe 'pipeb' was imported via `@Component.deferredImports` under block 'blockB', but is used in a `@defer` block configured for 'blockA'"
            ),
            "actual: {}",
            extract_message(&diags[0])
        );
    }

    #[test]
    fn should_pass_type_checking_when_multiple_defer_blocks_use_distinct_pipes() {
        let env = setup_env();
        env.write(
            "pipes.ts",
            r"
          import { Pipe, PipeTransform } from '@angular/core';
          @Pipe({ name: 'pipea' })
          export class PipeA implements PipeTransform {
            transform(val: string) { return val; }
          }
          @Pipe({ name: 'pipeb' })
          export class PipeB implements PipeTransform {
            transform(val: string) { return val; }
          }
        ",
        );

        env.write(
            "/test.ts",
            r"
          import { Component } from '@angular/core';
          import { PipeA, PipeB } from './pipes';

          @Component({
            selector: 'test-cmp',
            // @ts-ignore
            deferredImports: {
              blockA: [PipeA],
              blockB: [PipeB],
            },
            template: `
              @defer (name blockA) {
                {{ 'hello' | pipea }}
              }
              @defer (name blockB) {
                {{ 'world' | pipeb }}
              }
            `,
          })
          export class TestCmp {}
        ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 0, "diags: {diags:#?}");
    }

    #[test]
    fn should_report_an_error_when_a_pipe_declared_in_a_keyed_block_is_used_in_an_unnamed_defer_block()
     {
        let env = setup_env();
        env.write(
            "pipe-a.ts",
            r"
          import { Pipe, PipeTransform } from '@angular/core';
          @Pipe({ name: 'pipea' })
          export class PipeA implements PipeTransform {
            transform(val: string) { return val; }
          }
        ",
        );

        env.write(
            "/test.ts",
            r"
          import { Component } from '@angular/core';
          import { PipeA } from './pipe-a';

          @Component({
            selector: 'test-cmp',
            // @ts-ignore
            deferredImports: {
              blockA: [PipeA],
            },
            template: `
              @defer {
                {{ 'hello' | pipea }}
              }
            `,
          })
          export class TestCmp {}
        ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert!(
            extract_message(&diags[0]).contains("@defer block must specify a 'name' parameter"),
            "actual: {}",
            extract_message(&diags[0])
        );
    }

    #[test]
    fn should_report_an_error_when_a_structural_directive_from_deferred_imports_is_used_in_an_unassociated_defer_block()
     {
        let env = setup_env();
        env.write(
            "dirs.ts",
            r"
          import { Directive, TemplateRef, ViewContainerRef } from '@angular/core';
          @Directive({ selector: '[dirA]' })
          export class DirA {
            constructor(tr: TemplateRef<any>, vcr: ViewContainerRef) {}
          }
          @Directive({ selector: '[dirB]' })
          export class DirB {
            constructor(tr: TemplateRef<any>, vcr: ViewContainerRef) {}
          }
        ",
        );

        env.write(
            "/test.ts",
            r"
          import { Component } from '@angular/core';
          import { DirA, DirB } from './dirs';

          @Component({
            selector: 'test-cmp',
            // @ts-ignore
            deferredImports: {
              blockA: [DirA],
              blockB: [DirB],
            },
            template: `
              @defer (name blockA) {
                <div *dirB></div>
              }
            `,
          })
          export class TestCmp {}
        ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert!(
            extract_message(&diags[0]).contains(
                "Directive 'DirB' (used on element 'div') was imported via `@Component.deferredImports` under block 'blockB', but is used in a `@defer` block configured for 'blockA'"
            ),
            "actual: {}",
            extract_message(&diags[0])
        );
    }

    #[test]
    fn should_pass_type_checking_when_a_structural_directive_from_deferred_imports_is_used_in_its_declared_defer_block()
     {
        let env = setup_env();
        env.write(
            "dir-a.ts",
            r"
          import { Directive, TemplateRef, ViewContainerRef } from '@angular/core';
          @Directive({ selector: '[dirA]' })
          export class DirA {
            constructor(tr: TemplateRef<any>, vcr: ViewContainerRef) {}
          }
        ",
        );

        env.write(
            "/test.ts",
            r"
          import { Component } from '@angular/core';
          import { DirA } from './dir-a';

          @Component({
            selector: 'test-cmp',
            // @ts-ignore
            deferredImports: {
              blockA: [DirA],
            },
            template: `
              @defer (name blockA) {
                <div *dirA></div>
              }
            `,
          })
          export class TestCmp {}
        ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 0, "diags: {diags:#?}");
    }

    #[test]
    fn should_report_separate_diagnostics_for_multiple_deferred_directives_on_the_same_element() {
        let env = setup_env();
        env.write(
            "dirs.ts",
            r"
          import { Directive } from '@angular/core';
          @Directive({ selector: '[dirA]' })
          export class DirA {}
          @Directive({ selector: '[dirB]' })
          export class DirB {}
        ",
        );

        env.write(
            "/test.ts",
            r"
          import { Component } from '@angular/core';
          import { DirA, DirB } from './dirs';

          @Component({
            selector: 'test-cmp',
            // @ts-ignore
            deferredImports: {
              blockA: [DirA],
              blockB: [DirB],
              blockC: [],
            },
            template: `
              @defer (name blockC) {
                <div dirA dirB></div>
              }
            `,
          })
          export class TestCmp {}
        ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 2, "diags: {diags:#?}");
        assert!(
            extract_message(&diags[0]).contains(
                "Directive 'DirA' (used on element 'div') was imported via `@Component.deferredImports` under block 'blockA', but is used in a `@defer` block configured for 'blockC'"
            ),
            "actual: {}",
            extract_message(&diags[0])
        );
        assert!(
            extract_message(&diags[1]).contains(
                "Directive 'DirB' (used on element 'div') was imported via `@Component.deferredImports` under block 'blockB', but is used in a `@defer` block configured for 'blockC'"
            ),
            "actual: {}",
            extract_message(&diags[1])
        );
    }

    #[test]
    fn should_allow_the_same_dependency_across_multiple_defer_blocks_without_duplicate_symbol_diagnostics()
     {
        let env = setup_env();
        env.write(
            "dirs.ts",
            r"
          import { Directive } from '@angular/core';
          @Directive({ selector: '[dirA]' })
          export class DirA {}
        ",
        );

        env.write(
            "/test.ts",
            r"
          import { Component } from '@angular/core';
          import { DirA } from './dirs';

          @Component({
            selector: 'test-cmp',
            // @ts-ignore
            deferredImports: {
              blockA: [DirA],
              blockB: [DirA],
            },
            template: `
              @defer (name blockA) {
                <div dirA></div>
              }
              @defer (name blockB) {
                <div dirA></div>
              }
            `,
          })
          export class TestCmp {}
        ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 0, "diags: {diags:#?}");
    }

    #[test]
    fn should_not_duplicate_explicitly_deferred_dependencies_in_generated_set_class_metadata_async()
    {
        let env = setup_env();
        env.write(
            "dirs.ts",
            r"
          import { Directive } from '@angular/core';
          @Directive({ selector: '[dirA]' })
          export class DirA {}
        ",
        );

        env.write(
            "/test.ts",
            r"
          import { Component } from '@angular/core';
          import { DirA } from './dirs';

          @Component({
            selector: 'test-cmp',
            // @ts-ignore
            deferredImports: {
              blockA: [DirA],
              blockB: [DirA],
            },
            template: `
              @defer (name blockA) {
                <div dirA></div>
              }
              @defer (name blockB) {
                <div dirA></div>
              }
            `,
          })
          export class TestCmp {}
        ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");
        let cleaned = clean_newlines(&js_contents);

        assert!(!js_contents.contains("DirA, DirA"), "js:\n{js_contents}");
        assert!(
            contains_any(
                &cleaned,
                &[
                    r#"i0.ɵsetClassMetadataAsync(TestCmp, () => [import("./dirs").then((m) => m.DirA)], (DirA) => { i0.ɵsetClassMetadata(TestCmp"#,
                    r#"i0.ɵsetClassMetadataAsync(TestCmp, () => [import("./dirs").then(m => m.DirA)], DirA => { i0.ɵsetClassMetadata(TestCmp"#,
                    r#"i0.ɵsetClassMetadataAsync(TestCmp, () => [/* @ts-ignore */ import("./dirs").then((m) => m.DirA)], (DirA) => { i0.ɵsetClassMetadata(TestCmp"#,
                    r#"i0.ɵsetClassMetadataAsync(TestCmp, () => [/* @ts-ignore */ import("./dirs").then(m => m.DirA)], DirA => { i0.ɵsetClassMetadata(TestCmp"#,
                ]
            ),
            "cleaned:\n{cleaned}"
        );
    }
}
