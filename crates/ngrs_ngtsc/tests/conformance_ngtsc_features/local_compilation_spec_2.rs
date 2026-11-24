//! 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/local_compilation_spec.ts`
//! — Part 2 of 2 (remaining 37 `it(...)` cases, lines 1377–2720).

use ngrs_ngtsc::diagnostics::{ErrorCode, ng_error_code};
use serde_json::{Value as JsonValue, json};

use crate::test_env::{NgtscTestEnvironment, TestEnvOptions, clean_newlines, extract_message};

fn setup() -> NgtscTestEnvironment {
    let env = NgtscTestEnvironment::setup(TestEnvOptions::default());
    tsconfig(&env, json!({}));
    env
}

fn tsconfig(env: &NgtscTestEnvironment, extra_opts: JsonValue) {
    let mut ng_opts = serde_json::Map::new();
    ng_opts.insert("compilationMode".to_owned(), json!("experimental-local"));
    if let JsonValue::Object(map) = extra_opts {
        for (k, v) in map {
            ng_opts.insert(k, v);
        }
    }
    env.tsconfig(JsonValue::Object(ng_opts));
}

mod constructor_injection_part_2 {
    use super::*;

    #[test]
    fn should_generate_invalid_factory_for_injectable_when_token_is_an_interface() {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Injectable} from '@angular/core';

          interface MyService {a:string}

          @Injectable()
          export class MainService {
            constructor(
              private myService: MyService,
              ) {}
          }
          ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains(
                "MainService.ɵfac = function MainService_Factory(__ngFactoryType__) { i0.ɵɵinvalidFactory(); };"
            ),
            "{js_contents}"
        );
    }

    #[test]
    fn should_generate_invalid_factory_for_directive_without_selector_type_parameter_types_are_used_as_token()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Directive} from '@angular/core';

          @Directive()
          export class MyDirective<S> {
            constructor(
              private myService: S,
              ) {}
          }
          ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains(
                "MyDirective.ɵfac = function MyDirective_Factory(__ngFactoryType__) { i0.ɵɵinvalidFactory(); };"
            ),
            "{js_contents}"
        );
    }

    #[test]
    fn should_generate_invalid_factory_for_directive_without_selector_when_token_is_imported_as_type()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Directive} from '@angular/core';
          import {type MyService} from './somewhere';

          @Directive()
          export class MyDirective {
            constructor(
              private myService: MyService,
              ) {}
          }
          ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains(
                "MyDirective.ɵfac = function MyDirective_Factory(__ngFactoryType__) { i0.ɵɵinvalidFactory(); };"
            ),
            "{js_contents}"
        );
    }

    #[test]
    fn should_generate_invalid_factory_for_directive_without_selector_when_token_is_a_type() {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Directive} from '@angular/core';

          type MyService = {a:string};

          @Directive()
          export class MyDirective {
            constructor(
              private myService: MyService,
              ) {}
          }
          ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains(
                "MyDirective.ɵfac = function MyDirective_Factory(__ngFactoryType__) { i0.ɵɵinvalidFactory(); };"
            ),
            "{js_contents}"
        );
    }

    #[test]
    fn should_generate_invalid_factory_for_directive_without_selector_when_token_is_an_interface() {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Directive} from '@angular/core';

          interface MyService {a:string}

          @Directive()
          export class MyDirective {
            constructor(
              private myService: MyService,
              ) {}
          }
          ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains(
                "MyDirective.ɵfac = function MyDirective_Factory(__ngFactoryType__) { i0.ɵɵinvalidFactory(); };"
            ),
            "{js_contents}"
        );
    }

    #[test]
    fn should_guard_unresolvable_constructor_parameter_types_in_class_metadata() {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Directive, Optional} from '@angular/core';
          import {SomeService1} from './some-where1'
          import SomeService2 from './some-where2'

          @Directive({
            selector: '[main]',
          })
          export class MainDirective {
            constructor(
              private someService1: SomeService1,
              @Optional() private someService2: SomeService2,
              ) {}
          }
          ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");
        let flat = clean_newlines(&js_contents);

        assert!(
            js_contents.contains("/* @ts-ignore */\n")
                && (flat.contains("() => [{ /* @ts-ignore */ type: SomeService1 }, { /* @ts-ignore */ type: SomeService2, decorators: [{ type: Optional }] }], null)")
                    || flat.contains("() => [{ /* @ts-ignore */ type: i1.SomeService1 }, { /* @ts-ignore */ type: SomeService2, decorators: [{ type: Optional }] }], null)")),
            "{js_contents}"
        );
    }

    #[test]
    fn should_not_guard_constructor_parameter_types_that_are_known_to_exist_at_runtime() {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Directive} from '@angular/core';

          export class SomeService {}

          @Directive({
            selector: '[main]',
          })
          export class MainDirective {
            constructor(private someService: SomeService) {}
          }
          ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains("() => [{ type: SomeService }], null)"),
            "{js_contents}"
        );
    }
}

