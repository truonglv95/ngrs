//! 1:1 Rust port of `_submodules/angular/packages/compiler-cli/test/ngtsc/authoring_queries_spec.ts` (23 tests).

use serde_json::json;

use crate::test_env::{NgtscTestEnvironment, TestEnvOptions, collapse_ws, extract_message};

fn setup_env() -> NgtscTestEnvironment {
    let env = NgtscTestEnvironment::setup(TestEnvOptions::with_fake_common());
    env.tsconfig(json!({ "strictTemplates": true }));
    env
}

#[test]
fn should_handle_a_basic_view_child() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component, viewChild} from '@angular/core';

        @Component({selector: 'test', template: ''})
        export class TestDir {
          el = viewChild('myLocator');
        }
      ",
    );
    env.drive_main();

    let js = env.get_contents("test.js");
    assert!(js.contains("i0.ɵɵviewQuerySignal(ctx.el, _c0, 5);"), "js:\n{js}");
    assert!(js.contains("i0.ɵɵqueryAdvance();"), "js:\n{js}");
}

#[test]
fn should_support_view_child_with_read_options() {
    let env = setup_env();
    env.write("other-file.ts", "export class X {}");
    env.write(
        "test.ts",
        r"
        import {Component, viewChild} from '@angular/core';
        import * as fromOtherFile from './other-file';

        class X {}

        @Component({selector: 'test', template: ''})
        export class TestDir {
          el = viewChild('myLocator', {read: X});
          el2 = viewChild('myLocator', {read: fromOtherFile.X});
        }
      ",
    );
    env.drive_main();

    let js = env.get_contents("test.js");
    assert!(
        js.contains("i0.ɵɵviewQuerySignal(ctx.el, _c0, 5, X)(ctx.el2, _c0, 5, fromOtherFile.X);"),
        "js:\n{js}"
    );
    assert!(js.contains("i0.ɵɵqueryAdvance(2);"), "js:\n{js}");
}

#[test]
fn should_support_view_child_with_read_pointing_to_an_expression_with_a_generic() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component, viewChild, ElementRef} from '@angular/core';

        @Component({selector: 'test', template: ''})
        export class TestDir {
          el = viewChild('myLocator', {read: ElementRef<HTMLElement>});
        }
      ",
    );
    env.drive_main();

    let js = env.get_contents("test.js");
    assert!(
        js.contains("i0.ɵɵviewQuerySignal(ctx.el, _c0, 5, ElementRef);")
            || js.contains("i0.ɵɵviewQuerySignal(ctx.el, _c0, 5, (ElementRef));"),
        "js:\n{js}"
    );
    assert!(js.contains("i0.ɵɵqueryAdvance();"), "js:\n{js}");
}

#[test]
fn should_support_view_child_with_read_pointing_to_a_parenthesized_expression() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component, viewChild, ElementRef} from '@angular/core';

        @Component({selector: 'test', template: ''})
        export class TestDir {
          el = viewChild('myLocator', {read: ((((ElementRef))))});
        }
      ",
    );
    env.drive_main();

    let js = env.get_contents("test.js");
    assert!(
        js.contains("i0.ɵɵviewQuerySignal(ctx.el, _c0, 5, ElementRef);")
            || js.contains("i0.ɵɵviewQuerySignal(ctx.el, _c0, 5, ((((ElementRef)))));"),
        "js:\n{js}"
    );
    assert!(js.contains("i0.ɵɵqueryAdvance();"), "js:\n{js}");
}

#[test]
fn should_support_view_child_with_read_pointing_to_an_as_expression() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component, viewChild, ElementRef} from '@angular/core';

        @Component({selector: 'test', template: ''})
        export class TestDir {
          el = viewChild('myLocator', {read: ElementRef as any});
        }
      ",
    );
    env.drive_main();

    let js = env.get_contents("test.js");
    assert!(
        js.contains("i0.ɵɵviewQuerySignal(ctx.el, _c0, 5, ElementRef);"),
        "js:\n{js}"
    );
    assert!(js.contains("i0.ɵɵqueryAdvance();"), "js:\n{js}");
}

