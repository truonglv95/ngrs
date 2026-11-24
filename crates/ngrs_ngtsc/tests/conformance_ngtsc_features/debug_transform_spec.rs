//! 1:1 conformance specs for `_submodules/angular/packages/compiler-cli/test/ngtsc/debug_transform_spec.ts`.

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

mod view_child_tests {
    use super::*;

    #[test]
    fn should_not_insert_debug_info_into_view_child_function_if_not_imported_from_angular_core() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            declare function viewChild(value: any): any;
            import {Component} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testViewChild = viewChild('foo');
            }
          ",
        );
        env.drive_main();
        let js_contents = env.get_contents("test.js");
        assert!(!js_contents.contains("debugName"), "{js_contents}");
    }

    #[test]
    fn should_insert_debug_info_into_view_child_function_if_imported_from_angular_core() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {viewChild, Component} from '@angular/core';

            @Component({
              selector: 'child-component',
              template: ''
            })
            class ChildComponent {}

            @Component({
              template: '<child-component/>',
              imports: [ChildComponent]
            })
            class MyComponent {
              testViewChild = viewChild('foo');
              testViewChildComponent = viewChild(ChildComponent);
            }
          ",
        );
        env.drive_main();
        let js_contents = env.get_contents("test.js");
        assert!(
            loose_match(
                &js_contents,
                "viewChild('foo', /* @ts-ignore */ ...(ngDevMode ? [{ debugName: \"testViewChild\" }] : /* istanbul ignore next */ []))"
            ) || loose_match(
                &js_contents,
                "viewChild(\"foo\", /* @ts-ignore */ ...(ngDevMode ? [{ debugName: \"testViewChild\" }] : /* istanbul ignore next */ []))"
            ),
            "{js_contents}"
        );
        assert!(
            loose_match(
                &js_contents,
                "viewChild(ChildComponent, /* @ts-ignore */ ...(ngDevMode ? [{ debugName: \"testViewChildComponent\" }] : /* istanbul ignore next */ []))"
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
            import {viewChild, Component} from '@angular/core';

            @Component({
                selector: 'child-component',
                template: ''
            }) class ChildComponent {}

            @Component({
              template: '<child-component/>',
              imports: [ChildComponent]
            })
            class MyComponent {
              testViewChild = viewChild('foo');
              testViewChildComponent = viewChild(ChildComponent);
            }
          ",
        );
        env.drive_main();
        let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
        assert!(!built.contains("debugName"), "{built}");
        assert!(loose_match(&built, "viewChild( \"foo\" )"), "{built}");
        assert!(
            loose_match(&built, "viewChild( ChildComponent )"),
            "{built}"
        );
    }

    #[test]
    fn should_not_tree_shake_away_debug_info_if_in_dev_mode() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {viewChild, Component} from '@angular/core';

            @Component({
                selector: 'child-component',
                template: ''
            }) class ChildComponent {}

            @Component({
              template: '<child-component/>',
              imports: [ChildComponent]
            })
            class MyComponent {
              testViewChild = viewChild('foo');
              testViewChildComponent = viewChild(ChildComponent);
            }
          ",
        );
        env.drive_main();
        let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
        assert!(
            loose_match(
                &built,
                "viewChild( \"foo\", { debugName: \"testViewChild\" } )"
            ),
            "{built}"
        );
        assert!(
            loose_match(
                &built,
                "viewChild( ChildComponent, { debugName: \"testViewChildComponent\" } )"
            ),
            "{built}"
        );
    }

    #[test]
    fn should_tree_shake_away_debug_info_if_in_prod_mode_with_existing_options() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {viewChild, Component, ElementRef} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testViewChild = viewChild('foo', { read: ElementRef });
            }
          ",
        );
        env.drive_main();
        let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
        assert!(!built.contains("debugName"), "{built}");
        assert!(
            built.contains("viewChild(\"foo\", { read: ElementRef })"),
            "{built}"
        );
    }

    #[test]
    fn should_not_tree_shake_away_debug_info_if_in_dev_mode_with_existing_options() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {viewChild, Component, ElementRef} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testViewChild = viewChild('foo', { read: ElementRef });
            }
          ",
        );
        env.drive_main();
        let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
        assert!(
            clean_newlines(&built).contains(
                "viewChild(\"foo\", { debugName: \"testViewChild\", read: ElementRef })"
            ),
            "{built}"
        );
    }

    mod required {
        use super::*;

        #[test]
        fn should_insert_debug_info_into_required() {
            let env = setup();
            env.write(
                "test.ts",
                r"
            import {viewChild, Component} from '@angular/core';

            @Component({
              template: '',
            })
            class MyComponent {
              testViewChild = viewChild.required('foo');
            }
          ",
            );
            env.drive_main();
            let js_contents = env.get_contents("test.js");
            assert!(
                loose_match(
                    &js_contents,
                    "viewChild.required('foo', /* @ts-ignore */ ...(ngDevMode ? [{ debugName: \"testViewChild\" }] : /* istanbul ignore next */ []))"
                ) || loose_match(
                    &js_contents,
                    "viewChild.required(\"foo\", /* @ts-ignore */ ...(ngDevMode ? [{ debugName: \"testViewChild\" }] : /* istanbul ignore next */ []))"
                ),
                "{js_contents}"
            );
        }

        #[test]
        fn should_insert_debug_info_into_required_with_existing_options() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {viewChild, Component, ElementRef} from '@angular/core';

              @Component({
                template: ''
              }) class MyComponent {
                testViewChild = viewChild.required('foo', { read: ElementRef });
              }
            ",
            );
            env.drive_main();
            let js_contents = clean_newlines(&env.get_contents("test.js"));
            assert!(
                js_contents.contains(
                    "viewChild.required('foo', { ...(ngDevMode ? { debugName: \"testViewChild\" } : /* istanbul ignore next */ {}), read: ElementRef })"
                ) || js_contents.contains(
                    "viewChild.required(\"foo\", { ...(ngDevMode ? { debugName: \"testViewChild\" } : /* istanbul ignore next */ {}), read: ElementRef })"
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
            import {viewChild, Component} from '@angular/core';

            @Component({
              template: ''
            })
            class MyComponent {
              testViewChild = viewChild.required('foo');
            }
          ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
            assert!(!built.contains("debugName"), "{built}");
            assert!(
                loose_match(&built, "viewChild.required( \"foo\" )"),
                "{built}"
            );
        }

        #[test]
        fn should_not_tree_shake_away_debug_info_if_in_dev_mode() {
            let env = setup();
            env.write(
                "test.ts",
                r"
            import {viewChild, Component} from '@angular/core';

            @Component({
              template: '',
            })
            class MyComponent {
              testViewChild = viewChild.required('foo');
            }
          ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
            assert!(
                loose_match(
                    &built,
                    "viewChild.required( \"foo\", { debugName: \"testViewChild\" } )"
                ),
                "{built}"
            );
        }

        #[test]
        fn should_tree_shake_away_debug_info_if_in_prod_mode_with_custom_options() {
            let env = setup();
            env.write(
                "test.ts",
                r"
            import {viewChild, Component, ElementRef} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testViewChild = viewChild.required('foo', { read: ElementRef });
            }
          ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
            assert!(!built.contains("debugName"), "{built}");
            assert!(
                built.contains("viewChild.required(\"foo\", { read: ElementRef })"),
                "{built}"
            );
        }

        #[test]
        fn should_not_tree_shake_away_debug_info_if_in_dev_mode_with_custom_options() {
            let env = setup();
            env.write(
                "test.ts",
                r"
            import {viewChild, Component, ElementRef} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testViewChild = viewChild.required('foo', { read: ElementRef });
            }
          ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
            assert!(
                clean_newlines(&built).contains(
                    "viewChild.required(\"foo\", { debugName: \"testViewChild\", read: ElementRef })"
                ),
                "{built}"
            );
        }
    }
}