mod local_compilation_unresolved_const_errors {
    use super::*;

    #[test]
    fn should_show_correct_error_message_when_using_an_external_symbol_for_component_template() {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Component} from '@angular/core';
          import {ExternalString} from './some-where';

          @Component({
            template: ExternalString,
          })
          export class Main {
          }
          ",
        );

        let errors = env.drive_diagnostics();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(
            errors[0].code,
            ng_error_code(ErrorCode::LocalCompilationUnresolvedConst)
        );
        assert_eq!(errors[0].length, Some(14));
        assert!(errors[0].related_information.is_empty());
        assert_eq!(
            errors[0].flatten_message(),
            "Unresolved identifier found for @Component.template field! Did you import this identifier from a file outside of the compilation unit? This is not allowed when Angular compiler runs in local mode. Possible solutions: 1) Move the declaration into a file within the compilation unit, 2) Inline the template, 3) Move the template into a separate .html file and include it using @Component.templateUrl"
        );
    }

    #[test]
    fn should_show_correct_error_message_when_using_an_external_symbol_for_component_styles_array()
    {
        let env = setup();
        env.write(
            "test.ts",
            r#"
          import {Component} from '@angular/core';
          import {ExternalString} from './some-where';

          const InternalStyle = "p{color:blue}";

          @Component({
            styles: [InternalStyle, ExternalString],
            template: '',
          })
          export class Main {
          }
          "#,
        );

        let errors = env.drive_diagnostics();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(
            errors[0].code,
            ng_error_code(ErrorCode::LocalCompilationUnresolvedConst)
        );
        assert_eq!(errors[0].length, Some(14));
        assert!(errors[0].related_information.is_empty());
        assert_eq!(
            errors[0].flatten_message(),
            "Unresolved identifier found for @Component.styles field! Did you import this identifier from a file outside of the compilation unit? This is not allowed when Angular compiler runs in local mode. Possible solutions: 1) Move the declarations into a file within the compilation unit, 2) Inline the styles, 3) Move the styles into separate files and include it using @Component.styleUrls"
        );
    }

    #[test]
    fn should_show_correct_error_message_when_using_an_external_symbol_for_component_styles() {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Component} from '@angular/core';
          import {ExternalString} from './some-where';

          @Component({
            styles: ExternalString,
            template: '',

          })
          export class Main {
          }
          ",
        );

        let errors = env.drive_diagnostics();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(
            errors[0].code,
            ng_error_code(ErrorCode::LocalCompilationUnresolvedConst)
        );
        assert_eq!(errors[0].length, Some(14));
        assert!(errors[0].related_information.is_empty());
        assert_eq!(
            errors[0].flatten_message(),
            "Unresolved identifier found for @Component.styles field! Did you import this identifier from a file outside of the compilation unit? This is not allowed when Angular compiler runs in local mode. Possible solutions: 1) Move the declarations into a file within the compilation unit, 2) Inline the styles, 3) Move the styles into separate files and include it using @Component.styleUrls"
        );
    }

    #[test]
    fn should_show_correct_error_message_when_using_an_external_symbol_for_component_selector() {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Component} from '@angular/core';
          import {ExternalString} from './some-where';

          @Component({
            selector: ExternalString,
            template: '',

          })
          export class Main {
          }
          ",
        );

        let errors = env.drive_diagnostics();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(
            errors[0].code,
            ng_error_code(ErrorCode::LocalCompilationUnresolvedConst)
        );
        assert_eq!(errors[0].length, Some(14));
        assert!(errors[0].related_information.is_empty());
        assert_eq!(
            errors[0].flatten_message(),
            "Unresolved identifier found for @Component.selector field! Did you import this identifier from a file outside of the compilation unit? This is not allowed when Angular compiler runs in local mode. Possible solutions: 1) Move the declarations into a file within the compilation unit, 2) Inline the selector"
        );
    }

    #[test]
    fn should_show_correct_error_message_when_using_an_external_symbol_for_component_host_listener_event_name_argument()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Component, HostListener} from '@angular/core';
          import {ExternalString} from './some-where';

          @Component({
            template: '',
          })
          export class Main {
            @HostListener(ExternalString, ['$event'])
            handle() {}
          }
          ",
        );

        let errors = env.drive_diagnostics();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(
            errors[0].code,
            ng_error_code(ErrorCode::LocalCompilationUnresolvedConst)
        );
        assert_eq!(errors[0].length, Some(14));
        assert!(errors[0].related_information.is_empty());
        assert_eq!(
            errors[0].flatten_message(),
            "Unresolved identifier found for @HostListener's event name argument! Did you import this identifier from a file outside of the compilation unit? This is not allowed when Angular compiler runs in local mode. Possible solutions: 1) Move the declaration into a file within the compilation unit, 2) Inline the argument"
        );
    }

    #[test]
    fn should_show_correct_error_message_when_using_an_external_symbol_for_directive_host_listener_event_name_argument()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Directive, HostListener} from '@angular/core';
          import {ExternalString} from './some-where';

          @Directive({selector: '[test]'})
          export class Main {
            @HostListener(ExternalString, ['$event'])
            handle() {}
          }
          ",
        );

        let errors = env.drive_diagnostics();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(
            errors[0].code,
            ng_error_code(ErrorCode::LocalCompilationUnresolvedConst)
        );
        assert_eq!(errors[0].length, Some(14));
        assert!(errors[0].related_information.is_empty());
        assert_eq!(
            errors[0].flatten_message(),
            "Unresolved identifier found for @HostListener's event name argument! Did you import this identifier from a file outside of the compilation unit? This is not allowed when Angular compiler runs in local mode. Possible solutions: 1) Move the declaration into a file within the compilation unit, 2) Inline the argument"
        );
    }

    #[test]
    fn should_show_correct_error_message_when_using_an_external_symbol_for_component_host_binding_argument()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Component, HostBinding} from '@angular/core';
          import {ExternalString} from './some-where';

          @Component({template: ''})
          export class Main {
            @HostBinding(ExternalString) id = 'some thing';
          }
          ",
        );

        let errors = env.drive_diagnostics();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(
            errors[0].code,
            ng_error_code(ErrorCode::LocalCompilationUnresolvedConst)
        );
        assert_eq!(errors[0].length, Some(14));
        assert!(errors[0].related_information.is_empty());
        assert_eq!(
            errors[0].flatten_message(),
            "Unresolved identifier found for @HostBinding's argument! Did you import this identifier from a file outside of the compilation unit? This is not allowed when Angular compiler runs in local mode. Possible solutions: 1) Move the declaration into a file within the compilation unit, 2) Inline the argument"
        );
    }

    #[test]
    fn should_show_correct_error_message_when_using_an_external_symbol_for_directive_host_binding_argument()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Directive, HostBinding} from '@angular/core';
          import {ExternalString} from './some-where';

          @Directive({selector: '[test]'})
          export class Main {
            @HostBinding(ExternalString) id = 'some thing';
          }
          ",
        );

        let errors = env.drive_diagnostics();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(
            errors[0].code,
            ng_error_code(ErrorCode::LocalCompilationUnresolvedConst)
        );
        assert_eq!(errors[0].length, Some(14));
        assert!(errors[0].related_information.is_empty());
        assert_eq!(
            errors[0].flatten_message(),
            "Unresolved identifier found for @HostBinding's argument! Did you import this identifier from a file outside of the compilation unit? This is not allowed when Angular compiler runs in local mode. Possible solutions: 1) Move the declaration into a file within the compilation unit, 2) Inline the argument"
        );
    }

    #[test]
    fn should_show_correct_error_message_when_using_an_external_symbol_for_directive_export_as_argument()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Directive} from '@angular/core';
          import {ExternalString} from './some-where';

          @Directive({selector: '[test]', exportAs: ExternalString})
          export class Main {}
          ",
        );

        let errors = env.drive_diagnostics();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(
            errors[0].code,
            ng_error_code(ErrorCode::LocalCompilationUnresolvedConst)
        );
        assert_eq!(errors[0].length, Some(14));
        assert!(errors[0].related_information.is_empty());
        assert_eq!(
            errors[0].flatten_message(),
            "Unresolved identifier found for exportAs field! Did you import this identifier from a file outside of the compilation unit? This is not allowed when Angular compiler runs in local mode. Possible solutions: 1) Move the declarations into a file within the compilation unit, 2) Inline the selector"
        );
    }
}