#[test]
fn should_handle_a_basic_view_children() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component, viewChildren} from '@angular/core';

        @Component({selector: 'test', template: ''})
        export class TestDir {
          el = viewChildren('myLocator');
        }
      ",
    );
    env.drive_main();

    let js = env.get_contents("test.js");
    assert!(js.contains("i0.ɵɵviewQuerySignal(ctx.el, _c0, 5);"), "js:\n{js}");
    assert!(js.contains("i0.ɵɵqueryAdvance();"), "js:\n{js}");
}

#[test]
fn should_handle_a_basic_content_child() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component, contentChild} from '@angular/core';

        @Component({selector: 'test', template: ''})
        export class TestDir {
          el = contentChild('myLocator');
        }
      ",
    );
    env.drive_main();

    let js = env.get_contents("test.js");
    assert!(
        js.contains("i0.ɵɵcontentQuerySignal(dirIndex, ctx.el, _c0, 5);"),
        "js:\n{js}"
    );
    assert!(js.contains("i0.ɵɵqueryAdvance();"), "js:\n{js}");
}

#[test]
fn should_handle_a_basic_content_children() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component, contentChildren} from '@angular/core';

        @Component({selector: 'test', template: ''})
        export class TestDir {
          el = contentChildren('myLocator');
        }
      ",
    );
    env.drive_main();

    let js = env.get_contents("test.js");
    assert!(
        js.contains("i0.ɵɵcontentQuerySignal(dirIndex, ctx.el, _c0, 4);"),
        "js:\n{js}"
    );
    assert!(js.contains("i0.ɵɵqueryAdvance();"), "js:\n{js}");
}

mod diagnostics {
    use super::*;

    #[test]
    fn should_report_an_error_when_used_with_query_decorator() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
        import {Component, viewChild, ViewChild} from '@angular/core';

