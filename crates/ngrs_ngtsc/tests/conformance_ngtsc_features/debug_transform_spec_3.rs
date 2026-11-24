//! 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/debug_transform_spec.ts`
//! — Part 3 of 3 (`linkedSignal`, `resource`, `httpResource` — 46 `it(...)` cases, lines 2392–3552).

use serde_json::json;

use crate::test_env::{
    NgtscTestEnvironment, TestEnvOptions, clean_newlines, loose_match, minify_with_ng_dev_mode,
};

fn setup() -> NgtscTestEnvironment {
    let env = NgtscTestEnvironment::setup(TestEnvOptions::with_fake_common());
    env.tsconfig_with_ts_options(json!({}), json!({"target": "es2018"}));
    env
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