mod ng_module_bootstrap_def {
    use super::*;

    #[test]
    fn should_include_the_bootstrap_definition_in_set_ng_module_scope_instead_of_define_ng_module()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
        import {NgModule} from '@angular/core';
        import {App} from './some-where';

        @NgModule({
          declarations: [App],
          bootstrap: [App],
        })
        export class AppModule {
        }
        ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains("AppModule.ɵmod = /*@__PURE__*/ i0.ɵɵdefineNgModule({ type: AppModule });"),
            "{js_contents}"
        );
        assert!(
            js_contents.contains("ɵɵsetNgModuleScope(AppModule, { declarations: [App], bootstrap: [App] }); })();"),
            "{js_contents}"
        );
    }

    #[test]
    fn should_include_no_bootstrap_definition_in_set_ng_module_scope_if_the_ng_module_has_no_bootstrap_field()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
        import {NgModule} from '@angular/core';
        import {App} from './some-where';

        @NgModule({
          declarations: [App],
        })
        export class AppModule {
        }
        ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains("AppModule.ɵmod = /*@__PURE__*/ i0.ɵɵdefineNgModule({ type: AppModule });"),
            "{js_contents}"
        );
        assert!(
            js_contents.contains("ɵɵsetNgModuleScope(AppModule, { declarations: [App] }); })();"),
            "{js_contents}"
        );
    }
}

