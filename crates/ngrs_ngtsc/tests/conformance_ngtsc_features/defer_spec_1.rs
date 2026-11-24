//! 1:1 Rust port of `_submodules/angular/packages/compiler-cli/test/ngtsc/defer_spec.ts` (Part 1: tests 1–31 of 62).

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

#[test]
fn should_handle_deferred_blocks() {
    let env = setup_env();
    env.write(
        "cmp-a.ts",
        r"
        import { Component } from '@angular/core';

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
        import { Component } from '@angular/core';
        import { CmpA } from './cmp-a';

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
                r#"() => [import("./cmp-a").then((m) => m.CmpA), LocalDep]"#,
                r#"() => [import("./cmp-a").then(m => m.CmpA), LocalDep]"#,
                r#"() => [/* @ts-ignore */ import("./cmp-a").then((m) => m.CmpA), LocalDep]"#,
                r#"() => [/* @ts-ignore */ import("./cmp-a").then(m => m.CmpA), LocalDep]"#,
            ]
        ),
        "cleaned:\n{cleaned}"
    );
    assert!(
        !js_contents.contains("import { CmpA }"),
        "js:\n{js_contents}"
    );
}

#[test]
fn should_include_timer_scheduler_function_when_after_or_minimum_parameters_are_used() {
    let env = setup_env();
    env.write(
        "cmp-a.ts",
        r"
          import { Component } from '@angular/core';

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
          import { Component } from '@angular/core';
          import { CmpA } from './cmp-a';

          @Component({
            selector: 'test-cmp',
            imports: [CmpA],
            template: `
              @defer {
                <cmp-a />
              } @loading (after 500ms; minimum 300ms) {
                Loading...
              }
            `,
          })
          export class TestCmp {}
        ",
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(
        js_contents.contains(
            "ɵɵdefer(2, 0, TestCmp_Defer_2_DepsFn, 1, null, null, 0, null, i0.ɵɵdeferEnableTimerScheduling)"
        ),
        "js:\n{js_contents}"
    );
}

#[test]
fn should_include_incremental_hydration_runtime_activator_when_defer_uses_hydrate_triggers() {
    let env = setup_env();
    env.write(
        "cmp-a.ts",
        r"
          import { Component } from '@angular/core';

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
          import { Component } from '@angular/core';
          import { CmpA } from './cmp-a';

          @Component({
            selector: 'test-cmp',
            imports: [CmpA],
            template: `
              @defer (hydrate on idle) {
                <cmp-a />
              }
            `,
          })
          export class TestCmp {}
        ",
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(
        js_contents.contains("i0.ɵɵenableIncrementalHydrationRuntime"),
        "js:\n{js_contents}"
    );
    assert!(
        js_contents.contains("i0.ɵɵdeferHydrateOnIdle()"),
        "js:\n{js_contents}"
    );
}

#[test]
fn should_not_include_incremental_hydration_runtime_activator_when_defer_has_no_hydrate_triggers() {
    let env = setup_env();
    env.write(
        "cmp-a.ts",
        r"
          import { Component } from '@angular/core';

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
          import { Component } from '@angular/core';
          import { CmpA } from './cmp-a';

          @Component({
            selector: 'test-cmp',
            imports: [CmpA],
            template: `
              @defer (on idle) {
                <cmp-a />
              }
            `,
          })
          export class TestCmp {}
        ",
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(
        !js_contents.contains("ɵɵenableIncrementalHydrationRuntime"),
        "js:\n{js_contents}"
    );
}

mod imports {
    use super::*;

    #[test]
    fn should_retain_regular_imports_when_symbol_is_eagerly_referenced() {
        let env = setup_env();
        env.write(
            "cmp-a.ts",
            r"
          import { Component } from '@angular/core';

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
          import { Component } from '@angular/core';
          import { CmpA } from './cmp-a';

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
        assert!(
            js_contents.contains("ɵɵdefer(1, 0, TestCmp_Defer_1_DepsFn)"),
            "js:\n{js_contents}"
        );
        assert!(js_contents.contains("() => [CmpA]"), "js:\n{js_contents}");
        assert!(
            js_contents.contains("import { CmpA }"),
            "js:\n{js_contents}"
        );
    }

    #[test]
    fn should_retain_regular_imports_when_one_of_the_symbols_is_eagerly_referenced() {
        let env = setup_env();
        env.write(
            "cmp-a.ts",
            r"
          import { Component } from '@angular/core';

          @Component({
            selector: 'cmp-a',
            template: 'CmpA!'
          })
          export class CmpA {}

          @Component({
            selector: 'cmp-b',
            template: 'CmpB!'
          })
          export class CmpB {}
        ",
        );

        env.write(
            "/test.ts",
            r"
          import { Component } from '@angular/core';
          import { CmpA, CmpB } from './cmp-a';

          @Component({
            selector: 'test-cmp',
            imports: [CmpA, CmpB],
            template: `
              @defer {
                <cmp-a />
                <cmp-b />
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
        assert!(
            js_contents.contains("ɵɵdefer(1, 0, TestCmp_Defer_1_DepsFn)"),
            "js:\n{js_contents}"
        );
        assert!(
            js_contents.contains("() => [CmpA, CmpB]"),
            "js:\n{js_contents}"
        );
        assert!(
            js_contents.contains("import { CmpA, CmpB }"),
            "js:\n{js_contents}"
        );
    }

    #[test]
    fn should_drop_regular_imports_when_none_of_the_symbols_are_eagerly_referenced() {
        let env = setup_env();
        env.write(
            "cmp-a.ts",
            r"
          import { Component } from '@angular/core';

          @Component({
            selector: 'cmp-a',
            template: 'CmpA!'
          })
          export class CmpA {}

          @Component({
            selector: 'cmp-b',
            template: 'CmpB!'
          })
          export class CmpB {}
        ",
        );

        env.write(
            "/test.ts",
            r"
          import { Component } from '@angular/core';
          import { CmpA, CmpB } from './cmp-a';

          @Component({
            selector: 'test-cmp',
            imports: [CmpA, CmpB],
            template: `
              @defer {
                <cmp-a />
                <cmp-b />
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
                    r#"() => [import("./cmp-a").then((m) => m.CmpA), import("./cmp-a").then((m) => m.CmpB)]"#,
                    r#"() => [import("./cmp-a").then(m => m.CmpA), import("./cmp-a").then(m => m.CmpB)]"#,
                    r#"() => [/* @ts-ignore */ import("./cmp-a").then((m) => m.CmpA), /* @ts-ignore */ import("./cmp-a").then((m) => m.CmpB)]"#,
                    r#"() => [/* @ts-ignore */ import("./cmp-a").then(m => m.CmpA), /* @ts-ignore */ import("./cmp-a").then(m => m.CmpB)]"#,
                ]
            ),
            "cleaned:\n{cleaned}"
        );
        assert!(
            !js_contents.contains("import { CmpA, CmpB }"),
            "js:\n{js_contents}"
        );
    }

    #[test]
    fn should_lazy_load_dependency_referenced_with_a_forward_ref() {
        let env = setup_env();
        env.write(
            "cmp-a.ts",
            r"
          import { Component } from '@angular/core';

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
          import { Component, forwardRef } from '@angular/core';
          import { CmpA } from './cmp-a';

          @Component({
            selector: 'test-cmp',
            imports: [forwardRef(() => CmpA)],
            template: `
              @defer {
                <cmp-a />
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
                    r#"() => [import("./cmp-a").then((m) => m.CmpA)]"#,
                    r#"() => [import("./cmp-a").then(m => m.CmpA)]"#,
                    r#"() => [/* @ts-ignore */ import("./cmp-a").then((m) => m.CmpA)]"#,
                    r#"() => [/* @ts-ignore */ import("./cmp-a").then(m => m.CmpA)]"#,
                ]
            ),
            "cleaned:\n{cleaned}"
        );
        assert!(
            !js_contents.contains("import { CmpA }"),
            "js:\n{js_contents}"
        );
    }

    #[test]
    fn should_drop_imports_when_one_is_deferrable_and_the_rest_are_type_only_imports() {
        let env = setup_env();
        env.write(
            "cmp-a.ts",
            r"
          import { Component } from '@angular/core';

          export class Foo {}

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
          import { Component } from '@angular/core';
          import { CmpA, type Foo } from './cmp-a';

          export const foo: Foo = {};

          @Component({
            selector: 'test-cmp',
            imports: [CmpA],
            template: `
              @defer {
                <cmp-a />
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
                    r#"() => [import("./cmp-a").then((m) => m.CmpA)]"#,
                    r#"() => [import("./cmp-a").then(m => m.CmpA)]"#,
                    r#"() => [/* @ts-ignore */ import("./cmp-a").then((m) => m.CmpA)]"#,
                    r#"() => [/* @ts-ignore */ import("./cmp-a").then(m => m.CmpA)]"#,
                ]
            ),
            "cleaned:\n{cleaned}"
        );
        assert!(
            !js_contents.contains("import { CmpA }"),
            "js:\n{js_contents}"
        );
    }

    #[test]
    fn should_drop_multiple_imports_to_the_same_file_when_one_is_deferrable_and_the_other_has_a_single_type_only_element()
     {
        let env = setup_env();
        env.write(
            "cmp-a.ts",
            r"
            import { Component } from '@angular/core';

            export class Foo {}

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
            import { Component } from '@angular/core';
            import { CmpA } from './cmp-a';
            import { type Foo } from './cmp-a';

            export const foo: Foo = {};

            @Component({
              selector: 'test-cmp',
              imports: [CmpA],
              template: `
                @defer {
                  <cmp-a />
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
                    r#"() => [import("./cmp-a").then((m) => m.CmpA)]"#,
                    r#"() => [import("./cmp-a").then(m => m.CmpA)]"#,
                    r#"() => [/* @ts-ignore */ import("./cmp-a").then((m) => m.CmpA)]"#,
                    r#"() => [/* @ts-ignore */ import("./cmp-a").then(m => m.CmpA)]"#,
                ]
            ),
            "cleaned:\n{cleaned}"
        );
        assert!(
            !js_contents.contains("import { CmpA }"),
            "js:\n{js_contents}"
        );
    }

    #[test]
    fn should_drop_multiple_imports_to_the_same_file_when_one_is_deferrable_and_the_other_is_type_only_at_the_declaration_level()
     {
        let env = setup_env();
        env.write(
            "cmp-a.ts",
            r"
            import { Component } from '@angular/core';

            export class Foo {}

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
            import { Component } from '@angular/core';
            import { CmpA } from './cmp-a';
            import type { Foo, CmpA as CmpAlias } from './cmp-a';

            export const foo: Foo|CmpAlias = {};

            @Component({
              selector: 'test-cmp',
              imports: [CmpA],
              template: `
                @defer {
                  <cmp-a />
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
                    r#"() => [import("./cmp-a").then((m) => m.CmpA)]"#,
                    r#"() => [import("./cmp-a").then(m => m.CmpA)]"#,
                    r#"() => [/* @ts-ignore */ import("./cmp-a").then((m) => m.CmpA)]"#,
                    r#"() => [/* @ts-ignore */ import("./cmp-a").then(m => m.CmpA)]"#,
                ]
            ),
            "cleaned:\n{cleaned}"
        );
        assert!(
            !js_contents.contains("import { CmpA }"),
            "js:\n{js_contents}"
        );
    }

    #[test]
    fn should_drop_multiple_imports_to_the_same_file_when_one_is_deferrable_and_the_other_is_a_type_only_import_of_all_symbols()
     {
        let env = setup_env();
        env.write(
            "cmp-a.ts",
            r"
            import { Component } from '@angular/core';

            export class Foo {}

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
            import { Component } from '@angular/core';
            import { CmpA } from './cmp-a';
            import type * as allCmpA from './cmp-a';

            export const foo: allCmpA.Foo|allCmpA.CmpA = {};

            @Component({
              selector: 'test-cmp',
              imports: [CmpA],
              template: `
                @defer {
                  <cmp-a />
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
                    r#"() => [import("./cmp-a").then((m) => m.CmpA)]"#,
                    r#"() => [import("./cmp-a").then(m => m.CmpA)]"#,
                    r#"() => [/* @ts-ignore */ import("./cmp-a").then((m) => m.CmpA)]"#,
                    r#"() => [/* @ts-ignore */ import("./cmp-a").then(m => m.CmpA)]"#,
                ]
            ),
            "cleaned:\n{cleaned}"
        );
        assert!(
            !js_contents.contains("import { CmpA }"),
            "js:\n{js_contents}"
        );
    }

    #[test]
    fn should_drop_multiple_imports_of_deferrable_symbols_from_the_same_file() {
        let env = setup_env();
        env.write(
            "cmps.ts",
            r"
          import { Component } from '@angular/core';

          @Component({
            selector: 'cmp-a',
            template: 'CmpA!'
          })
          export class CmpA {}

          @Component({
            selector: 'cmp-b',
            template: 'CmpB!'
          })
          export class CmpB {}
        ",
        );

        env.write(
            "/test.ts",
            r"
          import { Component } from '@angular/core';
          import { CmpA } from './cmps';
          import { CmpB } from './cmps';

          @Component({
            selector: 'test-cmp',
            imports: [CmpA, CmpB],
            template: `
              @defer {
                <cmp-a />
                <cmp-b />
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
                    r#"() => [import("./cmps").then((m) => m.CmpA), import("./cmps").then((m) => m.CmpB)]"#,
                    r#"() => [import("./cmps").then(m => m.CmpA), import("./cmps").then(m => m.CmpB)]"#,
                    r#"() => [/* @ts-ignore */ import("./cmps").then((m) => m.CmpA), /* @ts-ignore */ import("./cmps").then((m) => m.CmpB)]"#,
                    r#"() => [/* @ts-ignore */ import("./cmps").then(m => m.CmpA), /* @ts-ignore */ import("./cmps").then(m => m.CmpB)]"#,
                ]
            ),
            "cleaned:\n{cleaned}"
        );
        assert!(
            !js_contents.contains("import { CmpA }"),
            "js:\n{js_contents}"
        );
        assert!(
            !js_contents.contains("import { CmpB }"),
            "js:\n{js_contents}"
        );
    }

    #[test]
    fn should_handle_deferred_dependencies_imported_through_a_default_import() {
        let env = setup_env();
        env.write(
            "cmp-a.ts",
            r"
          import { Component } from '@angular/core';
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
          import { Component } from '@angular/core';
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
                    r#"const TestCmp_Defer_1_DepsFn = () => [import("./cmp-a").then((m) => m.default), LocalDep];"#,
                    r#"const TestCmp_Defer_1_DepsFn = () => [import("./cmp-a").then(m => m.default), LocalDep];"#,
                    r#"const TestCmp_Defer_1_DepsFn = () => [/* @ts-ignore */ import("./cmp-a").then((m) => m.default), LocalDep];"#,
                    r#"const TestCmp_Defer_1_DepsFn = () => [/* @ts-ignore */ import("./cmp-a").then(m => m.default), LocalDep];"#,
                ]
            ),
            "cleaned:\n{cleaned}"
        );
        assert!(
            contains_any(
                &cleaned,
                &[
                    r#"i0.ɵsetClassMetadataAsync(TestCmp, () => [import("./cmp-a").then((m) => m.default)]"#,
                    r#"i0.ɵsetClassMetadataAsync(TestCmp, () => [import("./cmp-a").then(m => m.default)]"#,
                    r#"i0.ɵsetClassMetadataAsync(TestCmp, () => [/* @ts-ignore */ import("./cmp-a").then((m) => m.default)]"#,
                    r#"i0.ɵsetClassMetadataAsync(TestCmp, () => [/* @ts-ignore */ import("./cmp-a").then(m => m.default)]"#,
                ]
            ),
            "cleaned:\n{cleaned}"
        );
        assert!(!js_contents.contains("import CmpA"), "js:\n{js_contents}");
    }

    #[test]
    fn should_defer_symbol_that_is_used_only_in_types() {
        let env = setup_env();
        env.write(
            "cmp.ts",
            r"
          import { Component } from '@angular/core';

          @Component({
            selector: 'cmp',
            template: 'Cmp!'
          })
          export class Cmp {}
        ",
        );

        env.write(
            "/test.ts",
            r"
          import { Component, viewChild } from '@angular/core';
          import { Cmp } from './cmp';

          const topLevelConst: Cmp = null!;

          @Component({
            imports: [Cmp],
            template: `
              @defer {
                <cmp #ref/>
              }
            `,
          })
          export class TestCmp {
            query = viewChild<Cmp>('ref');
            asType: Cmp;
            inlineType: {foo: Cmp};
            unionType: string | Cmp | number;
            constructor(param: Cmp) {}
            inMethod(param: Cmp): Cmp {
              let localVar: Cmp | null = null;
              return localVar!;
            }
          }

          function inFunction(param: Cmp): Cmp {
            return null!;
          }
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
                    r#"() => [import("./cmp").then((m) => m.Cmp)]"#,
                    r#"() => [import("./cmp").then(m => m.Cmp)]"#,
                    r#"() => [/* @ts-ignore */ import("./cmp").then((m) => m.Cmp)]"#,
                    r#"() => [/* @ts-ignore */ import("./cmp").then(m => m.Cmp)]"#,
                ]
            ),
            "cleaned:\n{cleaned}"
        );
        assert!(!js_contents.contains("import { Cmp }"), "js:\n{js_contents}");
    }

    #[test]
    fn should_retain_symbols_used_in_types_and_eagerly() {
        let env = setup_env();
        env.write(
            "cmp.ts",
            r"
          import { Component } from '@angular/core';

          @Component({
            selector: 'cmp',
            template: 'Cmp!'
          })
          export class Cmp {}
        ",
        );

        env.write(
            "/test.ts",
            r"
          import { Component, viewChild } from '@angular/core';
          import { Cmp } from './cmp';

          @Component({
            imports: [Cmp],
            template: `
              @defer {
                <cmp #ref/>
              }
            `,
          })
          export class TestCmp {
            query = viewChild<Cmp>('ref');
            otherQuery = viewChild(Cmp);
          }
        ",
        );

        env.drive_main();

        let js_contents = env.get_contents("test.js");
        assert!(
            js_contents.contains("ɵɵdefer(1, 0, TestCmp_Defer_1_DepsFn)"),
            "js:\n{js_contents}"
        );
        assert!(js_contents.contains("() => [Cmp]"), "js:\n{js_contents}");
        assert!(
            js_contents.contains("import { Cmp }"),
            "js:\n{js_contents}"
        );
    }
}

#[test]
fn should_detect_pipe_used_in_the_when_trigger_as_an_eager_dependency() {
    let env = setup_env();
    env.write(
        "test-pipe.ts",
        r"
        import { Pipe } from '@angular/core';

        @Pipe({name: 'test'})
        export class TestPipe {
          transform(arg: unknown) {
            return 1;
          }
        }
      ",
    );

    env.write(
        "/test.ts",
        r"
        import { Component } from '@angular/core';
        import { TestPipe } from './test-pipe';

        @Component({
          selector: 'test-cmp',
          imports: [TestPipe],
          template: '@defer (when 1 | test) { hello }',
        })
        export class TestCmp {
        }
      ",
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(
        js_contents.contains("dependencies: [TestPipe]"),
        "js:\n{js_contents}"
    );
}

#[test]
fn should_detect_pipe_used_in_the_prefetch_when_trigger_as_an_eager_dependency() {
    let env = setup_env();
    env.write(
        "test-pipe.ts",
        r"
        import { Pipe } from '@angular/core';

        @Pipe({name: 'test'})
        export class TestPipe {
          transform(arg: unknown) {
            return 1;
          }
        }
      ",
    );

    env.write(
        "/test.ts",
        r"
        import { Component } from '@angular/core';
        import { TestPipe } from './test-pipe';

        @Component({
          selector: 'test-cmp',
          imports: [TestPipe],
          template: '@defer (when 1 | test) { hello }',
        })
        export class TestCmp {
        }
      ",
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(
        js_contents.contains("dependencies: [TestPipe]"),
        "js:\n{js_contents}"
    );
}

#[test]
fn should_detect_pipe_used_both_in_a_trigger_and_the_deferred_content_as_eager() {
    let env = setup_env();
    env.write(
        "test-pipe.ts",
        r"
        import { Pipe } from '@angular/core';

        @Pipe({name: 'test'})
        export class TestPipe {
          transform(arg: unknown) {
            return 1;
          }
        }
      ",
    );

    env.write(
        "/test.ts",
        r"
        import { Component } from '@angular/core';
        import { TestPipe } from './test-pipe';

        @Component({
          selector: 'test-cmp',
          imports: [TestPipe],
          template: '@defer (when 1 | test) { {{1 | test}} }',
        })
        export class TestCmp {
        }
      ",
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    assert!(
        js_contents.contains("dependencies: [TestPipe]"),
        "js:\n{js_contents}"
    );
}

mod component_deferred_imports {
    use super::*;

    fn setup_explicit_env() -> NgtscTestEnvironment {
        let env = NgtscTestEnvironment::setup(TestEnvOptions::with_fake_common());
        env.tsconfig(json!({ "onlyExplicitDeferDependencyImports": true }));
        env
    }

    #[test]
    fn should_handle_component_deferred_imports_field() {
        let env = setup_explicit_env();
        env.write(
            "deferred-a.ts",
            r"
          import {Component} from '@angular/core';
          @Component({
            selector: 'deferred-cmp-a',
            template: 'DeferredCmpA contents',
          })
          export class DeferredCmpA {
          }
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
          export class DeferredCmpB {
          }
        ",
        );

        env.write(
            "pipe-a.ts",
            r"
          import {Pipe} from '@angular/core';
          @Pipe({
            name: 'pipea',
          })
          export class PipeA {
            transform(arg: unknown) {}
          }
        ",
        );

        env.write(
            "test.ts",
            r"
          import {Component} from '@angular/core';
          import {DeferredCmpA} from './deferred-a';
          import {DeferredCmpB} from './deferred-b';
          import {PipeA} from './pipe-a';
          @Component({
            // @ts-ignore
            deferredImports: { block1: [DeferredCmpA, PipeA], block2: [DeferredCmpB] },
            template: `
              @for (item of items; track item) {
                @if (true) {
                  @defer (name block1) {
                    {{ 'Hi!' | pipea }}
                    <deferred-cmp-a />
                  }
                  @defer (name block2) {
                    <deferred-cmp-b />
                  }
                }
              }
            `,
          })
          export class AppCmp {
             items = [1,2,3];
          }
        ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");
        let cleaned = clean_newlines(&js_contents);

        assert!(
            contains_any(
                &cleaned,
                &[
                    r#"const AppCmp_For_1_Conditional_0_Defer_1_DepsFn = () => [import("./deferred-a").then((m) => m.DeferredCmpA), import("./pipe-a").then((m) => m.PipeA)];"#,
                    r#"const AppCmp_For_1_Conditional_0_Defer_1_DepsFn = () => [import("./deferred-a").then(m => m.DeferredCmpA), import("./pipe-a").then(m => m.PipeA)];"#,
                    r#"const AppCmp_For_1_Conditional_0_Defer_1_DepsFn = () => [/* @ts-ignore */ import("./deferred-a").then((m) => m.DeferredCmpA), /* @ts-ignore */ import("./pipe-a").then((m) => m.PipeA)];"#,
                    r#"const AppCmp_For_1_Conditional_0_Defer_1_DepsFn = () => [/* @ts-ignore */ import("./deferred-a").then(m => m.DeferredCmpA), /* @ts-ignore */ import("./pipe-a").then(m => m.PipeA)];"#,
                ]
            ),
            "cleaned:\n{cleaned}"
        );
        assert!(
            contains_any(
                &cleaned,
                &[
                    r#"const AppCmp_For_1_Conditional_0_Defer_4_DepsFn = () => [import("./deferred-b").then((m) => m.DeferredCmpB)];"#,
                    r#"const AppCmp_For_1_Conditional_0_Defer_4_DepsFn = () => [import("./deferred-b").then(m => m.DeferredCmpB)];"#,
                    r#"const AppCmp_For_1_Conditional_0_Defer_4_DepsFn = () => [/* @ts-ignore */ import("./deferred-b").then((m) => m.DeferredCmpB)];"#,
                    r#"const AppCmp_For_1_Conditional_0_Defer_4_DepsFn = () => [/* @ts-ignore */ import("./deferred-b").then(m => m.DeferredCmpB)];"#,
                ]
            ),
            "cleaned:\n{cleaned}"
        );

        assert!(!js_contents.contains("./deferred-a'") && !js_contents.contains(r#"from "./deferred-a""#), "js:\n{js_contents}");
        assert!(!js_contents.contains("./deferred-b'") && !js_contents.contains(r#"from "./deferred-b""#), "js:\n{js_contents}");
        assert!(!js_contents.contains("./pipe-a'") && !js_contents.contains(r#"from "./pipe-a""#), "js:\n{js_contents}");

        assert!(
            js_contents.contains("ɵɵdefer(1, 0, AppCmp_For_1_Conditional_0_Defer_1_DepsFn);"),
            "js:\n{js_contents}"
        );
        assert!(
            js_contents.contains("ɵɵdefer(4, 3, AppCmp_For_1_Conditional_0_Defer_4_DepsFn);"),
            "js:\n{js_contents}"
        );

        assert!(
            cleaned.contains(", (DeferredCmpA, PipeA, DeferredCmpB) => {"),
            "cleaned:\n{cleaned}"
        );
    }

    #[test]
    fn should_handle_defer_blocks_that_rely_on_deps_from_deferred_imports_and_imports() {
        let env = setup_explicit_env();
        env.write(
            "eager-a.ts",
            r"
            import {Component} from '@angular/core';

            @Component({
              selector: 'eager-cmp-a',
              template: 'EagerCmpA contents',
            })
            export class EagerCmpA {
            }
          ",
        );

        env.write(
            "deferred-a.ts",
            r"
            import {Component} from '@angular/core';

            @Component({
              selector: 'deferred-cmp-a',
              template: 'DeferredCmpA contents',
            })
            export class DeferredCmpA {
            }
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
            export class DeferredCmpB {
            }
          ",
        );

        env.write(
            "test.ts",
            r"
            import {Component} from '@angular/core';
            import {DeferredCmpA} from './deferred-a';
            import {DeferredCmpB} from './deferred-b';
            import {EagerCmpA} from './eager-a';

            @Component({
              imports: [EagerCmpA],
              // @ts-ignore
              deferredImports: { block1: [DeferredCmpA], block2: [DeferredCmpB] },
              template: `
                @defer (name block1) {
                  <eager-cmp-a />
                  <deferred-cmp-a />
                }
                @defer (name block2) {
                  <eager-cmp-a />
                  <deferred-cmp-b />
                }
              `,
            })
            export class AppCmp {
            }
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

        assert!(!js_contents.contains(r#"from "./deferred-a""#) && !js_contents.contains("from './deferred-a'"));
        assert!(!js_contents.contains(r#"from "./deferred-b""#) && !js_contents.contains("from './deferred-b'"));
        assert!(js_contents.contains(r#"from "./eager-a";"#) || js_contents.contains("from './eager-a';"));

        assert!(js_contents.contains("ɵɵdefer(1, 0, AppCmp_Defer_1_DepsFn);"));
        assert!(js_contents.contains("ɵɵdefer(4, 3, AppCmp_Defer_4_DepsFn);"));

        assert!(
            cleaned.contains(", (DeferredCmpA, DeferredCmpB) => {"),
            "cleaned:\n{cleaned}"
        );
    }

    mod error_handling {
        use super::*;

        #[test]
        fn should_produce_an_error_when_unsupported_type_injectable_is_used_in_deferred_imports() {
            let env = setup_explicit_env();
            env.write(
                "test.ts",
                r"
              import {Component, Injectable} from '@angular/core';
              @Injectable()
              class MyInjectable {}
              @Component({
                // @ts-ignore
                deferredImports: { block1: [MyInjectable] },
                template: '',
              })
              export class AppCmp {
              }
            ",
            );

            let diags = env.drive_diagnostics();
            assert_eq!(diags.len(), 1, "diags: {diags:#?}");
            assert_eq!(
                diags[0].code,
                ng_error_code(ErrorCode::ComponentUnknownDeferredImport)
            );
        }

        #[test]
        fn should_produce_an_error_when_unsupported_type_ng_module_is_used_in_deferred_imports() {
            let env = setup_explicit_env();
            env.write(
                "test.ts",
                r"
              import {Component, NgModule} from '@angular/core';
              @NgModule()
              class MyModule {}
              @Component({
                // @ts-ignore
                deferredImports: { block1: [MyModule] },
                template: '',
              })
              export class AppCmp {
              }
            ",
            );

            let diags = env.drive_diagnostics();
            assert_eq!(diags.len(), 1, "diags: {diags:#?}");
            assert_eq!(
                diags[0].code,
                ng_error_code(ErrorCode::ComponentUnknownDeferredImport)
            );
        }

        #[test]
        fn should_produce_an_error_when_components_from_deferred_imports_are_used_outside_of_defer_blocks()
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
              export class DeferredCmpA {
              }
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
              export class DeferredCmpB {
              }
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
                deferredImports: { block1: [DeferredCmpA, DeferredCmpB] },
                template: `
                  <deferred-cmp-a />
                  @defer (name block1) {
                    <deferred-cmp-b />
                  }
                `,
              })
              export class AppCmp {
              }
            ",
            );

            let diags = env.drive_diagnostics();
            assert_eq!(diags.len(), 1, "diags: {diags:#?}");
            assert_eq!(
                diags[0].code,
                ng_error_code(ErrorCode::DeferredDirectiveUsedEagerly)
            );
            assert!(
                extract_message(&diags[0]).contains(
                    "Component 'DeferredCmpA' (used as element 'deferred-cmp-a') was imported via `@Component.deferredImports`, but was used outside of a `@defer` block in a template"
                ),
                "actual: {}",
                extract_message(&diags[0])
            );
        }

        #[test]
        fn should_produce_an_error_the_same_component_is_referenced_in_both_deferred_imports_and_imports()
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
              export class DeferredCmpA {
              }
            ",
            );

            env.write(
                "test.ts",
                r"
              import {Component} from '@angular/core';
              import {DeferredCmpA} from './deferred-a';

              @Component({
                // @ts-ignore
                deferredImports: { block1: [DeferredCmpA] },
                imports: [DeferredCmpA],
                template: `
                  @defer (name block1) {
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
                ng_error_code(ErrorCode::DeferredDependencyImportedEagerly)
            );
        }

        #[test]
        fn should_produce_an_error_when_pipes_from_deferred_imports_are_used_outside_of_defer_blocks()
         {
            let env = setup_explicit_env();
            env.write(
                "deferred-pipe-a.ts",
                r"
              import {Pipe} from '@angular/core';
              @Pipe({name: 'deferredPipeA'})
              export class DeferredPipeA {
                transform(arg: unknown) {}
              }
            ",
            );

            env.write(
                "deferred-pipe-b.ts",
                r"
              import {Pipe} from '@angular/core';
              @Pipe({name: 'deferredPipeB'})
              export class DeferredPipeB {
                transform(arg: unknown) {}
              }
            ",
            );

            env.write(
                "test.ts",
                r"
              import {Component} from '@angular/core';
              import {DeferredPipeA} from './deferred-pipe-a';
              import {DeferredPipeB} from './deferred-pipe-b';
              @Component({
                // @ts-ignore
                deferredImports: { block1: [DeferredPipeA, DeferredPipeB] },
                template: `
                  {{ 'Eager' | deferredPipeA }}
                  @defer (name block1) {
                    {{ 'Deferred' | deferredPipeB }}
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
                ng_error_code(ErrorCode::DeferredPipeUsedEagerly)
            );
        }

        #[test]
        fn should_not_produce_an_error_when_a_deferred_block_is_wrapped_in_a_conditional() {
            let env = setup_explicit_env();
            env.write(
                "deferred-a.ts",
                r"
            import {Component} from '@angular/core';
            @Component({
              selector: 'deferred-cmp-a',
              template: 'DeferredCmpA contents',
            })
            export class DeferredCmpA {
            }
          ",
            );

            env.write(
                "test.ts",
                r"
            import {Component} from '@angular/core';
            import {DeferredCmpA} from './deferred-a';
            @Component({
              // @ts-ignore
              deferredImports: { block1: [DeferredCmpA] },
              template: `
                @if (true) {
                  @if (true) {
                  @if (true) {
                    @defer (name block1) {
                      <deferred-cmp-a />
                    }
                  }
                  }
                }
              `,
            })
            export class AppCmp {
            condition = true;
            }
          ",
            );

            let diags = env.drive_diagnostics();
            assert!(diags.is_empty(), "diags: {diags:#?}");
        }

        #[test]
        fn should_not_produce_an_error_when_a_dependency_is_wrapped_in_a_condition_inside_of_a_deferred_block()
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
              export class DeferredCmpA {
              }
            ",
            );

            env.write(
                "test.ts",
                r"
              import {Component} from '@angular/core';
              import {DeferredCmpA} from './deferred-a';
              @Component({
                // @ts-ignore
                deferredImports: { block1: [DeferredCmpA] },
                template: `
                  @defer (name block1) {
                    @if (true) {
                      @if (true) {
                        @if (true) {
                          <deferred-cmp-a />
                        }
                      }
                    }
                  }
                `,
              })
              export class AppCmp {
              condition = true;
              }
            ",
            );

            let diags = env.drive_diagnostics();
            assert!(diags.is_empty(), "diags: {diags:#?}");
        }
    }

    mod block_specific_deferred_imports_mapping_part1 {
        use super::*;

        #[test]
        fn should_handle_block_specific_mapping_in_standard_compilation() {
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
        fn should_correctly_include_eager_dependencies_that_are_only_used_inside_a_defer_block_when_they_overlap_with_deferred_imports_empty_block()
         {
            let env = setup_explicit_env();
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
              imports: [MyCmp],
              // @ts-ignore
              deferredImports: { block1: [] },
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
                js_contents.contains("dependencies: [MyCmp]"),
                "js:\n{js_contents}"
            );
        }

        #[test]
        fn should_not_eager_load_components_that_are_in_the_deferred_imports_object() {
            let env = setup_explicit_env();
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
            let cleaned = clean_newlines(&js_contents);

            assert!(
                !js_contents.contains("dependencies: [MyCmp]"),
                "js:\n{js_contents}"
            );
            assert!(
                contains_any(
                    &cleaned,
                    &[
                        r#"import("./my-cmp").then((m) => m.MyCmp)"#,
                        r#"import("./my-cmp").then(m => m.MyCmp)"#,
                    ]
                ),
                "cleaned:\n{cleaned}"
            );
        }
    }
}
