//! 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/debug_transform_spec.ts`
//! — Part 1 of 3 (`signal`, `computed`, `model`, `input` — 53 `it(...)` cases, lines 60–1233).

use serde_json::json;

use crate::test_env::{
    NgtscTestEnvironment, TestEnvOptions, clean_newlines, loose_match, minify_with_ng_dev_mode,
};

fn setup() -> NgtscTestEnvironment {
    let env = NgtscTestEnvironment::setup(TestEnvOptions::with_fake_common());
    env.tsconfig_with_ts_options(json!({}), json!({"target": "es2018"}));
    env
}

mod signal_tests {
    use super::*;

    #[test]
    fn should_not_insert_debug_info_into_signal_function_if_not_imported_from_angular_core() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            declare function signal(value: any): any;
            const testSignal = signal('Hello World');
          ",
        );
        env.drive_main();
        let js_contents = env.get_contents("test.js");
        assert!(!js_contents.contains("debugName"), "{js_contents}");
    }

    #[test]
    fn should_insert_debug_info_into_signal_function_if_imported_from_angular_core() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {signal} from '@angular/core';
            const testSignal = signal('Hello World');
          ",
        );
        env.drive_main();
        let js_contents = clean_newlines(&env.get_contents("test.js"));
        assert!(
            loose_match(
                &js_contents,
                "signal('Hello World', /* @ts-ignore */ ...(ngDevMode ? [{ debugName: \"testSignal\" }] : /* istanbul ignore next */ []))"
            ) || loose_match(
                &js_contents,
                "signal(\"Hello World\", /* @ts-ignore */ ...(ngDevMode ? [{ debugName: \"testSignal\" }] : /* istanbul ignore next */ []))"
            ),
            "{js_contents}"
        );
    }

    mod variable_declaration_case {
        use super::*;

        #[test]
        fn should_tree_shake_away_debug_info_if_in_prod_mode() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal} from '@angular/core';
              const testSignal = signal('Hello World');
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
            assert!(!built.contains("debugName"), "{built}");
            assert!(loose_match(&built, "signal( \"Hello World\" )"), "{built}");
        }

        #[test]
        fn should_not_tree_shake_away_debug_info_if_in_dev_mode() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal} from '@angular/core';
              const testSignal = signal('Hello World');
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
            assert!(
                loose_match(&built, "signal( \"Hello World\", { debugName: \"testSignal\" } )"),
                "{built}"
            );
        }

        #[test]
        fn should_insert_debug_info_into_signal_function_that_already_has_custom_options() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal} from '@angular/core';
              const testSignal = signal('Hello World', { equal: () => true });
            ",
            );
            env.drive_main();
            let js_contents = clean_newlines(&env.get_contents("test.js"));
            assert!(
                js_contents.contains(
                    "signal('Hello World', { ...(ngDevMode ? { debugName: \"testSignal\" } : /* istanbul ignore next */ {}), equal: () => true })"
                ) || js_contents.contains(
                    "signal(\"Hello World\", { ...(ngDevMode ? { debugName: \"testSignal\" } : /* istanbul ignore next */ {}), equal: () => true })"
                ),
                "{js_contents}"
            );
        }

        #[test]
        fn should_tree_shake_away_debug_info_if_in_prod_mode_for_signal_function_that_has_custom_options()
        {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal} from '@angular/core';
              declare function equal(): boolean;
              const testSignal = signal('Hello World', { equal });
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
            assert!(
                clean_newlines(&built).contains("signal(\"Hello World\", { equal })"),
                "{built}"
            );
            assert!(!built.contains("ngDevMode"), "{built}");
            assert!(!built.contains("debugName"), "{built}");
        }
    }

    mod property_declaration_case {
        use super::*;

        #[test]
        fn should_insert_debug_info_into_signal_function() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, Component} from '@angular/core';

              @Component({
                  template: ''
              }) class MyComponent
              {
                  testSignal = signal('Hello World');
              }
            ",
            );
            env.drive_main();
            let js_contents = clean_newlines(&env.get_contents("test.js"));
            assert!(
                loose_match(
                    &js_contents,
                    "signal('Hello World', /* @ts-ignore */ ...(ngDevMode ? [{ debugName: \"testSignal\" }] : /* istanbul ignore next */ []))"
                ) || loose_match(
                    &js_contents,
                    "signal(\"Hello World\", /* @ts-ignore */ ...(ngDevMode ? [{ debugName: \"testSignal\" }] : /* istanbul ignore next */ []))"
                ),
                "{js_contents}"
            );
        }

        #[test]
        fn should_tree_shake_away_debug_info_if_in_prod_mode() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, Component} from '@angular/core';

              @Component({
                  template: ''
              }) class MyComponent
              {
                  testSignal = signal('Hello World');
              }
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
            assert!(!built.contains("debugName"), "{built}");
            assert!(loose_match(&built, "signal( \"Hello World\" )"), "{built}");
        }

        #[test]
        fn should_not_tree_shake_away_debug_info_if_in_dev_mode() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, Component} from '@angular/core';

              @Component({
                  template: ''
              }) class MyComponent
              {
                  testSignal = signal('Hello World');
              }
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
            assert!(
                loose_match(&built, "signal( \"Hello World\", { debugName: \"testSignal\" } )"),
                "{built}"
            );
        }

        #[test]
        fn should_insert_debug_info_into_signal_function_that_already_has_custom_options() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, Component} from '@angular/core';

              @Component({
                  template: ''
              }) class MyComponent
              {
                  testSignal = signal('Hello World', { equal: () => true });
              }
            ",
            );
            env.drive_main();
            let js_contents = clean_newlines(&env.get_contents("test.js"));
            assert!(
                js_contents.contains(
                    "signal('Hello World', { ...(ngDevMode ? { debugName: \"testSignal\" } : /* istanbul ignore next */ {}), equal: () => true })"
                ) || js_contents.contains(
                    "signal(\"Hello World\", { ...(ngDevMode ? { debugName: \"testSignal\" } : /* istanbul ignore next */ {}), equal: () => true })"
                ),
                "{js_contents}"
            );
        }

        #[test]
        fn should_tree_shake_away_debug_info_if_in_prod_mode_for_signal_function_that_has_custom_options()
        {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, Component} from '@angular/core';

              declare function equal(): boolean;

              @Component({
                  template: ''
              }) class MyComponent
              {
                  testSignal = signal('Hello World', { equal });
              }
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
            assert!(
                clean_newlines(&built).contains("signal(\"Hello World\", { equal })"),
                "{built}"
            );
            assert!(!built.contains("ngDevMode"), "{built}");
            assert!(!built.contains("debugName"), "{built}");
        }
    }

    mod property_assignment_case {
        use super::*;

        #[test]
        fn should_insert_debug_info_into_signal_function() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, Component, WritableSignal} from '@angular/core';

              @Component({
                  template: ''
              }) class MyComponent
              {
                  testSignal: WritableSignal<string>;
                  constructor() {
                      this.testSignal = signal('Hello World');
                  }
              }
            ",
            );
            env.drive_main();
            let js_contents = clean_newlines(&env.get_contents("test.js"));
            assert!(
                loose_match(
                    &js_contents,
                    "signal('Hello World', /* @ts-ignore */ ...(ngDevMode ? [{ debugName: \"testSignal\" }] : /* istanbul ignore next */ []))"
                ) || loose_match(
                    &js_contents,
                    "signal(\"Hello World\", /* @ts-ignore */ ...(ngDevMode ? [{ debugName: \"testSignal\" }] : /* istanbul ignore next */ []))"
                ),
                "{js_contents}"
            );
        }

        #[test]
        fn should_tree_shake_away_debug_info_if_in_prod_mode() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, Component, WritableSignal} from '@angular/core';

              @Component({
                  template: ''
              }) class MyComponent
              {
                  testSignal: WritableSignal<string>;
                  constructor() {
                      this.testSignal = signal('Hello World');
                  }
              }
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
            assert!(!built.contains("debugName"), "{built}");
            assert!(loose_match(&built, "signal( \"Hello World\" )"), "{built}");
        }

        #[test]
        fn should_not_tree_shake_away_debug_info_if_in_dev_mode() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, Component, WritableSignal} from '@angular/core';

              @Component({
                  template: ''
              }) class MyComponent
              {
                  testSignal: WritableSignal<string>;
                  constructor() {
                      this.testSignal = signal('Hello World');
                  }
              }
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
            assert!(
                loose_match(&built, "signal( \"Hello World\", { debugName: \"testSignal\" } )"),
                "{built}"
            );
        }

        #[test]
        fn should_insert_debug_info_into_signal_function_that_already_has_custom_options() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, Component, WritableSignal} from '@angular/core';

              @Component({
                  template: ''
              }) class MyComponent
              {
                  testSignal: WritableSignal<string>;
                  constructor() {
                      this.testSignal = signal('Hello World', { equal: () => true });
                  }
              }
            ",
            );
            env.drive_main();
            let js_contents = clean_newlines(&env.get_contents("test.js"));
            assert!(
                js_contents.contains(
                    "signal('Hello World', { ...(ngDevMode ? { debugName: \"testSignal\" } : /* istanbul ignore next */ {}), equal: () => true })"
                ) || js_contents.contains(
                    "signal(\"Hello World\", { ...(ngDevMode ? { debugName: \"testSignal\" } : /* istanbul ignore next */ {}), equal: () => true })"
                ),
                "{js_contents}"
            );
        }

        #[test]
        fn should_tree_shake_away_debug_info_if_in_prod_mode_for_signal_function_that_has_custom_options()
        {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, Component, WritableSignal} from '@angular/core';

              declare function equal(): boolean;

              @Component({
                  template: ''
              }) class MyComponent
              {
                  testSignal: WritableSignal<string>;
                  constructor() {
                      this.testSignal = signal('Hello World', { equal });
                  }
              }
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
            assert!(
                clean_newlines(&built).contains("signal(\"Hello World\", { equal });"),
                "{built}"
            );
            assert!(!built.contains("ngDevMode"), "{built}");
            assert!(!built.contains("debugName"), "{built}");
        }
    }
}