mod host_directives {
    use super::*;

    #[test]
    fn should_generate_component_host_directives_definition_without_input_and_output() {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Directive, Component} from '@angular/core';
          import {ExternalDirective} from 'some_where';
          import * as n from 'some_where2';

          @Directive({standalone: true})
          export class LocalDirective {
          }

          @Component({
            selector: 'my-comp',
            template: '',
            hostDirectives: [ExternalDirective, n.ExternalDirective, LocalDirective],
            standalone: false,
          })
          export class MyComp {}
        ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains("features: [i0.ɵɵHostDirectivesFeature([ExternalDirective, n.ExternalDirective, LocalDirective])]")
                || js_contents.contains("features: [i0.ɵɵHostDirectivesFeature([ExternalDirective, i1.ExternalDirective, LocalDirective])]")
                || js_contents.contains("features: [i0.ɵɵHostDirectivesFeature([ExternalDirective, i2.ExternalDirective, LocalDirective])]"),
            "{js_contents}"
        );
    }

    #[test]
    fn should_generate_component_host_directives_definition_for_externally_imported_directives_with_input_and_output()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Directive, Component} from '@angular/core';
          import {HostDir} from 'some_where';

          @Component({
            selector: 'my-comp',
            template: '',
            hostDirectives: [{
              directive: HostDir,
              inputs: ['value', 'color: colorAlias'],
              outputs: ['opened', 'closed: closedAlias'],
            }],
            standalone: false,
          })
          export class MyComp {}
        ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains(
                "features: [i0.ɵɵHostDirectivesFeature([{ directive: HostDir, inputs: [\"value\", \"value\", \"color\", \"colorAlias\"], outputs: [\"opened\", \"opened\", \"closed\", \"closedAlias\"] }])]"
            ),
            "{js_contents}"
        );
    }

    #[test]
    fn should_generate_component_host_directives_definition_for_local_directives_with_input_and_output()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Directive, Component} from '@angular/core';

          @Directive()
          export class LocalDirective {
          }

          @Component({
            selector: 'my-comp',
            template: '',
            hostDirectives: [{
              directive: LocalDirective,
              inputs: ['value', 'color: colorAlias'],
              outputs: ['opened', 'closed: closedAlias'],
            }],
            standalone: false,
          })
          export class MyComp {}
        ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains(
                "features: [i0.ɵɵHostDirectivesFeature([{ directive: LocalDirective, inputs: [\"value\", \"value\", \"color\", \"colorAlias\"], outputs: [\"opened\", \"opened\", \"closed\", \"closedAlias\"] }])]"
            ),
            "{js_contents}"
        );
    }

    #[test]
    fn should_generate_directive_host_directives_definitions() {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Directive, Component} from '@angular/core';
          import {ExternalDirective} from 'some_where';

          @Directive({hostDirectives: [ExternalDirective]})
          export class LocalDirective {}

          @Directive({hostDirectives: [LocalDirective]})
          export class LocalDirective2 {}
        ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains(
                "ɵɵdefineDirective({ type: LocalDirective, features: [i0.ɵɵHostDirectivesFeature([ExternalDirective])] });"
            ),
            "{js_contents}"
        );
        assert!(
            js_contents.contains(
                "ɵɵdefineDirective({ type: LocalDirective2, features: [i0.ɵɵHostDirectivesFeature([LocalDirective])] });"
            ),
            "{js_contents}"
        );
    }

    #[test]
    fn should_generate_host_directives_definition_with_forward_references_of_local_directives() {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Component, Directive, forwardRef, Input} from '@angular/core';

          @Component({
            selector: 'my-component',
            template: '',
            hostDirectives: [forwardRef(() => DirectiveB)],
            standalone: false,
          })
          export class MyComponent {
          }

          @Directive({
            hostDirectives: [{directive: forwardRef(() => DirectiveA), inputs: ['value']}],
          })
          export class DirectiveB {
          }

          @Directive({standalone: true})
          export class DirectiveA {
            @Input() value: any;
          }
        ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");
        let flat = clean_newlines(&js_contents);

        assert!(
            flat.contains("features: [i0.ɵɵHostDirectivesFeature(function () { return [DirectiveB]; })]"),
            "{js_contents}"
        );
        assert!(
            flat.contains("features: [i0.ɵɵHostDirectivesFeature(function () { return [{ directive: DirectiveA, inputs: [\"value\", \"value\"] }]; })]"),
            "{js_contents}"
        );
    }

    #[test]
    fn should_produce_fatal_diagnostics_for_host_directives_with_forward_references_of_externally_imported_directive()
    {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Component, Directive, forwardRef} from '@angular/core';
          import {ExternalDirective} from 'some_where';

          @Component({
            selector: 'my-component',
            template: '',
            hostDirectives: [forwardRef(() => ExternalDirective)]
            //hostDirectives: [ExternalDirective]
          })
          export class MyComponent {
          }
        ",
        );

        let messages = env.drive_diagnostics();
        assert!(!messages.is_empty(), "Expected diagnostics");
        assert_eq!(
            messages[0].code,
            ng_error_code(ErrorCode::LocalCompilationUnsupportedExpression)
        );
        assert_eq!(
            extract_message(&messages[0]),
            "In local compilation mode, host directive cannot be an expression. Use an identifier instead"
        );
    }
}