mod view_children_tests {
    use super::*;

    #[test]
    fn should_not_insert_debug_info_into_view_children_function_if_not_imported_from_angular_core() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            declare function viewChildren(value: any): any;
            import {Component} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testViewChildren = viewChildren('foo');
            }
          ",
        );
        env.drive_main();
        let js_contents = env.get_contents("test.js");
        assert!(!js_contents.contains("debugName"), "{js_contents}");
    }

    #[test]
    fn should_insert_debug_info_into_view_children_function_if_imported_from_angular_core() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {viewChildren, Component} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testViewChildren = viewChildren('foo');
            }
          ",
        );
        env.drive_main();
        let js_contents = env.get_contents("test.js");
        assert!(
            loose_match(
                &js_contents,
                "viewChildren('foo', /* @ts-ignore */ ...(ngDevMode ? [{ debugName: \"testViewChildren\" }] : /* istanbul ignore next */ []))"
            ) || loose_match(
                &js_contents,
                "viewChildren(\"foo\", /* @ts-ignore */ ...(ngDevMode ? [{ debugName: \"testViewChildren\" }] : /* istanbul ignore next */ []))"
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
            import {viewChildren, Component} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testViewChildren = viewChildren('foo');
            }
          ",
        );
        env.drive_main();
        let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
        assert!(!built.contains("debugName"), "{built}");
        assert!(loose_match(&built, "viewChildren( \"foo\" )"), "{built}");
    }

    #[test]
    fn should_not_tree_shake_away_debug_info_if_in_dev_mode() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {viewChildren, Component} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testViewChildren = viewChildren('foo');
            }
          ",
        );
        env.drive_main();
        let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
        assert!(
            loose_match(
                &built,
                "viewChildren( \"foo\", { debugName: \"testViewChildren\" } )"
            ),
            "{built}"
        );
    }

    #[test]
    fn should_tree_shake_away_debug_info_if_in_prod_mode_with_existing_options() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {viewChildren, Component, ElementRef} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testViewChild = viewChildren('foo', { read: ElementRef });
            }
          ",
        );
        env.drive_main();
        let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
        assert!(!built.contains("debugName"), "{built}");
        assert!(
            clean_newlines(&built).contains("viewChildren(\"foo\", { read: ElementRef })"),
            "{built}"
        );
    }

    #[test]
    fn should_not_tree_shake_away_debug_info_if_in_dev_mode_with_existing_options() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {viewChildren, Component, ElementRef} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testViewChild = viewChildren('foo', { read: ElementRef });
            }
          ",
        );
        env.drive_main();
        let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
        assert!(
            clean_newlines(&built).contains(
                "viewChildren(\"foo\", { debugName: \"testViewChild\", read: ElementRef })"
            ),
            "{built}"
        );
    }
}

mod content_child_tests {
    use super::*;

    #[test]
    fn should_not_insert_debug_info_into_content_child_function_if_not_imported_from_angular_core() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {Component} from '@angular/core';
            declare function contentChild(value: any): any;

            @Component({
                template: ''
            }) class MyComponent {
                testContentChild = contentChild('foo');
            }
          ",
        );
        env.drive_main();
        let js_contents = env.get_contents("test.js");
        assert!(!js_contents.contains("debugName"), "{js_contents}");
    }

    #[test]
    fn should_insert_debug_info_into_content_child_function_if_imported_from_angular_core() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {contentChild, Component} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testContentChild = contentChild('foo');
            }
          ",
        );
        env.drive_main();
        let js_contents = env.get_contents("test.js");
        assert!(
            loose_match(
                &js_contents,
                "contentChild('foo', /* @ts-ignore */ ...(ngDevMode ? [{ debugName: \"testContentChild\" }] : /* istanbul ignore next */ []))"
            ) || loose_match(
                &js_contents,
                "contentChild(\"foo\", /* @ts-ignore */ ...(ngDevMode ? [{ debugName: \"testContentChild\" }] : /* istanbul ignore next */ []))"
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
            import {contentChild, Component} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testContentChild = contentChild('foo');
            }
          ",
        );
        env.drive_main();
        let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
        assert!(!built.contains("debugName"), "{built}");
        assert!(loose_match(&built, "contentChild( \"foo\" )"), "{built}");
    }

    #[test]
    fn should_not_tree_shake_away_debug_info_if_in_dev_mode() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {contentChild, Component} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testContentChild = contentChild('foo');
            }
          ",
        );
        env.drive_main();
        let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
        assert!(
            loose_match(
                &built,
                "contentChild( \"foo\", { debugName: \"testContentChild\" } )"
            ),
            "{built}"
        );
    }

    #[test]
    fn should_tree_shake_away_debug_info_if_in_prod_mode_with_existing_options() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {contentChild, Component, ElementRef} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testContentChild = contentChild('foo', { read: ElementRef });
            }
          ",
        );
        env.drive_main();
        let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
        assert!(!built.contains("debugName"), "{built}");
        assert!(
            clean_newlines(&built).contains("contentChild(\"foo\", { read: ElementRef })"),
            "{built}"
        );
    }

    #[test]
    fn should_not_tree_shake_away_debug_info_if_in_dev_mode_with_existing_options() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {contentChild, Component, ElementRef} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testContentChild = contentChild('foo', { read: ElementRef });
            }
          ",
        );
        env.drive_main();
        let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
        assert!(
            clean_newlines(&built).contains(
                "contentChild(\"foo\", { debugName: \"testContentChild\", read: ElementRef })"
            ),
            "{built}"
        );
    }

    mod required {
        use super::*;

        #[test]
        fn should_insert_debug_info_into_required() {
            let env = setup();
            env.write(
                "test.ts",
                r"
            import {contentChild, Component} from '@angular/core';

            @Component({
              template: '',
            })
            class MyComponent {
              testContentChild = contentChild.required('foo');
            }
          ",
            );
            env.drive_main();
            let js_contents = env.get_contents("test.js");
            assert!(
                loose_match(
                    &js_contents,
                    "contentChild.required('foo', /* @ts-ignore */ ...(ngDevMode ? [{ debugName: \"testContentChild\" }] : /* istanbul ignore next */ []))"
                ) || loose_match(
                    &js_contents,
                    "contentChild.required(\"foo\", /* @ts-ignore */ ...(ngDevMode ? [{ debugName: \"testContentChild\" }] : /* istanbul ignore next */ []))"
                ),
                "{js_contents}"
            );
        }

        #[test]
        fn should_insert_debug_info_into_required_with_existing_options() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {contentChild, Component, ElementRef} from '@angular/core';

              @Component({
                template: ''
              }) class MyComponent {
                testContentChild = contentChild.required('foo', { read: ElementRef });
              }
            ",
            );
            env.drive_main();
            let js_contents = clean_newlines(&env.get_contents("test.js"));
            assert!(
                js_contents.contains(
                    "contentChild.required('foo', { ...(ngDevMode ? { debugName: \"testContentChild\" } : /* istanbul ignore next */ {}), read: ElementRef })"
                ) || js_contents.contains(
                    "contentChild.required(\"foo\", { ...(ngDevMode ? { debugName: \"testContentChild\" } : /* istanbul ignore next */ {}), read: ElementRef })"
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
            import {contentChild, Component} from '@angular/core';

            @Component({
              template: ''
            })
            class MyComponent {
              testContentChild = contentChild.required('foo');
            }
          ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
            assert!(!built.contains("debugName"), "{built}");
            assert!(
                loose_match(&built, "contentChild.required( \"foo\" )"),
                "{built}"
            );
        }

        #[test]
        fn should_not_tree_shake_away_debug_info_if_in_dev_mode() {
            let env = setup();
            env.write(
                "test.ts",
                r"
            import {contentChild, Component} from '@angular/core';

            @Component({
              template: '',
            })
            class MyComponent {
              testContentChild = contentChild.required('foo');
            }
          ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
            assert!(
                loose_match(
                    &built,
                    "contentChild.required( \"foo\", { debugName: \"testContentChild\" } )"
                ),
                "{built}"
            );
        }

        #[test]
        fn should_tree_shake_away_debug_info_if_in_prod_mode_with_custom_options() {
            let env = setup();
            env.write(
                "test.ts",
                r"
            import {contentChild, Component, ElementRef} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testContentChild = contentChild.required('foo', { read: ElementRef });
            }
          ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
            assert!(!built.contains("debugName"), "{built}");
            assert!(
                built.contains("contentChild.required(\"foo\", { read: ElementRef })"),
                "{built}"
            );
        }

        #[test]
        fn should_not_tree_shake_away_debug_info_if_in_dev_mode_with_custom_options() {
            let env = setup();
            env.write(
                "test.ts",
                r"
            import {contentChild, Component, ElementRef} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testContentChild = contentChild.required('foo', { read: ElementRef });
            }
          ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
            assert!(
                clean_newlines(&built).contains(
                    "contentChild.required(\"foo\", { debugName: \"testContentChild\", read: ElementRef })"
                ),
                "{built}"
            );
        }
    }
}