        @Component({selector: 'test', template: ''})
        export class TestDir {
          @ViewChild('myLocator') el = viewChild('myLocator');
        }
      ",
        );
        let diagnostics = env.drive_diagnostics();
        assert_eq!(diagnostics.len(), 1, "diagnostics: {diagnostics:#?}");
        assert_eq!(
            extract_message(&diagnostics[0]),
            "Using @ViewChild with a signal-based query is not allowed."
        );
    }

    #[test]
    fn should_report_an_error_when_used_on_a_static_field() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
        import {Component, viewChild} from '@angular/core';

        @Component({selector: 'test', template: ''})
        export class TestDir {
          static el = viewChild('myLocator');
        }
      ",
        );
        let diagnostics = env.drive_diagnostics();
        assert_eq!(diagnostics.len(), 1, "diagnostics: {diagnostics:#?}");
        assert_eq!(
            extract_message(&diagnostics[0]),
            "Query is incorrectly declared on a static class member."
        );
    }

    #[test]
    fn should_report_an_error_when_declared_in_directive_metadata() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
        import {Directive, ViewChild, viewChild} from '@angular/core';

        @Directive({
          selector: 'test',
          queries: {
            el: new ViewChild('myLocator'),
          },
        })
        export class TestDir {
          el = viewChild('myLocator');
        }
      ",
        );
        let diagnostics = env.drive_diagnostics();
        assert_eq!(diagnostics.len(), 1, "diagnostics: {diagnostics:#?}");
        assert_eq!(
            extract_message(&diagnostics[0]),
            r#"Query is declared multiple times. "@Directive" declares a query for the same property."#
        );
    }

    #[test]
    fn should_report_an_error_when_declared_in_component_metadata() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
        import {Component, ViewChild, viewChild} from '@angular/core';

        @Component({
          selector: 'test',
          template: '',
          queries: {
            el: new ViewChild('myLocator'),
          },
        })
        export class TestComp {
          el = viewChild('myLocator');
        }
      ",
        );
        let diagnostics = env.drive_diagnostics();
        assert_eq!(diagnostics.len(), 1, "diagnostics: {diagnostics:#?}");
        assert_eq!(
            extract_message(&diagnostics[0]),
            r#"Query is declared multiple times. "@Component" declares a query for the same property."#
        );
    }

    #[test]
    fn should_report_an_error_when_a_signal_based_query_function_is_used_in_metadata() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Component, viewChild} from '@angular/core';

          @Component({
            selector: 'test',
            template: '',
            queries: {
              // @ts-ignore
              el: new viewChild('myLocator'),
            },
          })
          export class TestComp {}
        ",
        );

        let diagnostics = env.drive_diagnostics();
        assert_eq!(diagnostics.len(), 1, "diagnostics: {diagnostics:#?}");
        assert_eq!(
            extract_message(&diagnostics[0]),
            "Decorator query metadata must be an instance of a query type"
        );
    }

    #[test]
    fn should_report_an_error_when_read_option_is_complex() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Directive, viewChild} from '@angular/core';

          @Directive({
            selector: 'test',
          })
          export class TestDir {
            something = null!;
            el = viewChild('myLocator', {read: this.something});
          }
        ",
        );
        let diagnostics = env.drive_diagnostics();
        assert_eq!(diagnostics.len(), 1, "diagnostics: {diagnostics:#?}");
        assert_eq!(
            extract_message(&diagnostics[0]),
            r#"Query "read" option expected a literal class reference."#
        );
    }

    #[test]
    fn should_error_when_a_query_is_declared_using_an_es_private_field() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Directive, viewChild} from '@angular/core';

          @Directive({
            selector: 'test',
          })
          export class TestDir {
            #el = viewChild('myLocator');
          }
        ",
        );
        let diagnostics = env.drive_diagnostics();
        assert_eq!(diagnostics.len(), 1, "diagnostics: {diagnostics:#?}");
        assert!(
            diagnostics[0]
                .flatten_message()
                .contains(r#"Cannot use "viewChild" on a class member that is declared as ES private."#),
            "actual: {}",
            diagnostics[0].flatten_message()
        );
    }

    #[test]
    fn should_allow_query_is_declared_on_a_private_field() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Directive, viewChild} from '@angular/core';

          @Directive({
            selector: 'test',
          })
          export class TestDir {
            private el = viewChild('myLocator');
          }
        ",
        );
        let diagnostics = env.drive_diagnostics();
        assert_eq!(diagnostics.len(), 0, "diagnostics: {diagnostics:#?}");
    }

    #[test]
    fn should_allow_query_is_declared_on_a_protected_field() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Directive, viewChild} from '@angular/core';

          @Directive({
            selector: 'test',
          })
          export class TestDir {
            protected el = viewChild('myLocator');
          }
        ",
        );
        let diagnostics = env.drive_diagnostics();
        assert_eq!(diagnostics.len(), 0, "diagnostics: {diagnostics:#?}");
    }

    #[test]
    fn should_capture_a_view_child_query_in_the_set_class_metadata_call() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
            import {Component, viewChild} from '@angular/core';

            @Component({selector: 'test', template: ''})
            export class TestDir {
              el = viewChild('myLocator');
            }
          ",
        );
        env.drive_main();

        let js = collapse_ws(&env.get_contents("test.js"));
        assert!(js.contains(r#"import * as i0 from "@angular/core";"#), "js:\n{js}");
        let normalized = js.replace('\'', "\"");
        assert!(
            normalized.contains(
                r#"i0.ɵsetClassMetadata(TestDir, [{ type: Component, args: [{ selector: "test", template: "" }] }], null, { el: [{ type: i0.ViewChild, args: ["myLocator", { isSignal: true }] }] });"#
            ),
            "js:\n{js}"
        );
    }

    #[test]
    fn should_capture_a_view_children_query_in_the_set_class_metadata_call() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
            import {Component, viewChildren} from '@angular/core';

            @Component({selector: 'test', template: ''})
            export class TestDir {
              el = viewChildren('myLocator');
            }
          ",
        );
        env.drive_main();

        let js = collapse_ws(&env.get_contents("test.js"));
        assert!(js.contains(r#"import * as i0 from "@angular/core";"#), "js:\n{js}");
        let normalized = js.replace('\'', "\"");
        assert!(
            normalized.contains(
                r#"i0.ɵsetClassMetadata(TestDir, [{ type: Component, args: [{ selector: "test", template: "" }] }], null, { el: [{ type: i0.ViewChildren, args: ["myLocator", { isSignal: true }] }] });"#
            ),
            "js:\n{js}"
        );
    }

    #[test]
    fn should_capture_a_content_child_query_in_the_set_class_metadata_call() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
            import {Component, contentChild} from '@angular/core';

            @Component({selector: 'test', template: ''})
            export class TestDir {
              el = contentChild('myLocator');
            }
          ",
        );
        env.drive_main();

        let js = collapse_ws(&env.get_contents("test.js"));
        assert!(js.contains(r#"import * as i0 from "@angular/core";"#), "js:\n{js}");
        let normalized = js.replace('\'', "\"");
        assert!(
            normalized.contains(
                r#"i0.ɵsetClassMetadata(TestDir, [{ type: Component, args: [{ selector: "test", template: "" }] }], null, { el: [{ type: i0.ContentChild, args: ["myLocator", { isSignal: true }] }] });"#
            ),
            "js:\n{js}"
        );
    }

    #[test]
    fn should_capture_a_content_children_query_in_the_set_class_metadata_call() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
            import {Component, contentChildren} from '@angular/core';

            @Component({selector: 'test', template: ''})
            export class TestDir {
              el = contentChildren('myLocator');
            }
          ",
        );
        env.drive_main();

        let js = collapse_ws(&env.get_contents("test.js"));
        assert!(js.contains(r#"import * as i0 from "@angular/core";"#), "js:\n{js}");
        let normalized = js.replace('\'', "\"");
        assert!(
            normalized.contains(
                r#"i0.ɵsetClassMetadata(TestDir, [{ type: Component, args: [{ selector: "test", template: "" }] }], null, { el: [{ type: i0.ContentChildren, args: ["myLocator", { isSignal: true }] }] });"#
            ),
            "js:\n{js}"
        );
    }

    #[test]
    fn should_capture_a_query_with_options_in_a_set_class_metadata_call() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
            import {Component, viewChild, ElementRef} from '@angular/core';

            @Component({selector: 'test', template: ''})
            export class TestDir {
              el = viewChild('myLocator', {read: ElementRef});
            }
          ",
        );
        env.drive_main();

        let js = collapse_ws(&env.get_contents("test.js"));
        assert!(js.contains(r#"import * as i0 from "@angular/core";"#), "js:\n{js}");
        let normalized = js.replace('\'', "\"");
        assert!(
            normalized.contains(
                r#"i0.ɵsetClassMetadata(TestDir, [{ type: Component, args: [{ selector: "test", template: "" }] }], null, { el: [{ type: i0.ViewChild, args: ["myLocator", Object.assign({ read: ElementRef }, { isSignal: true })] }] });"#
            ),
            "js:\n{js}"
        );
    }

    #[test]
    fn should_wrap_reference_in_query_as_a_forward_ref_in_the_set_class_metadata_call() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
            import {Component, Directive, viewChild} from '@angular/core';

            @Component({selector: 'test', template: ''})
            export class TestDir {
              el = viewChild(Dep);
            }

            @Directive({selector: '[dep]'})
            export class Dep {}
          ",
        );
        env.drive_main();

        let js = collapse_ws(&env.get_contents("test.js"));
        assert!(js.contains(r#"import * as i0 from "@angular/core";"#), "js:\n{js}");
        let normalized = js.replace('\'', "\"");
        assert!(
            normalized.contains(
                r#"i0.ɵsetClassMetadata(TestDir, [{ type: Component, args: [{ selector: "test", template: "" }] }], null, { el: [{ type: i0.ViewChild, args: [i0.forwardRef(() => Dep), { isSignal: true }] }] });"#
            ),
            "js:\n{js}"
        );
    }
}