mod input_transform {
    use super::*;

    #[test]
    fn should_generate_input_info_for_transform_function_imported_externally_using_name() {
        let env = setup();
        env.write(
            "test.ts",
            r"
        import {Component, NgModule, Input} from '@angular/core';
        import {externalFunc} from './some_where';

        @Component({
          template: '<span>{{x}}</span>',
        })
        export class Main {
          @Input({transform: externalFunc})
          x: string = '';
        }
     ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains("inputs: { x: [2, \"x\", \"x\", externalFunc] }"),
            "{js_contents}"
        );
    }

    #[test]
    fn should_generate_input_info_for_transform_function_imported_externally_using_namespace() {
        let env = setup();
        env.write(
            "test.ts",
            r"
        import {Component, NgModule, Input} from '@angular/core';
        import * as n from './some_where';

        @Component({
          template: '<span>{{x}}</span>',
        })
        export class Main {
          @Input({transform: n.externalFunc})
          x: string = '';
        }
     ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains("inputs: { x: [2, \"x\", \"x\", n.externalFunc] }"),
            "{js_contents}"
        );
    }

    #[test]
    fn should_generate_input_info_for_transform_function_defined_locally() {
        let env = setup();
        env.write(
            "test.ts",
            r"
        import {Component, NgModule, Input} from '@angular/core';

        @Component({
          template: '<span>{{x}}</span>',
        })
        export class Main {
          @Input({transform: localFunc})
          x: string = '';
        }

        function localFunc(value: string) {
          return value;
        }
     ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains("inputs: { x: [2, \"x\", \"x\", localFunc] }"),
            "{js_contents}"
        );
    }