mod computed_tests {
    use super::*;

    #[test]
    fn should_not_insert_debug_info_into_computed_function_if_not_imported_from_angular_core() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            declare function computed(fn: () => any): any;
            const testComputed = computed(() => 123);
          ",
        );
        env.drive_main();
        let js_contents = env.get_contents("test.js");
        assert!(!js_contents.contains("debugName"), "{js_contents}");
    }

    #[test]
    fn should_insert_debug_info_into_computed_function_if_imported_from_angular_core() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {signal, computed} from '@angular/core';
            const testSignal = signal(123);
            const testComputed = computed(() => testSignal());
          ",
        );
        env.drive_main();
        let js_contents = env.get_contents("test.js");
        assert!(
            loose_match(
                &js_contents,
                "computed(() => testSignal(), /* @ts-ignore */ ...(ngDevMode ? [{ debugName: \"testComputed\" }] : /* istanbul ignore next */ []))"
            ),
            "{js_contents}"
        );
    }

    mod variable_declaration_case {
        use super::*;

        #[test]
        fn should_tree_shake_away_debug_info_if_in_prod_mode() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, computed} from '@angular/core';
              const testSignal = signal(123);
              const testComputed = computed(() => testSignal());
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
            assert!(!built.contains("debugName"), "{built}");
            assert!(
                loose_match(&built, "computed( () => testSignal() )"),
                "{built}"
            );
        }

        #[test]
        fn should_not_tree_shake_away_debug_info_if_in_dev_mode() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, computed} from '@angular/core';
              const testSignal = signal(123);
              const testComputed = computed(() => testSignal());
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
            assert!(
                loose_match(
                    &built,
                    "computed( () => testSignal(), { debugName: \"testComputed\" } )"
                ),
                "{built}"
            );
        }

        #[test]
        fn should_insert_debug_info_into_computed_function_that_already_has_custom_options() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, computed} from '@angular/core';
              const testSignal = signal(123);
              const testComputed = computed(() => testSignal(), { equal: () => true });
            ",
            );
            env.drive_main();
            let js_contents = clean_newlines(&env.get_contents("test.js"));
            assert!(
                js_contents.contains(
                    "computed(() => testSignal(), { ...(ngDevMode ? { debugName: \"testComputed\" } : /* istanbul ignore next */ {}), equal: () => true })"
                ),
                "{js_contents}"
            );
        }

        #[test]
        fn should_tree_shake_away_debug_info_if_in_prod_mode_for_computed_function_that_has_custom_options()
        {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, computed} from '@angular/core';
              declare function equal(): boolean;

              const testSignal = signal(123);
              const testComputed = computed(() => testSignal(), { equal });
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
            assert!(
                clean_newlines(&built).contains("testComputed = computed(() => testSignal(), { equal })"),
                "{built}"
            );
            assert!(!built.contains("ngDevMode"), "{built}");
            assert!(!built.contains("debugName"), "{built}");
        }

        #[test]
        fn should_not_tree_shake_away_debug_info_if_in_dev_mode_and_has_custom_options() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, computed} from '@angular/core';
              declare function equal(): boolean;

              const testSignal = signal(123);
              const testComputed = computed(() => testSignal(), { equal });
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
            assert!(
                clean_newlines(&built).contains(
                    "testComputed = computed(() => testSignal(), { debugName: \"testComputed\", equal })"
                ),
                "{built}"
            );
        }
    }

    mod property_declaration_case {
        use super::*;

        #[test]
        fn should_tree_shake_away_debug_info_if_in_prod_mode() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, computed, Component} from '@angular/core';

              @Component({
                  template: ''
              }) class MyComponent {
                  testSignal = signal(123);
                  testComputed = computed(() => this.testSignal());
              }
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
            assert!(!built.contains("debugName"), "{built}");
            assert!(
                loose_match(&built, "computed( () => this.testSignal() )"),
                "{built}"
            );
        }

        #[test]
        fn should_not_tree_shake_away_debug_info_if_in_dev_mode() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, computed, Component} from '@angular/core';

              @Component({
                  template: ''
              }) class MyComponent {
                  testSignal = signal(123);
                  testComputed = computed(() => this.testSignal());
              }
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
            assert!(
                loose_match(
                    &built,
                    "computed( () => this.testSignal(), { debugName: \"testComputed\" } )"
                ),
                "{built}"
            );
        }

        #[test]
        fn should_insert_debug_info_into_computed_function_that_already_has_custom_options() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, computed, Component} from '@angular/core';

              @Component({
                  template: ''
              }) class MyComponent {
                  testSignal = signal(123);
                  testComputed = computed(() => this.testSignal(), { equal: () => true });
              }
            ",
            );
            env.drive_main();
            let js_contents = clean_newlines(&env.get_contents("test.js"));
            assert!(
                js_contents.contains(
                    "computed(() => this.testSignal(), { ...(ngDevMode ? { debugName: \"testComputed\" } : /* istanbul ignore next */ {}), equal: () => true })"
                ),
                "{js_contents}"
            );
        }

        #[test]
        fn should_tree_shake_away_debug_info_if_in_prod_mode_for_computed_function_that_has_custom_options()
        {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, computed, Component} from '@angular/core';

              declare function equal(): boolean;

              @Component({
                  template: ''
              }) class MyComponent {
                  testSignal = signal(123);
                  testComputed = computed(() => this.testSignal(), { equal });
              }
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
            assert!(
                clean_newlines(&built).contains("computed(() => this.testSignal(), { equal })"),
                "{built}"
            );
            assert!(!built.contains("ngDevMode"), "{built}");
            assert!(!built.contains("debugName"), "{built}");
        }

        #[test]
        fn should_not_tree_shake_away_debug_info_if_in_dev_mode_and_has_custom_options() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, computed, Component} from '@angular/core';
              declare function equal(): boolean;

              @Component({
                  template: ''
              }) class MyComponent {
                  testSignal = signal(123);
                  testComputed = computed(() => this.testSignal(), { equal });
              }
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
            assert!(
                clean_newlines(&built).contains(
                    "computed(() => this.testSignal(), { debugName: \"testComputed\", equal })"
                ),
                "{built}"
            );
        }
    }

    mod property_assignment_case {
        use super::*;

        #[test]
        fn should_tree_shake_away_debug_info_if_in_prod_mode() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, computed, Component, WritableSignal, Signal} from '@angular/core';

              @Component({
                  template: ''
              }) class MyComponent
              {
                  testSignal: WritableSignal<number>;
                  testComputed: Signal<number>;
                  constructor() {
                      this.testSignal = signal(123);
                      this.testComputed = computed(() => this.testSignal());
                  }
              }
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
            assert!(!built.contains("debugName"), "{built}");
            assert!(
                loose_match(&built, "computed( () => this.testSignal() )"),
                "{built}"
            );
        }

        #[test]
        fn should_not_tree_shake_away_debug_info_if_in_dev_mode() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, computed, Component, WritableSignal, Signal} from '@angular/core';

              @Component({
                  template: ''
              }) class MyComponent
              {
                  testSignal: WritableSignal<number>;
                  testComputed: Signal<number>;
                  constructor() {
                      this.testSignal = signal(123);
                      this.testComputed = computed(() => this.testSignal());
                  }
              }
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
            assert!(
                loose_match(
                    &built,
                    "computed( () => this.testSignal(), { debugName: \"testComputed\" } )"
                ),
                "{built}"
            );
        }

        #[test]
        fn should_insert_debug_info_into_computed_function_that_already_has_custom_options() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, computed, Component, WritableSignal, Signal} from '@angular/core';

              @Component({
                  template: ''
              }) class MyComponent {
                  testSignal: WritableSignal<number>;
                  testComputed: Signal<number>;
                  constructor() {
                      this.testSignal = signal(123);
                      this.testComputed = computed(() => this.testSignal(), { equal: () => true });
                  }
              }
            ",
            );
            env.drive_main();
            let js_contents = clean_newlines(&env.get_contents("test.js"));
            assert!(
                js_contents.contains(
                    "computed(() => this.testSignal(), { ...(ngDevMode ? { debugName: \"testComputed\" } : /* istanbul ignore next */ {}), equal: () => true })"
                ),
                "{js_contents}"
            );
        }

        #[test]
        fn should_tree_shake_away_debug_info_if_in_prod_mode_for_computed_function_that_has_custom_options()
        {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, computed, Component, WritableSignal, Signal} from '@angular/core';
              declare function equal(): boolean;

              @Component({
                  template: ''
              }) class MyComponent {
                  testSignal: WritableSignal<number>;
                  testComputed: Signal<number>;
                  constructor() {
                      this.testSignal = signal(123);
                      this.testComputed = computed(() => this.testSignal(), { equal });
                  }
              }
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
            assert!(
                clean_newlines(&built).contains("computed(() => this.testSignal(), { equal })"),
                "{built}"
            );
            assert!(!built.contains("ngDevMode"), "{built}");
            assert!(!built.contains("debugName"), "{built}");
        }

        #[test]
        fn should_not_tree_shake_away_debug_info_if_in_dev_mode_and_has_custom_options() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, computed, Component, WritableSignal, Signal} from '@angular/core';
              declare function equal(): boolean;

              @Component({
                  template: ''
              }) class MyComponent {
                  testSignal: WritableSignal<number>;
                  testComputed: Signal<number>;
                  constructor() {
                      this.testSignal = signal(123);
                      this.testComputed = computed(() => this.testSignal(), { equal });
                  }
              }
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
            assert!(
                clean_newlines(&built).contains(
                    "computed(() => this.testSignal(), { debugName: \"testComputed\", equal })"
                ),
                "{built}"
            );
        }
    }
}

