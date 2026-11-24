//! 1:1 Rust port of `_submodules/angular/packages/compiler-cli/test/ngtsc/authoring_diagnostics_spec.ts` (20 tests).

use serde_json::json;

use crate::test_env::{NgtscTestEnvironment, TestEnvOptions, extract_message};

fn setup_env() -> NgtscTestEnvironment {
    let env = NgtscTestEnvironment::setup(TestEnvOptions::with_fake_common());
    env.tsconfig(json!({ "strictTemplates": true }));
    env
}

#[test]
fn should_report_when_an_initializer_function_is_used_outside_of_an_initializer() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component, input} from '@angular/core';

        function myInput() {
          return input();
        }

        @Component({template: ''})
        export class TestDir {
          inp = myInput();
        }
      ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert!(
        extract_message(&diags[0]).contains(
            "Unsupported call to the input function. This function can only be called in the initializer of a class member"
        ),
        "actual: {}",
        extract_message(&diags[0])
    );
}

#[test]
fn should_report_when_a_required_initializer_function_is_used_outside_of_an_initializer() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component, input} from '@angular/core';

        function myInput() {
          return input.required<boolean>();
        }

        @Component({template: ''})
        export class TestDir {
          inp = myInput();
        }
      ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert!(
        extract_message(&diags[0]).contains(
            "Unsupported call to the input.required function. This function can only be called in the initializer of a class member"
        ),
        "actual: {}",
        extract_message(&diags[0])
    );
}

#[test]
fn should_report_when_an_aliased_initializer_function_is_used_outside_of_an_initializer() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component, input as notInput} from '@angular/core';

        function myInput() {
          return notInput();
        }

        @Component({template: ''})
        export class TestDir {
          inp = myInput();
        }
      ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert!(
        extract_message(&diags[0]).contains(
            "Unsupported call to the input function. This function can only be called in the initializer of a class member"
        ),
        "actual: {}",
        extract_message(&diags[0])
    );
}

#[test]
fn should_report_when_an_initializer_function_accessed_through_a_namespace_import_is_used_outside_of_an_initializer()
 {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
            import * as ng from '@angular/core';

            function myInput() {
              return ng.input();
            }

            @ng.Component({template: ''})
            export class TestDir {
              inp = myInput();
            }
          ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert!(
        extract_message(&diags[0]).contains(
            "Unsupported call to the input function. This function can only be called in the initializer of a class member"
        ),
        "actual: {}",
        extract_message(&diags[0])
    );
}

#[test]
fn should_report_when_an_initializer_function_is_used_outside_of_an_initializer_in_a_file_that_does_not_have_any_decorated_classes()
 {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
            import {input} from '@angular/core';

            export function myInput() {
              return input();
            }
          ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert!(
        extract_message(&diags[0]).contains(
            "Unsupported call to the input function. This function can only be called in the initializer of a class member"
        ),
        "actual: {}",
        extract_message(&diags[0])
    );
}

#[test]
fn should_report_when_an_initializer_function_is_used_in_a_constructor() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component, input} from '@angular/core';

        @Component({template: ''})
        export class TestDir {
          inp: any;

          constructor() {
            this.inp = input();
          }
        }
      ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert!(
        extract_message(&diags[0]).contains(
            "Unsupported call to the input function. This function can only be called in the initializer of a class member"
        ),
        "actual: {}",
        extract_message(&diags[0])
    );
}

#[test]
fn should_report_when_an_initializer_function_is_an_indirect_descendant_of_the_initializer() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component, input} from '@angular/core';

        @Component({template: ''})
        export class TestDir {
          inp = (() => {
            return input();
          })();
        }
      ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert!(
        extract_message(&diags[0]).contains(
            "Unsupported call to the input function. This function can only be called in the initializer of a class member"
        ),
        "actual: {}",
        extract_message(&diags[0])
    );
}

#[test]
fn should_not_report_a_correct_usage_of_an_initializer_api() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component, input} from '@angular/core';

        @Component({template: ''})
        export class TestDir {
          inp = input();
        }
      ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0, "diags: {diags:#?}");
}

#[test]
fn should_not_report_if_an_initializer_function_is_wrapped_in_a_parenthesized_expression() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
            import {Component, input} from '@angular/core';

            @Component({template: ''})
            export class TestDir {
              inp = (input());
              inp2 = (((((((((input())))))))));
            }
          ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0, "diags: {diags:#?}");
}

#[test]
fn should_not_report_if_an_initializer_function_is_wrapped_in_an_as_expression() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component, input} from '@angular/core';

        @Component({template: ''})
        export class TestDir {
          inp = input() as any;
          inp2 = input() as unknown as any as {};
        }
      ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0, "diags: {diags:#?}");
}