mod content_children_tests {
    use super::*;

    #[test]
    fn should_not_insert_debug_info_into_content_children_function_if_not_imported_from_angular_core()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {Component} from '@angular/core';

            declare function contentChildren(value: any): any;
            const testContentChildren = contentChildren('foo');

            @Component({
                template: ''
            }) class MyComponent {
                testContentChildren = contentChildren('foo');
            }
          ",
        );
        env.drive_main();
        let js_contents = env.get_contents("test.js");
        assert!(!js_contents.contains("debugName"), "{js_contents}");
    }

    #[test]
    fn should_insert_debug_info_into_content_children_function_if_imported_from_angular_core() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {contentChildren, Component} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testContentChildren = contentChildren('foo');
            }
          ",
        );
        env.drive_main();
        let js_contents = env.get_contents("test.js");
        assert!(
            loose_match(
                &js_contents,
                "contentChildren('foo', /* @ts-ignore */ ...(ngDevMode ? [{ debugName: \"testContentChildren\" }] : /* istanbul ignore next */ []))"
            ) || loose_match(
                &js_contents,
                "contentChildren(\"foo\", /* @ts-ignore */ ...(ngDevMode ? [{ debugName: \"testContentChildren\" }] : /* istanbul ignore next */ []))"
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
            import {contentChildren, Component} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testContentChildren = contentChildren('foo');
            }
          ",
        );
        env.drive_main();
        let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
        assert!(!built.contains("debugName"), "{built}");
        assert!(loose_match(&built, "contentChildren( \"foo\" )"), "{built}");
    }

    #[test]
    fn should_not_tree_shake_away_debug_info_if_in_dev_mode() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {contentChildren, Component} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testContentChildren = contentChildren('foo');
            }
          ",
        );
        env.drive_main();
        let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
        assert!(
            loose_match(
                &built,
                "contentChildren( \"foo\", { debugName: \"testContentChildren\" } )"
            ),
            "{built}"
        );
    }

    #[test]
    fn should_tree_shake_away_debug_info_if_in_prod_mode_with_existing_options() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {contentChildren, Component, ElementRef} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testContentChildren = contentChildren('foo', { read: ElementRef });
            }
          ",
        );
        env.drive_main();
        let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
        assert!(!built.contains("debugName"), "{built}");
        assert!(
            clean_newlines(&built).contains("contentChildren(\"foo\", { read: ElementRef })"),
            "{built}"
        );
    }

    #[test]
    fn should_not_tree_shake_away_debug_info_if_in_dev_mode_with_existing_options() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {contentChildren, Component, ElementRef} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testContentChildren = contentChildren('foo', { read: ElementRef });
            }
          ",
        );
        env.drive_main();
        let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
        assert!(
            clean_newlines(&built).contains(
                "contentChildren(\"foo\", { debugName: \"testContentChildren\", read: ElementRef })"
            ),
            "{built}"
        );
    }
}

mod effect_tests {
    use super::*;