mod model_tests {
    use super::*;

    #[test]
    fn should_not_insert_debug_info_into_model_function_if_not_imported_from_angular_core() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            declare function model(value: any): any;
            import {Component} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testModel = model('Hello World');
            }
          ",
        );
        env.drive_main();
        let js_contents = env.get_contents("test.js");
        assert!(!js_contents.contains("debugName"), "{js_contents}");
    }

    #[test]
    fn should_insert_debug_info_into_model_function_if_imported_from_angular_core() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {model, Component} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testModel = model('Hello World');
                testModel2 = model();
            }
          ",
        );
        env.drive_main();
        let js_contents = env.get_contents("test.js");
        assert!(
            loose_match(
                &js_contents,
                "model('Hello World', /* @ts-ignore */ ...(ngDevMode ? [{ debugName: \"testModel\" }] : /* istanbul ignore next */ []))"
            ) || loose_match(
                &js_contents,
                "model(\"Hello World\", /* @ts-ignore */ ...(ngDevMode ? [{ debugName: \"testModel\" }] : /* istanbul ignore next */ []))"
            ),
            "{js_contents}"
        );
        assert!(
            loose_match(
                &js_contents,
                "model(/* @ts-ignore */ ...(ngDevMode ? [undefined, { debugName: \"testModel2\" }] : /* istanbul ignore next */ []))"
            ),
            "{js_contents}"
        );
    }

    #[test]
    fn should_not_change_which_overload_a_zero_argument_model_call_resolves_to() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {model, ModelSignal, Component} from '@angular/core';

            @Component({
                template: ''
            }) export class MyComponent {
                explicit: ModelSignal<string | undefined> = model<string>();
                inferred = model<string>();
                untyped = model();
            }
          ",
        );
        env.drive_main();

        let dts_contents = env.get_contents("test.d.ts");
        assert!(
            dts_contents.contains("explicit: ModelSignal<string | undefined>;"),
            "{dts_contents}"
        );
        assert!(
            dts_contents.contains("inferred: ModelSignal<string | undefined>;"),
            "{dts_contents}"
        );
        assert!(
            dts_contents.contains("untyped: ModelSignal<unknown>;"),
            "{dts_contents}"
        );
    }

    #[test]
    fn should_tree_shake_away_debug_info_if_in_prod_mode() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {model, Component} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testModel = model('Hello World');
            }
          ",
        );
        env.drive_main();
        let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
        assert!(!built.contains("debugName"), "{built}");
        assert!(loose_match(&built, "model( \"Hello World\" )"), "{built}");
    }

    mod required {
        use super::*;

        #[test]
        fn should_insert_debug_info_into_required() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {model, Component} from '@angular/core';

              @Component({
                  template: ''
              }) class MyComponent {
                  testModel = model.required();
              }
            ",
            );
            env.drive_main();
            let js_contents = env.get_contents("test.js");
            assert!(
                loose_match(
                    &js_contents,
                    "model.required(/* @ts-ignore */ ...(ngDevMode ? [{ debugName: \"testModel\" }] : /* istanbul ignore next */ []))"
                ),
                "{js_contents}"
            );
        }

        #[test]
        fn should_insert_debug_info_into_required_that_already_has_custom_options() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {model, Component} from '@angular/core';

              @Component({
                  template: ''
              }) class MyComponent {
                  testModel = model.required({ alias: 'testModelAlias' });
              }
            ",
            );
            env.drive_main();
            let js_contents = clean_newlines(&env.get_contents("test.js"));
            assert!(
                js_contents.contains(
                    "model.required({ ...(ngDevMode ? { debugName: \"testModel\" } : /* istanbul ignore next */ {}), alias: 'testModelAlias' })"
                ) || js_contents.contains(
                    "model.required({ ...(ngDevMode ? { debugName: \"testModel\" } : /* istanbul ignore next */ {}), alias: \"testModelAlias\" })"
                ),
                "{js_contents}"
            );
        }

        #[test]
        fn should_tree_shake_away_debug_info_if_in_prod_mode() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {model, Component} from '@angular/core';

              @Component({
                  template: ''
              }) class MyComponent {
                  testModel = model.required();
              }
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
            assert!(!built.contains("debugName"), "{built}");
            assert!(built.contains("model.required();"), "{built}");
        }

        #[test]
        fn should_not_tree_shake_away_debug_info_if_in_dev_mode() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {model, Component} from '@angular/core';

              @Component({
                  template: ''
              }) class MyComponent {
                  testModel = model.required();
              }
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
            assert!(
                loose_match(&built, "model.required( { debugName: \"testModel\" } )"),
                "{built}"
            );
        }

        #[test]
        fn should_tree_shake_away_debug_info_if_in_prod_mode_with_custom_options() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {model, Component} from '@angular/core';

              @Component({
                  template: ''
              }) class MyComponent {
                  testModel = model.required({ alias: 'testModelAlias' });
              }
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
            assert!(!built.contains("debugName"), "{built}");
            assert!(
                built.contains("model.required({ alias: \"testModelAlias\" });"),
                "{built}"
            );
        }

        #[test]
        fn should_not_tree_shake_away_debug_info_if_in_dev_mode_with_custom_options() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {model, Component} from '@angular/core';

              @Component({
                  template: ''
              }) class MyComponent {
                  testModel = model.required({ alias: 'testModelAlias' });
              }
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
            assert!(
                clean_newlines(&built).contains(
                    "model.required({ debugName: \"testModel\", alias: \"testModelAlias\" })"
                ),
                "{built}"
            );
        }
    }
}