    #[test]
    fn should_generate_input_info_for_inline_transform_function() {
        let env = setup();
        env.write(
            "test.ts",
            r"
        import {Component, NgModule, Input} from '@angular/core';

        @Component({
          template: '<span>{{x}}</span>',
        })
        export class Main {
          @Input({transform: (v: string) => v + 'TRANSFORMED!'})
          x: string = '';
        }
     ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains("inputs: { x: [2, \"x\", \"x\", (v) => v + 'TRANSFORMED!'] }")
                || js_contents
                    .contains("inputs: { x: [2, \"x\", \"x\", (v) => v + \"TRANSFORMED!\"] }"),
            "{js_contents}"
        );
    }

    #[test]
    fn should_not_check_inline_function_param_type() {
        let env = setup();
        env.write(
            "test.ts",
            r"
        import {Component, NgModule, Input} from '@angular/core';

        @Component({
          template: '<span>{{x}}</span>',
        })
        export class Main {
          @Input({transform: v => v + 'TRANSFORMED!'})
          x: string = '';
        }
     ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains("inputs: { x: [2, \"x\", \"x\", v => v + 'TRANSFORMED!'] }")
                || js_contents
                    .contains("inputs: { x: [2, \"x\", \"x\", v => v + \"TRANSFORMED!\"] }")
                || js_contents
                    .contains("inputs: { x: [2, \"x\", \"x\", (v) => v + 'TRANSFORMED!'] }")
                || js_contents
                    .contains("inputs: { x: [2, \"x\", \"x\", (v) => v + \"TRANSFORMED!\"] }"),
            "{js_contents}"
        );
    }
}

mod defer_local {
    use super::*;

    fn setup_defer() -> NgtscTestEnvironment {
        let env = NgtscTestEnvironment::setup(TestEnvOptions::default());
        tsconfig(&env, json!({"onlyExplicitDeferDependencyImports": true}));
        env
    }