    #[test]
    fn should_not_insert_debug_info_into_effect_function_if_not_imported_from_angular_core() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            declare function signal(val: any): any;
            declare function effect(fn: () => any): any;
            import {Component} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testSignal = signal(123);
                testEffect = effect(() => this.testSignal());
            }
          ",
        );
        env.drive_main();
        let js_contents = env.get_contents("test.js");
        assert!(!js_contents.contains("debugName"), "{js_contents}");
    }

    #[test]
    fn should_insert_debug_info_into_effect_function_if_imported_from_angular_core() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {signal, effect, Component} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testSignal = signal(123);
                testEffect = effect(() => this.testSignal());
            }
          ",
        );
        env.drive_main();
        let js_contents = env.get_contents("test.js");
        assert!(
            loose_match(
                &js_contents,
                "effect(() => this.testSignal(), /* @ts-ignore */ ...(ngDevMode ? [{ debugName: \"testEffect\" }] : /* istanbul ignore next */ []))"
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
            import {signal, effect, Component} from '@angular/core';
            @Component({
                template: ''
            }) class MyComponent {
                testSignal = signal(123);
                testEffect = effect(() => this.testSignal());
            }
          ",
        );
        env.drive_main();
        let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
        assert!(!built.contains("debugName"), "{built}");
        assert!(
            loose_match(&built, "effect( () => this.testSignal() )"),
            "{built}"
        );
    }

    #[test]
    fn should_not_tree_shake_away_debug_info_if_in_dev_mode() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {signal, effect, Component} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testSignal = signal(123);
                testEffect = effect(() => this.testSignal());
            }
          ",
        );
        env.drive_main();
        let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
        assert!(
            loose_match(
                &built,
                "effect( () => this.testSignal(), { debugName: \"testEffect\" } )"
            ),
            "{built}"
        );
    }

    #[test]
    fn should_tree_shake_away_debug_info_if_in_prod_mode_with_existing_options() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {signal, effect, Component} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testSignal = signal(123);
                testEffect = effect(() => this.testSignal(), { manualCleanup: true, allowSignalWrites: true });
            }
          ",
        );
        env.drive_main();
        let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
        assert!(!built.contains("debugName"), "{built}");
        assert!(
            clean_newlines(&built).contains(
                "effect(() => this.testSignal(), { manualCleanup: !0, allowSignalWrites: !0 })"
            ),
            "{built}"
        );
    }

    #[test]
    fn should_not_tree_shake_away_debug_info_if_in_dev_mode_with_existing_options() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {signal, effect, Component} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testSignal = signal(123);
                testEffect = effect(() => this.testSignal(), { manualCleanup: true, allowSignalWrites: true });
            }
          ",
        );
        env.drive_main();
        let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
        assert!(
            clean_newlines(&built).contains(
                "effect(() => this.testSignal(), { debugName: \"testEffect\", manualCleanup: !0, allowSignalWrites: !0 })"
            ),
            "{built}"
        );
    }
}

mod after_render_effect_tests {
    use super::*;

    #[test]
    fn should_not_insert_debug_info_into_after_render_effect_function_if_not_imported_from_angular_core()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
            declare function afterRenderEffect(fn: () => any): any;
            import {Component} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testEffect = afterRenderEffect(() => {});
            }
          ",
        );
        env.drive_main();
        let js_contents = env.get_contents("test.js");
        assert!(!js_contents.contains("debugName"), "{js_contents}");
    }

    #[test]
    fn should_insert_debug_info_into_after_render_effect_function_if_imported_from_angular_core() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {signal, afterRenderEffect, Component} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testSignal = signal(123);
                testEffect = afterRenderEffect(() => this.testSignal());
            }
          ",
        );
        env.drive_main();
        let js_contents = env.get_contents("test.js");
        assert!(
            loose_match(
                &js_contents,
                "afterRenderEffect(() => this.testSignal(), /* @ts-ignore */ ...(ngDevMode ? [{ debugName: \"testEffect\" }] : /* istanbul ignore next */ []))"
            ),
            "{js_contents}"
        );
    }

    #[test]
    fn should_insert_debug_info_into_after_render_effect_function_with_a_phase_spec() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {signal, afterRenderEffect, Component} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testSignal = signal(123);
                testEffect = afterRenderEffect({read: () => this.testSignal()});
            }
          ",
        );
        env.drive_main();
        let js_contents = env.get_contents("test.js");
        assert!(
            loose_match(
                &js_contents,
                "afterRenderEffect({ read: () => this.testSignal() }, /* @ts-ignore */ ...(ngDevMode ? [{ debugName: \"testEffect\" }] : /* istanbul ignore next */ []))"
            ),
            "{js_contents}"
        );
    }

    #[test]
    fn should_insert_debug_info_into_after_render_effect_function_in_a_property_assignment() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {signal, afterRenderEffect, AfterRenderRef, Component} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testSignal = signal(123);
                testEffect: AfterRenderRef;
                constructor() {
                    this.testEffect = afterRenderEffect(() => this.testSignal());
                }
            }
          ",
        );
        env.drive_main();
        let js_contents = env.get_contents("test.js");
        assert!(
            loose_match(
                &js_contents,
                "afterRenderEffect(() => this.testSignal(), /* @ts-ignore */ ...(ngDevMode ? [{ debugName: \"testEffect\" }] : /* istanbul ignore next */ []))"
            ),
            "{js_contents}"
        );
    }

    #[test]
    fn should_not_override_an_explicit_debug_name() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {afterRenderEffect, Component} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testEffect = afterRenderEffect(() => {}, {debugName: 'customName'});
            }
          ",
        );
        env.drive_main();
        let js_contents = env.get_contents("test.js");
        assert!(
            js_contents.contains("debugName: 'customName'")
                || js_contents.contains("debugName: \"customName\""),
            "{js_contents}"
        );
        assert!(
            !js_contents.contains("debugName: \"testEffect\""),
            "{js_contents}"
        );
    }

    #[test]
    fn should_tree_shake_away_debug_info_if_in_prod_mode() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {signal, afterRenderEffect, Component} from '@angular/core';
            @Component({
                template: ''
            }) class MyComponent {
                testSignal = signal(123);
                testEffect = afterRenderEffect(() => this.testSignal());
            }
          ",
        );
        env.drive_main();
        let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
        assert!(!built.contains("debugName"), "{built}");
        assert!(
            loose_match(&built, "afterRenderEffect( () => this.testSignal() )"),
            "{built}"
        );
    }

    #[test]
    fn should_not_tree_shake_away_debug_info_if_in_dev_mode() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {signal, afterRenderEffect, Component} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testSignal = signal(123);
                testEffect = afterRenderEffect(() => this.testSignal());
            }
          ",
        );
        env.drive_main();
        let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
        assert!(
            loose_match(
                &built,
                "afterRenderEffect( () => this.testSignal(), { debugName: \"testEffect\" } )"
            ),
            "{built}"
        );
    }

    #[test]
    fn should_tree_shake_away_debug_info_if_in_prod_mode_with_existing_options() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {signal, afterRenderEffect, Component} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testSignal = signal(123);
                testEffect = afterRenderEffect(() => this.testSignal(), { manualCleanup: true });
            }
          ",
        );
        env.drive_main();
        let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
        assert!(!built.contains("debugName"), "{built}");
        assert!(
            clean_newlines(&built)
                .contains("afterRenderEffect(() => this.testSignal(), { manualCleanup: !0 })"),
            "{built}"
        );
    }

    #[test]
    fn should_not_tree_shake_away_debug_info_if_in_dev_mode_with_existing_options() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {signal, afterRenderEffect, Component} from '@angular/core';

            @Component({
                template: ''
            }) class MyComponent {
                testSignal = signal(123);
                testEffect = afterRenderEffect(() => this.testSignal(), { manualCleanup: true });
            }
          ",
        );
        env.drive_main();
        let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
        assert!(
            clean_newlines(&built).contains(
                "afterRenderEffect(() => this.testSignal(), { debugName: \"testEffect\", manualCleanup: !0 })"
            ),
            "{built}"
        );
    }
}

mod linked_signal_tests {
    use super::*;