mod input_tests {
    use super::*;

    #[test]
    fn should_not_insert_debug_info_into_input_function_if_not_imported_from_angular_core() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            declare function input(): any;
            import {Component} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testInput = input();
            }
          ",
        );
        env.drive_main();
        let js_contents = env.get_contents("test.js");
        assert!(!js_contents.contains("debugName"), "{js_contents}");
    }

    #[test]
    fn should_insert_debug_info_into_input_function_if_imported_from_angular_core() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {input, Component} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testInput = input();
            }
          ",
        );
        env.drive_main();
        let js_contents = env.get_contents("test.js");
        assert!(
            loose_match(
                &js_contents,
                "input(/* @ts-ignore */ ...(ngDevMode ? [undefined, { debugName: \"testInput\" }] : /* istanbul ignore next */ []))"
            ),
            "{js_contents}"
        );
    }

    #[test]
    fn should_not_change_which_overload_a_zero_argument_input_call_resolves_to() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {input, InputSignal, Component} from '@angular/core';

            @Component({
                template: ''
            }) export class MyComponent {
                explicit: InputSignal<string | undefined> = input<string>();
                inferred = input<string>();
                untyped = input();
            }
          ",
        );
        env.drive_main();
        let dts_contents = env.get_contents("test.d.ts");
        assert!(
            dts_contents.contains("explicit: InputSignal<string | undefined>;"),
            "{dts_contents}"
        );
        assert!(
            dts_contents.contains("inferred: InputSignal<string | undefined>;"),
            "{dts_contents}"
        );
        assert!(
            dts_contents.contains("untyped: InputSignal<unknown>;"),
            "{dts_contents}"
        );
    }

    #[test]
    fn should_tree_shake_away_debug_info_if_in_prod_mode() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {input, Component} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testInput = input();
            }
          ",
        );
        env.drive_main();
        let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
        assert!(!built.contains("debugName"), "{built}");
        assert!(built.contains("input();"), "{built}");
    }

    mod required {
        use super::*;

        #[test]
        fn should_insert_debug_info_into_required() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {input, Component} from '@angular/core';

              @Component({
                  template: ''
              }) class MyComponent {
                  testInput = input.required();
              }
            ",
            );
            env.drive_main();
            let js_contents = env.get_contents("test.js");
            assert!(
                loose_match(
                    &js_contents,
                    "input.required(/* @ts-ignore */ ...(ngDevMode ? [{ debugName: \"testInput\" }] : /* istanbul ignore next */ []))"
                ),
                "{js_contents}"
            );
        }

        #[test]
        fn should_insert_debug_info_into_required_that_already_has_custom_options() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {input, Component} from '@angular/core';

              @Component({
                  template: ''
              }) class MyComponent {
                  testInput = input.required({ alias: 'testInputAlias' });
              }
            ",
            );
            env.drive_main();
            let js_contents = clean_newlines(&env.get_contents("test.js"));
            assert!(
                js_contents.contains(
                    "input.required({ ...(ngDevMode ? { debugName: \"testInput\" } : /* istanbul ignore next */ {}), alias: 'testInputAlias' })"
                ) || js_contents.contains(
                    "input.required({ ...(ngDevMode ? { debugName: \"testInput\" } : /* istanbul ignore next */ {}), alias: \"testInputAlias\" })"
                ),
                "{js_contents}"
            );
        }

        #[test]
        fn should_tree_shake_away_debug_info_if_in_prod_mode() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {input, Component} from '@angular/core';

              @Component({
                  template: ''
              }) class MyComponent {
                  testInput = input.required();
              }
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
            assert!(!built.contains("debugName"), "{built}");
            assert!(built.contains("input.required();"), "{built}");
        }

        #[test]
        fn should_not_tree_shake_away_debug_info_if_in_dev_mode() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {input, Component} from '@angular/core';

              @Component({
                  template: ''
              }) class MyComponent {
                  testInput = input.required();
              }
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
            assert!(
                loose_match(&built, "input.required( { debugName: \"testInput\" } )"),
                "{built}"
            );
        }

        #[test]
        fn should_tree_shake_away_debug_info_if_in_prod_mode_with_custom_options() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {input, Component} from '@angular/core';

              @Component({
                  template: ''
              }) class MyComponent {
                  testInput = input.required({ alias: 'testInputAlias' });
              }
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
            assert!(!built.contains("debugName"), "{built}");
            assert!(
                built.contains("input.required({ alias: \"testInputAlias\" });"),
                "{built}"
            );
        }

        #[test]
        fn should_not_tree_shake_away_debug_info_if_in_dev_mode_with_custom_options() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {input, Component} from '@angular/core';

              @Component({
                  template: ''
              }) class MyComponent {
                  testInput = input.required({ alias: 'testInputAlias' });
              }
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
            assert!(
                clean_newlines(&built).contains(
                    "input.required({ debugName: \"testInput\", alias: \"testInputAlias\" })"
                ),
                "{built}"
            );
        }
    }
}