#[test]
fn should_report_initializer_function_being_used_in_an_undecorated_class() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {input} from '@angular/core';

        export class Test {
          inp = input();
        }
      ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert!(
        extract_message(&diags[0]).contains(
            "Unsupported call to the input function. This function can only be used as the initializer of a property on a @Component or @Directive class."
        ),
        "actual: {}",
        extract_message(&diags[0])
    );
}

#[test]
fn should_report_initializer_function_being_used_in_an_unsupported_angular_class() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {input, Pipe} from '@angular/core';

        @Pipe({name: 'test'})
        export class Test {
          inp = input();
        }
      ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "diags: {diags:#?}");
    assert!(
        extract_message(&diags[0]).contains(
            "Unsupported call to the input function. This function can only be used as the initializer of a property on a @Component or @Directive class."
        ),
        "actual: {}",
        extract_message(&diags[0])
    );
}

mod required_initializer_functions_validation {
    use super::*;

    #[test]
    fn should_report_required_input_being_used_as_property_initialized() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
        import {input, Component} from '@angular/core';

        function foobar(x:any) {}

        @Component({template: ``})
        export class Test {
          reqInp = input.required<string>();
          reqInp2 = input.required<boolean>();
          smthg = this.reqInp();
          smthg2 = foobar(this.reqInp2());
        }
      ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 2, "diags: {diags:#?}");
        assert!(extract_message(&diags[0]).contains("`reqInp` is a required `input`"));
        assert!(extract_message(&diags[1]).contains("`reqInp2` is a required `input`"));
    }

    #[test]
    fn should_report_required_input_being_invoked_inside_a_constructor() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
        import {input, Component} from '@angular/core';

        function foobar(x:any) {}

        @Component({template: ``})
        export class Test {
          reqInp = input.required<string>();
          reqInp2 = input.required<boolean>();

          constructor() {
            const smthg = this.reqInp();
            const smthg2 = foobar(this.reqInp2());
          }
        }
      ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 2, "diags: {diags:#?}");
        assert!(extract_message(&diags[0]).contains("`reqInp` is a required `input`"));
        assert!(extract_message(&diags[1]).contains("`reqInp2` is a required `input`"));
    }

    #[test]
    fn should_report_required_model_being_used_as_property_initialized() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
        import {model, Component} from '@angular/core';

        @Component({template: ``})
        export class Test {
          reqModel = model.required<string>();
          smthg = this.reqModel();
        }
      ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert!(extract_message(&diags[0]).contains("`reqModel` is a required `model`"));
    }

    #[test]
    fn should_report_required_model_being_invoked_in_a_constructor_despite_being_set_before_hand() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
        import {model, Component} from '@angular/core';

        @Component({template: ``})
        export class Test {
          reqModel = model.required<string>();
          constructor() {
            this.reqModel.set('foobar');
            const smthg = this.reqModel();
          }
        }
      ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert!(extract_message(&diags[0]).contains("`reqModel` is a required `model`"));
    }

    #[test]
    fn should_report_required_view_child_being_used_as_property_initialized() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
        import {viewChild, Component} from '@angular/core';

        @Component({template: ``})
        export class Test {
          reqChild = viewChild.required('someRef');
          smthg = this.reqChild();
        }
      ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert!(extract_message(&diags[0]).contains("`reqChild` is a required `viewChild`"));
    }

    #[test]
    fn should_not_report_required_input_being_invoked_inside_an_effect_or_a_computed() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
        import {input, Component, effect, computed} from '@angular/core';

        function foobar(x:any) {}

        @Component({template: ``})
        export class Test {
          reqInp = input.required<string>();
          reqInp2 = input.required<boolean>();
          _ = effect(() => { this.reqInp(); foobar(this.reqInp2()); });
          __ = effect(function(this: Test) { this.reqInp(); foobar(this.reqInp2()); });
          comp = computed(() => this.reqInp());

          constructor() {
            effect(() => { this.reqInp(); foobar(this.reqInp2()); });
          }
        }
      ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 0, "diags: {diags:#?}");
    }

    #[test]
    fn should_not_report_non_required_input_being_invoked_in_constructors_or_in_property_initialization()
     {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
        import {input, Component, effect, computed} from '@angular/core';

        function foobar(x:any) {}

        @Component({template: ``})
        export class Test {
          reqInp = input<string>('');
          reqInp2 = input<boolean>(true);
          smthg = this.reqInp();
          smthg2 = foobar(this.reqInp2());

          constructor() {
            const smthg = this.reqInp();
            const smthg2 = foobar(this.reqInp2());
          }
        }
      ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 0, "diags: {diags:#?}");
    }

    #[test]
    fn should_not_report_non_invocations_of_required_inputs() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
        import {input, Component, effect, computed} from '@angular/core';
        import {toObservable} from '@angular/core/rxjs-interop';


        @Component({template: ``})
        export class Test {
          reqInp = input.required<string>();
          obs$ = toObservable(this.reqInp);

          constructor() {
            const obs$ = toObservable(this.reqInp);
          }
        }
      ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 0, "diags: {diags:#?}");
    }
}