    #[test]
    fn should_not_insert_debug_info_into_linked_signal_function_if_not_imported_from_angular_core()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
            declare function linkedSignal(fn: () => any): any;
            const testLinkedSignal = linkedSignal(() => 123);
          ",
        );
        env.drive_main();
        let js_contents = env.get_contents("test.js");
        assert!(!js_contents.contains("debugName"), "{js_contents}");
    }

    #[test]
    fn should_insert_debug_info_into_linked_signal_function_if_imported_from_angular_core() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {signal, linkedSignal} from '@angular/core';
            const testSignal = signal(123);
            const testLinkedSignal = linkedSignal(() => testSignal());
          ",
        );
        env.drive_main();
        let js_contents = env.get_contents("test.js");
        assert!(
            loose_match(
                &js_contents,
                "linkedSignal(() => testSignal(), /* @ts-ignore */ ...(ngDevMode ? [{ debugName: \"testLinkedSignal\" }] : /* istanbul ignore next */ []))"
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
              import {signal, linkedSignal} from '@angular/core';
              const testSignal = signal(123);
              const testLinkedSignal = linkedSignal(() => testSignal());
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
            assert!(!built.contains("debugName"), "{built}");
            assert!(
                loose_match(&built, "linkedSignal( () => testSignal() )"),
                "{built}"
            );
        }

        #[test]
        fn should_not_tree_shake_away_debug_info_if_in_dev_mode() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, linkedSignal} from '@angular/core';
              const testSignal = signal(123);
              const testLinkedSignal = linkedSignal(() => testSignal());
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
            assert!(
                loose_match(
                    &built,
                    "linkedSignal( () => testSignal(), { debugName: \"testLinkedSignal\" } )"
                ),
                "{built}"
            );
        }

        #[test]
        fn should_insert_debug_info_into_linked_signal_function_that_already_has_custom_options() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, linkedSignal} from '@angular/core';
              const testSignal = signal(123);
              const testLinkedSignal = linkedSignal(() => testSignal(), { equal: () => true });
            ",
            );
            env.drive_main();
            let js_contents = clean_newlines(&env.get_contents("test.js"));
            assert!(
                js_contents.contains(
                    "linkedSignal(() => testSignal(), { ...(ngDevMode ? { debugName: \"testLinkedSignal\" } : /* istanbul ignore next */ {}), equal: () => true })"
                ),
                "{js_contents}"
            );
        }

        #[test]
        fn should_tree_shake_away_debug_info_if_in_prod_mode_for_linked_signal_function_that_has_custom_options()
        {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, linkedSignal} from '@angular/core';
              declare function equal(): boolean;

              const testSignal = signal(123);
              const testLinkedSignal = linkedSignal(() => testSignal(), { equal });
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
            assert!(
                clean_newlines(&built)
                    .contains("testLinkedSignal = linkedSignal(() => testSignal(), { equal })"),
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
              import {signal, linkedSignal} from '@angular/core';
              declare function equal(): boolean;

              const testSignal = signal(123);
              const testLinkedSignal = linkedSignal(() => testSignal(), { equal });
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
            assert!(
                clean_newlines(&built).contains(
                    "testLinkedSignal = linkedSignal(() => testSignal(), { debugName: \"testLinkedSignal\", equal });"
                ),
                "{built}"
            );
        }

        #[test]
        fn should_insert_debug_info_into_linked_signal_with_a_computation_object() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, linkedSignal} from '@angular/core';
              const testSignal = signal(123);
              const testLinkedSignal = linkedSignal({
                source: testSignal,
                computation: (src, prev) => src,
              });
            ",
            );
            env.drive_main();
            let js_contents = env.get_contents("test.js");
            assert!(
                loose_match(
                    &js_contents,
                    "testLinkedSignal = linkedSignal({ ...(ngDevMode ? { debugName: \"testLinkedSignal\" } : /* istanbul ignore next */ {}), source: testSignal, computation: (src, prev) => src })"
                ),
                "{js_contents}"
            );
        }

        #[test]
        fn should_tree_shake_away_debug_info_if_in_prod_mode_for_linked_signal_with_a_computation_object()
        {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, linkedSignal} from '@angular/core';
              const computation = (src: any, prev: any) => src;

              const testSignal = signal(123);
              const testLinkedSignal = linkedSignal({
                source: testSignal,
                computation,
              });
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
            assert!(
                clean_newlines(&built).contains(
                    "testLinkedSignal = linkedSignal({ source: testSignal, computation })"
                ),
                "{built}"
            );
            assert!(!built.contains("ngDevMode"), "{built}");
            assert!(!built.contains("debugName"), "{built}");
        }

        #[test]
        fn should_not_tree_shake_away_debug_info_if_in_dev_mode_and_with_a_computation_object() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, linkedSignal} from '@angular/core';
              const computation = (src: any, prev: any) => src;

              const testSignal = signal(123);
              const testLinkedSignal = linkedSignal({
                source: testSignal,
                computation,
              });
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
            assert!(
                clean_newlines(&built).contains(
                    "testLinkedSignal = linkedSignal({ debugName: \"testLinkedSignal\", source: testSignal, computation })"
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
              import {signal, linkedSignal, Component} from '@angular/core';

              @Component({
                template: ''
              }) class MyComponent {
                testSignal = signal(123);
                testLinkedSignal = linkedSignal(() => this.testSignal());
              }
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
            assert!(!built.contains("debugName"), "{built}");
            assert!(
                loose_match(&built, "linkedSignal( () => this.testSignal() )"),
                "{built}"
            );
        }

        #[test]
        fn should_not_tree_shake_away_debug_info_if_in_dev_mode() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, linkedSignal, Component} from '@angular/core';

              @Component({
                template: ''
              }) class MyComponent {
                testSignal = signal(123);
                testLinkedSignal = linkedSignal(() => this.testSignal());
              }
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
            assert!(
                loose_match(
                    &built,
                    "linkedSignal( () => this.testSignal(), { debugName: \"testLinkedSignal\" } )"
                ),
                "{built}"
            );
        }

        #[test]
        fn should_insert_debug_info_into_linked_signal_function_that_already_has_custom_options() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, linkedSignal, Component} from '@angular/core';

              @Component({
                template: ''
              }) class MyComponent {
                testSignal = signal(123);
                testLinkedSignal = linkedSignal(() => this.testSignal(), { equal: () => true });
              }
            ",
            );
            env.drive_main();
            let js_contents = clean_newlines(&env.get_contents("test.js"));
            assert!(
                js_contents.contains(
                    "linkedSignal(() => this.testSignal(), { ...(ngDevMode ? { debugName: \"testLinkedSignal\" } : /* istanbul ignore next */ {}), equal: () => true })"
                ),
                "{js_contents}"
            );
        }

        #[test]
        fn should_tree_shake_away_debug_info_if_in_prod_mode_for_linked_signal_function_that_has_custom_options()
        {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, linkedSignal, Component} from '@angular/core';
              const equal = () => true;

              @Component({
                template: ''
              }) class MyComponent {
                testSignal = signal(123);
                testLinkedSignal = linkedSignal(() => this.testSignal(), { equal });
              }
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
            assert!(
                built.contains(
                    "this.testLinkedSignal = linkedSignal(() => this.testSignal(), { equal })"
                ),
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
              import {signal, linkedSignal, Component} from '@angular/core';
              const equal = () => true;

              @Component({
                template: ''
              }) class MyComponent {
                testSignal = signal(123);
                testLinkedSignal = linkedSignal(() => this.testSignal(), { equal });
              }
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
            assert!(
                clean_newlines(&built).contains(
                    "this.testLinkedSignal = linkedSignal(() => this.testSignal(), { debugName: \"testLinkedSignal\", equal });"
                ),
                "{built}"
            );
        }

        #[test]
        fn should_insert_debug_info_into_linked_signal_with_a_computation_object() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, linkedSignal, Component} from '@angular/core';

              @Component({
                template: ''
              }) class MyComponent {
                testSignal = signal(123);
                testLinkedSignal = linkedSignal({
                  source: this.testSignal,
                  computation: (src, prev) => src,
                });
              }
            ",
            );
            env.drive_main();
            let js_contents = env.get_contents("test.js");
            assert!(
                loose_match(
                    &js_contents,
                    "linkedSignal({ ...(ngDevMode ? { debugName: \"testLinkedSignal\" } : /* istanbul ignore next */ {}), source: this.testSignal, computation: (src, prev) => src })"
                ),
                "{js_contents}"
            );
        }

        #[test]
        fn should_tree_shake_away_debug_info_if_in_prod_mode_for_linked_signal_with_a_computation_object()
        {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, linkedSignal, Component} from '@angular/core';
              const computation = (src: any, prev: any) => src;

              @Component({
                template: ''
              }) class MyComponent {
                testSignal = signal(123);
                testLinkedSignal = linkedSignal({
                  source: this.testSignal,
                  computation,
                });
              }
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
            assert!(
                clean_newlines(&built).contains(
                    "this.testLinkedSignal = linkedSignal({ source: this.testSignal, computation })"
                ),
                "{built}"
            );
            assert!(!built.contains("ngDevMode"), "{built}");
            assert!(!built.contains("debugName"), "{built}");
        }

        #[test]
        fn should_not_tree_shake_away_debug_info_if_in_dev_mode_and_with_a_computation_object() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, linkedSignal, Component} from '@angular/core';
              const computation = (src: any, prev: any) => src;

              @Component({
                template: ''
              }) class MyComponent {
                testSignal = signal(123);
                testLinkedSignal = linkedSignal({
                  source: this.testSignal,
                  computation,
                });
              }
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
            assert!(
                clean_newlines(&built).contains(
                    "this.testLinkedSignal = linkedSignal({ debugName: \"testLinkedSignal\", source: this.testSignal, computation })"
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
              import {signal, linkedSignal, Component, WritableSignal, Signal} from '@angular/core';

              @Component({
                template: ''
              }) class MyComponent {
                testSignal: WritableSignal<number>;
                testLinkedSignal: Signal<number>;

                constructor() {
                  this.testSignal = signal(123);
                  this.testLinkedSignal = linkedSignal(() => this.testSignal());
                }
              }
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
            assert!(!built.contains("debugName"), "{built}");
            assert!(
                loose_match(&built, "linkedSignal( () => this.testSignal() )"),
                "{built}"
            );
        }

        #[test]
        fn should_not_tree_shake_away_debug_info_if_in_dev_mode() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, linkedSignal, Component, WritableSignal, Signal} from '@angular/core';

              @Component({
                template: ''
              }) class MyComponent {
                testSignal: WritableSignal<number>;
                testLinkedSignal: Signal<number>;

                constructor() {
                  this.testSignal = signal(123);
                  this.testLinkedSignal = linkedSignal(() => this.testSignal());
                }
              }
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
            assert!(
                loose_match(
                    &built,
                    "linkedSignal( () => this.testSignal(), { debugName: \"testLinkedSignal\" } )"
                ),
                "{built}"
            );
        }

        #[test]
        fn should_insert_debug_info_into_linked_signal_function_that_already_has_custom_options() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, linkedSignal, Component, WritableSignal, Signal} from '@angular/core';

              @Component({
                template: ''
              }) class MyComponent {
                testSignal: WritableSignal<number>;
                testLinkedSignal: Signal<number>;

                constructor() {
                  this.testSignal = signal(123);
                  this.testLinkedSignal = linkedSignal(() => this.testSignal(), { equal: () => true });
                }
              }
            ",
            );
            env.drive_main();
            let js_contents = clean_newlines(&env.get_contents("test.js"));
            assert!(
                js_contents.contains(
                    "linkedSignal(() => this.testSignal(), { ...(ngDevMode ? { debugName: \"testLinkedSignal\" } : /* istanbul ignore next */ {}), equal: () => true })"
                ),
                "{js_contents}"
            );
        }

        #[test]
        fn should_tree_shake_away_debug_info_if_in_prod_mode_for_linked_signal_function_that_has_custom_options()
        {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, linkedSignal, Component, WritableSignal, Signal} from '@angular/core';
              const equal = () => true;

              @Component({
                template: ''
              }) class MyComponent {
                testSignal: WritableSignal<number>;
                testLinkedSignal: Signal<number>;

                constructor() {
                  this.testSignal = signal(123);
                  this.testLinkedSignal = linkedSignal(() => this.testSignal(), { equal });
                }
              }
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
            assert!(
                built.contains(
                    "this.testLinkedSignal = linkedSignal(() => this.testSignal(), { equal })"
                ),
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
              import {signal, linkedSignal, Component, WritableSignal, Signal} from '@angular/core';
              const equal = () => true;

              @Component({
                template: ''
              }) class MyComponent {
                testSignal: WritableSignal<number>;
                testLinkedSignal: Signal<number>;

                constructor() {
                  this.testSignal = signal(123);
                  this.testLinkedSignal = linkedSignal(() => this.testSignal(), { equal });
                }
              }
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
            assert!(
                built.contains(
                    "this.testLinkedSignal = linkedSignal(() => this.testSignal(), { debugName: \"testLinkedSignal\", equal });"
                ),
                "{built}"
            );
        }

        #[test]
        fn should_insert_debug_info_into_linked_signal_with_a_computation_object() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, linkedSignal, Component, WritableSignal, Signal} from '@angular/core';

              @Component({
                template: ''
              }) class MyComponent {
                testSignal: WritableSignal<number>;
                testLinkedSignal: Signal<number>;

                constructor() {
                  this.testSignal = signal(123);
                  this.testLinkedSignal = linkedSignal({
                    source: this.testSignal,
                    computation: (src, prev) => src,
                  });
                }
              }
            ",
            );
            env.drive_main();
            let js_contents = env.get_contents("test.js");
            assert!(
                loose_match(
                    &js_contents,
                    "linkedSignal({ ...(ngDevMode ? { debugName: \"testLinkedSignal\" } : /* istanbul ignore next */ {}), source: this.testSignal, computation: (src, prev) => src })"
                ),
                "{js_contents}"
            );
        }

        #[test]
        fn should_tree_shake_away_debug_info_if_in_prod_mode_for_linked_signal_with_a_computation_object()
        {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, linkedSignal, Component, WritableSignal, Signal} from '@angular/core';

              const computation = (src: any, prev: any) => src;

              @Component({
                template: ''
              }) class MyComponent {
                testSignal: WritableSignal<number>;
                testLinkedSignal: Signal<number>;

                constructor() {
                  this.testSignal = signal(123);
                  this.testLinkedSignal = linkedSignal({
                    source: this.testSignal,
                    computation,
                  });
                }
              }
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
            assert!(
                clean_newlines(&built).contains(
                    "this.testLinkedSignal = linkedSignal({ source: this.testSignal, computation })"
                ),
                "{built}"
            );
            assert!(!built.contains("ngDevMode"), "{built}");
            assert!(!built.contains("debugName"), "{built}");
        }

        #[test]
        fn should_not_tree_shake_away_debug_info_if_in_dev_mode_and_with_a_computation_object() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {signal, linkedSignal, Component, WritableSignal, Signal} from '@angular/core';

              const computation = (src: any, prev: any) => src;

              @Component({
                template: ''
              }) class MyComponent {
                testSignal: WritableSignal<number>;
                testLinkedSignal: Signal<number>;

                constructor() {
                  this.testSignal = signal(123);
                  this.testLinkedSignal = linkedSignal({
                    source: this.testSignal,
                    computation,
                  });
                }
              }
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
            assert!(
                clean_newlines(&built).contains(
                    "this.testLinkedSignal = linkedSignal({ debugName: \"testLinkedSignal\", source: this.testSignal, computation })"
                ),
                "{built}"
            );
        }
    }
}