    #[test]
    fn should_handle_component_deferred_imports_field() {
        let env = setup_defer();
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
            deferredImports: { block1: [DeferredCmpA], block2: [DeferredCmpB] },
            template: `
              @defer (name block1) {
                <deferred-cmp-a />
              }
              @defer (name block2) {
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
        let flat = clean_newlines(&js_contents);

        assert!(
            flat.contains("const AppCmp_Defer_1_DepsFn = () => [import(\"./deferred-a\").then((m) => m.DeferredCmpA)];")
                || flat.contains("const AppCmp_Defer_1_DepsFn = () => [import(\"./deferred-a\").then(m => m.DeferredCmpA)];")
                || flat.contains("const AppCmp_Defer_1_DepsFn = () => [ /* @ts-ignore */ import(\"./deferred-a\").then((m) => m.DeferredCmpA) ];")
                || flat.contains("const AppCmp_Defer_1_DepsFn = () => [/* @ts-ignore */ import(\"./deferred-a\").then(m => m.DeferredCmpA)];"),
            "{js_contents}"
        );
        assert!(
            flat.contains("const AppCmp_Defer_4_DepsFn = () => [import(\"./deferred-b\").then((m) => m.DeferredCmpB)];")
                || flat.contains("const AppCmp_Defer_4_DepsFn = () => [import(\"./deferred-b\").then(m => m.DeferredCmpB)];")
                || flat.contains("const AppCmp_Defer_4_DepsFn = () => [ /* @ts-ignore */ import(\"./deferred-b\").then((m) => m.DeferredCmpB) ];")
                || flat.contains("const AppCmp_Defer_4_DepsFn = () => [/* @ts-ignore */ import(\"./deferred-b\").then(m => m.DeferredCmpB)];"),
            "{js_contents}"
        );
        assert!(!js_contents.contains("from './deferred-a'") && !js_contents.contains("from \"./deferred-a\""), "{js_contents}");
        assert!(!js_contents.contains("from './deferred-b'") && !js_contents.contains("from \"./deferred-b\""), "{js_contents}");
        assert!(js_contents.contains("ɵɵdefer(1, 0, AppCmp_Defer_1_DepsFn);"), "{js_contents}");
        assert!(js_contents.contains("ɵɵdefer(4, 3, AppCmp_Defer_4_DepsFn);"), "{js_contents}");
        assert!(flat.contains("ɵsetClassMetadataAsync(AppCmp,"), "{js_contents}");
        assert!(flat.contains("(DeferredCmpA, DeferredCmpB) => {"), "{js_contents}");
    }

    #[test]
    fn should_handle_component_imports_field() {
        let env = setup_defer();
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
            imports: [DeferredCmpA],
            template: `
              @defer {
                <deferred-cmp-a />
              }
            `,
          })
          export class AppCmp {
          }
        ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");

        assert!(
            js_contents.contains("from './deferred-a'") || js_contents.contains("from \"./deferred-a\""),
            "{js_contents}"
        );
        assert!(js_contents.contains("ɵɵdefer(1, 0);"), "{js_contents}");
        assert!(js_contents.contains("ɵsetClassMetadata(AppCmp,"), "{js_contents}");
    }

    #[test]
    fn should_handle_defer_blocks_that_rely_on_deps_from_deferred_imports_and_imports() {
        let env = setup_defer();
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
        let flat = clean_newlines(&js_contents);

        assert!(flat.contains("AppCmp_Defer_1_DepsFn") && flat.contains("import(\"./deferred-a\")"), "{js_contents}");
        assert!(flat.contains("AppCmp_Defer_4_DepsFn") && flat.contains("import(\"./deferred-b\")"), "{js_contents}");
        assert!(!js_contents.contains("from './deferred-a'") && !js_contents.contains("from \"./deferred-a\""), "{js_contents}");
        assert!(!js_contents.contains("from './deferred-b'") && !js_contents.contains("from \"./deferred-b\""), "{js_contents}");
        assert!(js_contents.contains("from './eager-a';") || js_contents.contains("from \"./eager-a\";"), "{js_contents}");
        assert!(js_contents.contains("ɵɵdefer(1, 0, AppCmp_Defer_1_DepsFn);"), "{js_contents}");
        assert!(js_contents.contains("ɵɵdefer(4, 3, AppCmp_Defer_4_DepsFn);"), "{js_contents}");
        assert!(flat.contains("ɵsetClassMetadataAsync(AppCmp,"), "{js_contents}");
    }

    #[test]
    fn should_support_importing_multiple_deferrable_deps_from_a_single_file_and_use_them_within_component_deferrable_imports_field()
    {
        let env = setup_defer();
        env.write(
            "deferred-deps.ts",
            r"
              import {Component} from '@angular/core';

              @Component({
                selector: 'deferred-cmp-a',
                template: 'DeferredCmpA contents',
              })
              export class DeferredCmpA {
              }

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
              import {DeferredCmpA, DeferredCmpB} from './deferred-deps';

              @Component({
                deferredImports: { block1: [DeferredCmpA] },
                template: `
                  @defer (name block1) {
                    <deferred-cmp-a />
                  }
                `,
              })
              export class AppCmpA {}

              @Component({
                deferredImports: { block1: [DeferredCmpB] },
                template: `
                  @defer (name block1) {
                    <deferred-cmp-b />
                  }
                `,
              })
              export class AppCmpB {}
            ",
        );

        env.drive_main();
        let js_contents = env.get_contents("test.js");
        let flat = clean_newlines(&js_contents);

        assert!(flat.contains("AppCmpA_Defer_1_DepsFn") && flat.contains("m.DeferredCmpA"), "{js_contents}");
        assert!(flat.contains("AppCmpB_Defer_1_DepsFn") && flat.contains("m.DeferredCmpB"), "{js_contents}");
        assert!(!js_contents.contains("from './deferred-deps'") && !js_contents.contains("from \"./deferred-deps\""), "{js_contents}");
        assert!(js_contents.contains("ɵɵdefer(1, 0, AppCmpA_Defer_1_DepsFn)"), "{js_contents}");
        assert!(js_contents.contains("ɵɵdefer(1, 0, AppCmpB_Defer_1_DepsFn)"), "{js_contents}");
        assert!(flat.contains("ɵsetClassMetadataAsync(AppCmpA,"), "{js_contents}");
        assert!(flat.contains("ɵsetClassMetadataAsync(AppCmpB,"), "{js_contents}");
    }

    #[test]
    fn should_produce_a_diagnostic_in_case_imports_with_symbols_used_in_deferred_imports_can_not_be_removed()
    {
        let env = setup_defer();
        env.write(
            "deferred-deps.ts",
            r"
              import {Component} from '@angular/core';

              @Component({
                selector: 'deferred-cmp-a',
                template: 'DeferredCmpA contents',
              })
              export class DeferredCmpA {
              }

              @Component({
                selector: 'deferred-cmp-b',
                template: 'DeferredCmpB contents',
              })
              export class DeferredCmpB {
              }

              export function utilityFn() {}
            ",
        );
        env.write(
            "test.ts",
            r"
              import {Component} from '@angular/core';
              import {DeferredCmpA, DeferredCmpB, utilityFn} from './deferred-deps';

              @Component({
                deferredImports: { block1: [DeferredCmpA] },
                template: `
                  @defer (name block1) {
                    <deferred-cmp-a />
                  }
                `,
              })
              export class AppCmpA {
                ngOnInit() {
                  utilityFn();
                }
              }

              @Component({
                deferredImports: { block1: [DeferredCmpB] },
                template: `
                  @defer (name block1) {
                    <deferred-cmp-b />
                  }
                `,
              })
              export class AppCmpB {}

              @Component({
                template: 'Component without any dependencies'
              })
              export class ComponentWithoutDeps {}
            ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 2, "{diags:?}");
        for d in &diags {
            assert_eq!(
                d.code,
                ng_error_code(ErrorCode::DeferredDependencyImportedEagerly)
            );
            assert!(
                d.flatten_message().contains(
                    "This import contains symbols that are used both inside and outside of the `@Component.deferredImports` fields in the file."
                ),
                "{}",
                d.flatten_message()
            );
        }
    }
}

mod custom_decorator {
    use super::*;

    #[test]
    fn should_produce_diagnostic_for_each_custom_decorator() {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Component} from '@angular/core';
          import {customDecorator1, customDecorator2} from './some-where';

          @customDecorator1('hello')
          @Component({
            template: ExternalString,
          })
          @customDecorator2
          export class Main {
          }
          ",
        );

        let errors = env.drive_diagnostics();
        assert_eq!(errors.len(), 2, "{errors:?}");
        assert_eq!(errors[0].code, ng_error_code(ErrorCode::DecoratorUnexpected));
        assert_eq!(errors[1].code, ng_error_code(ErrorCode::DecoratorUnexpected));
        assert!(
            errors[0]
                .flatten_message()
                .contains("In local compilation mode, Angular does not support custom decorators")
        );
        assert!(
            errors[1]
                .flatten_message()
                .contains("In local compilation mode, Angular does not support custom decorators")
        );
    }
}

mod template_diagnostics {
    use super::*;

    #[test]
    fn should_show_correct_error_message_for_syntactic_template_errors_case_of_inline_template() {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Component} from '@angular/core';

          @Component({
            template: '<span Hello! </span>',
          })
          export class Main {
          }
          ",
        );

        let errors = env.drive_diagnostics();
        assert!(!errors.is_empty(), "Expected template parse error");
        assert_eq!(errors[0].code, ng_error_code(ErrorCode::TemplateParseError));
        assert!(
            errors[0]
                .flatten_message()
                .contains("Opening tag \"span\" not terminated"),
            "{}",
            errors[0].flatten_message()
        );
    }

    #[test]
    fn should_show_correct_error_message_for_syntactic_template_errors_case_of_external_template() {
        let env = setup();
        env.write(
            "test.ts",
            r"
          import {Component} from '@angular/core';

          @Component({
            templateUrl: 'test.ng.html',
          })
          export class Main {
          }
          ",
        );
        env.write(
            "test.ng.html",
            r"
          <span Hello! </span>
          ",
        );

        let errors = env.drive_diagnostics();
        assert!(!errors.is_empty(), "Expected template parse error");
        assert_eq!(errors[0].code, ng_error_code(ErrorCode::TemplateParseError));
        assert!(
            errors[0]
                .flatten_message()
                .contains("Opening tag \"span\" not terminated"),
            "{}",
            errors[0].flatten_message()
        );
    }
}
