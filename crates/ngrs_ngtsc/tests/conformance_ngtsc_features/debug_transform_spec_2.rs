//! 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/debug_transform_spec.ts`
//! — Part 2 of 3 (`viewChild`, `viewChildren`, `contentChild`, `contentChildren`, `effect`,
//! `afterRenderEffect` — 51 `it(...)` cases, lines 1235–2390).

use serde_json::json;

use crate::test_env::{
    NgtscTestEnvironment, TestEnvOptions, clean_newlines, loose_match, minify_with_ng_dev_mode,
};

fn setup() -> NgtscTestEnvironment {
    let env = NgtscTestEnvironment::setup(TestEnvOptions::with_fake_common());
    env.tsconfig_with_ts_options(json!({}), json!({"target": "es2018"}));
    env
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