mod resource_tests {
    use super::*;

    #[test]
    fn should_not_insert_debug_info_into_resource_function_if_not_imported_from_angular_core() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            declare function resource(props: any): any;
            const testResource = resource({
              defaultValue: 'foo',
              loader: async () => 'bar',
            });
          ",
        );
        env.drive_main();
        let js_contents = env.get_contents("test.js");
        assert!(!js_contents.contains("debugName"), "{js_contents}");
    }

    #[test]
    fn should_insert_debug_info_into_resource_function_if_imported_from_angular_core() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {resource} from '@angular/core';
            const testResource = resource({
              defaultValue: 'foo',
              loader: async () => 'bar',
            });
          ",
        );
        env.drive_main();
        let js_contents = clean_newlines(&env.get_contents("test.js"));
        assert!(
            loose_match(
                &js_contents,
                "resource({ ...(ngDevMode ? { debugName: \"testResource\" } : /* istanbul ignore next */ {}), defaultValue: 'foo', loader: async () => 'bar' })"
            ) || loose_match(
                &js_contents,
                "resource({ ...(ngDevMode ? { debugName: \"testResource\" } : /* istanbul ignore next */ {}), defaultValue: \"foo\", loader: async () => \"bar\" })"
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
                r#"
              import {resource} from '@angular/core';
              const loader = async () => 'bar';
              const testResource = resource({
                defaultValue: "foo",
                loader,
              });
            "#,
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
            let flat = clean_newlines(&built);
            assert!(!flat.contains("debugName"), "{built}");
            assert!(
                flat.contains("testResource = resource({ defaultValue: \"foo\", loader })"),
                "{built}"
            );
        }

        #[test]
        fn should_not_tree_shake_away_debug_info_if_in_dev_mode() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {resource} from '@angular/core';
              const loader = async () => 'bar';
              const testResource = resource({
                defaultValue: 'foo',
                loader,
              });
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
            let flat = clean_newlines(&built);
            assert!(
                flat.contains(
                    "testResource = resource({ debugName: \"testResource\", defaultValue: \"foo\", loader })"
                ),
                "{built}"
            );
        }
    }

    mod property_declaration_case {
        use super::*;

        #[test]
        fn should_insert_debug_info_into_resource_function() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {resource, Component} from '@angular/core';

              @Component({
                template: ''
              }) class MyComponent {
                testResource = resource({
                  defaultValue: 'foo',
                  loader: async () => 'bar',
                });
              }",
            );
            env.drive_main();
            let js_contents = env.get_contents("test.js");
            assert!(
                loose_match(
                    &js_contents,
                    "resource({ ...(ngDevMode ? { debugName: \"testResource\" } : /* istanbul ignore next */ {}), defaultValue: 'foo', loader: async () => 'bar' })"
                ) || loose_match(
                    &js_contents,
                    "resource({ ...(ngDevMode ? { debugName: \"testResource\" } : /* istanbul ignore next */ {}), defaultValue: \"foo\", loader: async () => \"bar\" })"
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
              import {resource, Component} from '@angular/core';
              const loader = async () => 'bar';

              @Component({
                template: ''
              }) class MyComponent {
                testResource = resource({
                  defaultValue: 'foo',
                  loader,
                });
              }
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
            let flat = clean_newlines(&built);
            assert!(!flat.contains("debugName"), "{built}");
            assert!(
                flat.contains("testResource = resource({ defaultValue: \"foo\", loader })"),
                "{built}"
            );
        }

        #[test]
        fn should_not_tree_shake_away_debug_info_if_in_dev_mode() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {resource, Component} from '@angular/core';
              const loader = async () => 'bar';

              @Component({
                template: ''
              }) class MyComponent {
                testResource = resource({
                  defaultValue: 'foo',
                  loader,
                });
              }
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
            let flat = clean_newlines(&built);
            assert!(
                flat.contains(
                    "testResource = resource({ debugName: \"testResource\", defaultValue: \"foo\", loader })"
                ),
                "{built}"
            );
        }
    }

    mod property_assignment_case {
        use super::*;

        #[test]
        fn should_insert_debug_info_into_resource_function() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {resource, ResourceRef, Component} from '@angular/core';

              @Component({
                template: ''
              }) class MyComponent {
                testResource: ResourceRef<any>;
                constructor() {
                  this.testResource = resource({
                    defaultValue: 'foo',
                    loader: async () => 'bar',
                  });
                }
              }
            ",
            );
            env.drive_main();
            let js_contents = env.get_contents("test.js");
            assert!(
                loose_match(
                    &js_contents,
                    "resource({ ...(ngDevMode ? { debugName: \"testResource\" } : /* istanbul ignore next */ {}), defaultValue: 'foo', loader: async () => 'bar' })"
                ) || loose_match(
                    &js_contents,
                    "resource({ ...(ngDevMode ? { debugName: \"testResource\" } : /* istanbul ignore next */ {}), defaultValue: \"foo\", loader: async () => \"bar\" })"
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
            import {resource, ResourceRef, Component} from '@angular/core';
            const loader = async () => 'bar';

            @Component({
              template: ''
            }) class MyComponent {
              testResource: ResourceRef<any>;
              constructor() {
                this.testResource = resource({
                  defaultValue: 'foo',
                  loader,
                });
              }
            }
          ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
            let flat = clean_newlines(&built);
            assert!(!flat.contains("debugName"), "{built}");
            assert!(
                flat.contains("testResource = resource({ defaultValue: \"foo\", loader })"),
                "{built}"
            );
        }

        #[test]
        fn should_not_tree_shake_away_debug_info_if_in_dev_mode() {
            let env = setup();
            env.write(
                "test.ts",
                r"
            import {resource, ResourceRef, Component} from '@angular/core';
            const loader = async () => 'bar';

            @Component({
              template: ''
            }) class MyComponent {
              testResource: ResourceRef<any>;
              constructor() {
                this.testResource = resource({
                  defaultValue: 'foo',
                  loader,
                });
              }
            }
          ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
            let flat = clean_newlines(&built);
            assert!(
                flat.contains(
                    "testResource = resource({ debugName: \"testResource\", defaultValue: \"foo\", loader })"
                ),
                "{built}"
            );
        }
    }
}

mod http_resource_tests {
    use super::*;

    #[test]
    fn should_not_insert_debug_info_into_http_resource_function_if_not_imported_from_angular_core()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
            declare function httpResource(props: any): any;
            const testResource = httpResource(() => '/api');
          ",
        );
        env.drive_main();
        let js_contents = env.get_contents("test.js");
        assert!(!js_contents.contains("debugName"), "{js_contents}");
    }

    #[test]
    fn should_insert_debug_info_into_http_resource_function_if_imported_from_angular_core() {
        let env = setup();
        env.write(
            "test.ts",
            r"
            import {httpResource} from '@angular/common/http';
            const testHttpResource = httpResource(() => '/api');
          ",
        );
        env.drive_main();
        let js_contents = env.get_contents("test.js");
        assert!(
            loose_match(
                &js_contents,
                "httpResource(() => '/api', /* @ts-ignore */ ...(ngDevMode ? [{ debugName: \"testHttpResource\" }] : /* istanbul ignore next */ []))"
            ) || loose_match(
                &js_contents,
                "httpResource(() => \"/api\", /* @ts-ignore */ ...(ngDevMode ? [{ debugName: \"testHttpResource\" }] : /* istanbul ignore next */ []))"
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
              import {httpResource} from '@angular/common/http';
              const testHttpResource = httpResource(() => '/api');
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
            assert!(!built.contains("debugName"), "{built}");
            assert!(
                loose_match(&built, "testHttpResource = httpResource( () => \"/api\" )"),
                "{built}"
            );
        }

        #[test]
        fn should_not_tree_shake_away_debug_info_if_in_dev_mode() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {httpResource} from '@angular/common/http';
              const testHttpResource = httpResource(() => '/api');
            ",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
            assert!(
                loose_match(
                    &built,
                    "testHttpResource = httpResource( () => \"/api\", { debugName: \"testHttpResource\" } )"
                ),
                "{built}"
            );
        }
    }

    mod property_declaration_case {
        use super::*;

        #[test]
        fn should_insert_debug_info_into_http_resource_function() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {Component} from '@angular/core';
              import {httpResource} from '@angular/common/http';

              @Component({
                template: ''
              }) class MyComponent {
                testHttpResource = httpResource(() => '/api');
              }",
            );
            env.drive_main();
            let js_contents = env.get_contents("test.js");
            assert!(
                loose_match(
                    &js_contents,
                    "httpResource(() => '/api', /* @ts-ignore */ ...(ngDevMode ? [{ debugName: \"testHttpResource\" }] : /* istanbul ignore next */ []))"
                ) || loose_match(
                    &js_contents,
                    "httpResource(() => \"/api\", /* @ts-ignore */ ...(ngDevMode ? [{ debugName: \"testHttpResource\" }] : /* istanbul ignore next */ []))"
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
              import {Component} from '@angular/core';
              import {httpResource} from '@angular/common/http';

              @Component({
                template: ''
              }) class MyComponent {
                testHttpResource = httpResource(() => '/api');
              }",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
            assert!(!built.contains("debugName"), "{built}");
            assert!(
                loose_match(&built, "testHttpResource = httpResource( () => \"/api\" )"),
                "{built}"
            );
        }

        #[test]
        fn should_not_tree_shake_away_debug_info_if_in_dev_mode() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {Component} from '@angular/core';
              import {httpResource} from '@angular/common/http';

              @Component({
                template: ''
              }) class MyComponent {
                testHttpResource = httpResource(() => '/api');
              }",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
            assert!(
                loose_match(
                    &built,
                    "testHttpResource = httpResource( () => \"/api\", { debugName: \"testHttpResource\" } )"
                ),
                "{built}"
            );
        }
    }

    mod property_assignment_case {
        use super::*;

        #[test]
        fn should_insert_debug_info_into_http_resource_function() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {Component} from '@angular/core';
              import {httpResource, HttpResourceRef} from '@angular/common/http';

              @Component({
                template: ''
              }) class MyComponent {
                testHttpResource: HttpResourceRef<any>;
                constructor() {
                  this.testHttpResource = httpResource(() => '/api');
                }
              }",
            );
            env.drive_main();
            let js_contents = env.get_contents("test.js");
            assert!(
                loose_match(
                    &js_contents,
                    "httpResource(() => '/api', /* @ts-ignore */ ...(ngDevMode ? [{ debugName: \"testHttpResource\" }] : /* istanbul ignore next */ []))"
                ) || loose_match(
                    &js_contents,
                    "httpResource(() => \"/api\", /* @ts-ignore */ ...(ngDevMode ? [{ debugName: \"testHttpResource\" }] : /* istanbul ignore next */ []))"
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
              import {Component} from '@angular/core';
              import {httpResource, HttpResourceRef} from '@angular/common/http';

              @Component({
                template: ''
              }) class MyComponent {
                testHttpResource: HttpResourceRef<any>;
                constructor() {
                  this.testHttpResource = httpResource(() => '/api');
                }
              }",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), false);
            assert!(!built.contains("debugName"), "{built}");
            assert!(
                loose_match(&built, "testHttpResource = httpResource( () => \"/api\" )"),
                "{built}"
            );
        }

        #[test]
        fn should_not_tree_shake_away_debug_info_if_in_dev_mode() {
            let env = setup();
            env.write(
                "test.ts",
                r"
              import {Component} from '@angular/core';
              import {httpResource, HttpResourceRef} from '@angular/common/http';

              @Component({
                template: ''
              }) class MyComponent {
                testHttpResource: HttpResourceRef<any>;
                constructor() {
                  this.testHttpResource = httpResource(() => '/api');
                }
              }",
            );
            env.drive_main();
            let built = minify_with_ng_dev_mode(&env.get_contents("test.js"), true);
            assert!(
                loose_match(
                    &built,
                    "testHttpResource = httpResource( () => \"/api\", { debugName: \"testHttpResource\" } )"
                ),
                "{built}"
            );
        }
    }
}
