//! 1:1 port of `@angular/compiler-cli/test/ngtsc/ngtsc_spec.ts` (Part 3: lines 3781-4760).

use ngrs_ngtsc::diagnostics::{ErrorCode, ng_error_code};
use serde_json::json;

use crate::env::{NgtscTestEnvironment, get_diagnostic_source_code, Regex};

fn setup_env() -> NgtscTestEnvironment {
    let mut env = NgtscTestEnvironment::setup();
    env.tsconfig_default();
    env
}

#[test]
fn invalid_injectables_strict_should_error_if_used_with_no_arguments() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "test.ts",
        r#"
            import {Injectable} from '@angular/core';

            @Injectable()
            export class Test {
              constructor(private notInjectable: string) {}
            }
          "#,
    );

    let errors = env.drive_diagnostics();
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(
        Regex::new(r"No suitable injection token for parameter 'notInjectable' of class 'Test'\.[\s\S]*Consider using the @Inject decorator to specify an injection token\.")
            .unwrap()
            .is_match(&errors[0].flatten_message()),
        "{:#?}",
        errors[0].flatten_message()
    );
    assert_eq!(errors[0].related_information.len(), 1);
    assert_eq!(
        errors[0].related_information[0].message_text,
        "This type is not supported as injection token."
    );
}

#[test]
fn invalid_injectables_strict_should_error_if_used_with_an_argument() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "test.ts",
        r#"
            import {Injectable} from '@angular/core';

            @Injectable({providedIn: 'root'})
            export class Test {
              constructor(private notInjectable: string) {}
            }
          "#,
    );

    let errors = env.drive_diagnostics();
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(
        Regex::new(r"No suitable injection token for parameter 'notInjectable' of class 'Test'\.[\s\S]*Consider using the @Inject decorator to specify an injection token\.")
            .unwrap()
            .is_match(&errors[0].flatten_message()),
        "{:#?}",
        errors[0].flatten_message()
    );
    assert_eq!(errors[0].related_information.len(), 1);
    assert_eq!(
        errors[0].related_information[0].message_text,
        "This type is not supported as injection token."
    );
}

#[test]
fn invalid_injectables_strict_should_error_when_using_a_symbol_from_a_type_only_import_clause() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write("types.ts", "export class TypeOnly {}");
    env.write(
        "test.ts",
        r#"
              import {Injectable} from '@angular/core';
              import type {TypeOnly} from './types';

              @Injectable()
              export class MyService {
                constructor(param: TypeOnly) {}
              }
            "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "{diags:#?}");
    assert!(
        Regex::new(r"No suitable injection token for parameter 'param' of class 'MyService'\.[\s\S]*Consider changing the type-only import to a regular import, or use the @Inject decorator to specify an injection token\.")
            .unwrap()
            .is_match(&diags[0].flatten_message()),
        "{}",
        diags[0].flatten_message()
    );
    assert_eq!(diags[0].related_information.len(), 2);
    assert_eq!(
        diags[0].related_information[0].message_text,
        "This type is imported using a type-only import, which prevents it from being usable as an injection token."
    );
    assert_eq!(
        diags[0].related_information[1].message_text,
        "The type-only import occurs here."
    );
}

#[test]
fn invalid_injectables_strict_should_error_when_using_a_symbol_from_a_type_only_import_specifier() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write("types.ts", "export class TypeOnly {}");
    env.write(
        "test.ts",
        r#"
                import {Injectable} from '@angular/core';
                import {type TypeOnly} from './types';

                @Injectable()
                export class MyService {
                  constructor(param: TypeOnly) {}
                }
              "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "{diags:#?}");
    assert!(
        Regex::new(r"No suitable injection token for parameter 'param' of class 'MyService'\.[\s\S]*Consider changing the type-only import to a regular import, or use the @Inject decorator to specify an injection token\.")
            .unwrap()
            .is_match(&diags[0].flatten_message()),
        "{}",
        diags[0].flatten_message()
    );
    assert_eq!(diags[0].related_information.len(), 2);
    assert_eq!(
        diags[0].related_information[0].message_text,
        "This type is imported using a type-only import, which prevents it from being usable as an injection token."
    );
    assert_eq!(
        diags[0].related_information[1].message_text,
        "The type-only import occurs here."
    );
}

#[test]
fn invalid_injectables_strict_should_error_when_using_a_primitive_type_as_injection_token() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "test.ts",
        r#"
             import {Injectable} from '@angular/core';

             @Injectable()
             export class MyService {
               constructor(param: string) {}
             }
          "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "{diags:#?}");
    assert_eq!(diags[0].related_information.len(), 1);
    assert_eq!(
        diags[0].related_information[0].message_text,
        "This type is not supported as injection token."
    );
}

#[test]
fn invalid_injectables_strict_should_error_when_using_a_union_type_as_injection_token() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "test.ts",
        r#"
             import {Injectable} from '@angular/core';

             export class ClassA {}
             export class ClassB {}

             @Injectable()
             export class MyService {
               constructor(param: ClassA|ClassB) {}
             }
          "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "{diags:#?}");
    assert_eq!(diags[0].related_information.len(), 1);
    assert_eq!(
        diags[0].related_information[0].message_text,
        "This type is not supported as injection token."
    );
}

#[test]
fn invalid_injectables_strict_should_error_when_using_an_interface_as_injection_token() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "test.ts",
        r#"
             import {Injectable} from '@angular/core';

             export interface Interface {}

             @Injectable()
             export class MyService {
               constructor(param: Interface) {}
             }
          "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "{diags:#?}");
    assert_eq!(diags[0].related_information.len(), 2);
    assert_eq!(
        diags[0].related_information[0].message_text,
        "This type does not have a value, so it cannot be used as injection token."
    );
    assert_eq!(
        diags[0].related_information[1].message_text,
        "The type is declared here."
    );
}

#[test]
fn invalid_injectables_strict_should_error_when_using_a_missing_type_as_injection_token() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "test.ts",
        r#"
             import {Injectable} from '@angular/core';
             // @ts-expect-error
             import {Interface} from 'missing';

             @Injectable()
             export class MyService {
               constructor(param: Interface) {}
             }
          "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "{diags:#?}");
    assert_eq!(diags[0].related_information.len(), 1);
    assert_eq!(
        diags[0].related_information[0].message_text,
        "This type does not have a value, so it cannot be used as injection token."
    );
}

#[test]
fn invalid_injectables_strict_should_error_when_no_type_is_present() {
    let mut env = setup_env();
    env.tsconfig_with_ts_options(
        json!({ "strictInjectionParameters": true }),
        json!({ "noImplicitAny": false }),
        &[],
    );
    env.write(
        "test.ts",
        r#"
             import {Injectable} from '@angular/core';

             @Injectable()
             export class MyService {
               constructor(param) {}
             }
          "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "{diags:#?}");
    assert!(
        diags[0].flatten_message().contains(
            "Consider adding a type to the parameter or use the @Inject decorator to specify an injection token."
        ),
        "{}",
        diags[0].flatten_message()
    );
    assert!(diags[0].related_information.is_empty());
}

#[test]
fn invalid_injectables_strict_should_not_error_if_used_with_use_value() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "test.ts",
        r#"
               import {Injectable} from '@angular/core';

               @Injectable({
                 providedIn: 'root',
                 useValue: '42',
               })
               export class Test {
                 constructor(private notInjectable: string) {}
               }
             "#,
    );

    env.drive_main();
    assert!(env.get_contents("test.js").contains("function Test_Factory(__ngFactoryType__) { i0.ɵɵinvalidFactory()"));
}

#[test]
fn invalid_injectables_strict_should_not_error_if_used_with_use_factory() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "test.ts",
        r#"
               import {Injectable} from '@angular/core';

               @Injectable({
                 providedIn: 'root',
                 useFactory: () => '42',
               })
               export class Test {
                 constructor(private notInjectable: string) {}
               }
             "#,
    );

    env.drive_main();
    assert!(env.get_contents("test.js").contains("function Test_Factory(__ngFactoryType__) { i0.ɵɵinvalidFactory()"));
}

#[test]
fn invalid_injectables_strict_should_not_error_if_used_with_use_existing() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "test.ts",
        r#"
               import {Injectable} from '@angular/core';

               export class MyService {}

               @Injectable({
                 providedIn: 'root',
                 useExisting: MyService,
               })
               export class Test {
                 constructor(private notInjectable: string) {}
               }
             "#,
    );

    env.drive_main();
    assert!(env.get_contents("test.js").contains("function Test_Factory(__ngFactoryType__) { i0.ɵɵinvalidFactory()"));
}

#[test]
fn invalid_injectables_strict_should_not_error_if_used_with_use_class() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "test.ts",
        r#"
               import {Injectable} from '@angular/core';

               export class MyService {}

               @Injectable({
                 providedIn: 'root',
                 useClass: MyService,
               })
               export class Test {
                 constructor(private notInjectable: string) {}
               }
             "#,
    );

    env.drive_main();
    assert!(env.get_contents("test.js").contains("function Test_Factory(__ngFactoryType__) { i0.ɵɵinvalidFactory()"));
}

#[test]
fn invalid_injectables_strict_should_not_error_if_without_provided_in_is_abstract_class() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "test.ts",
        r#"
               import {Injectable} from '@angular/core';

               @Injectable()
               export abstract class Test {
                 constructor(private notInjectable: string) {}
               }
             "#,
    );

    env.drive_main();
    assert!(env.get_contents("test.js").contains("function Test_Factory(__ngFactoryType__) { i0.ɵɵinvalidFactory()"));
}

#[test]
fn invalid_injectables_strict_should_not_error_if_with_provided_in_is_abstract_class() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "test.ts",
        r#"
               import {Injectable} from '@angular/core';

               @Injectable({
                 providedIn: 'root',
               })
               export abstract class Test {
                 constructor(private notInjectable: string) {}
               }
             "#,
    );

    env.drive_main();
    assert!(env.get_contents("test.js").contains("function Test_Factory(__ngFactoryType__) { i0.ɵɵinvalidFactory()"));
}

#[test]
fn invalid_injectables_strict_should_error_when_derived_directive_inherits_invalid_constructor() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "test.ts",
        r#"
               import {Directive} from '@angular/core';

               @Directive()
               export abstract class ParentDir {
                 constructor(private notInjectable: string) {}
               }

               @Directive()
               export abstract class AbstractMiddleDir extends ParentDir {}

               @Directive()
               export class ConcreteMiddleDir extends AbstractMiddleDir {}

               @Directive()
               export class ConcreteDirWithoutCtor extends ConcreteMiddleDir {}

               @Directive()
               export class ConcreteDirWithCtor extends ConcreteMiddleDir {
                 constructor() {
                   super('correct');
                 }
               }

               @Directive()
               export class ConcreteDerivedDirWithoutCtor extends ConcreteDirWithCtor {}
             "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2, "{diags:#?}");
    assert_eq!(diags[0].code, ng_error_code(ErrorCode::InjectableInheritsInvalidConstructor));
    assert_eq!(get_diagnostic_source_code(&diags[0]), "ConcreteMiddleDir");
    assert_eq!(diags[1].code, ng_error_code(ErrorCode::InjectableInheritsInvalidConstructor));
    assert_eq!(get_diagnostic_source_code(&diags[1]), "ConcreteDirWithoutCtor");
}

#[test]
fn invalid_injectables_strict_should_error_when_derived_injectable_inherits_invalid_constructor() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "test.ts",
        r#"
               import {Injectable} from '@angular/core';

               @Injectable()
               export abstract class ParentService {
                 constructor(private notInjectable: string) {}
               }

               @Injectable()
               export abstract class AbstractMiddleService extends ParentService {}

               @Injectable()
               export class ConcreteMiddleService extends AbstractMiddleService {}

               @Injectable()
               export class ConcreteServiceWithoutCtor extends ConcreteMiddleService {}

               @Injectable()
               export class ConcreteServiceWithCtor extends ConcreteMiddleService {
                 constructor() {
                   super('correct');
                 }
               }

               @Injectable()
               export class ConcreteDerivedServiceWithoutCtor extends ConcreteServiceWithCtor {}

               @Injectable({ providedIn: 'root' })
               export class ProvidedInRootService extends ParentService {}

               @Injectable({ providedIn: 'root', useFactory: () => null })
               export class UseFactoryService extends ParentService {}

               @Injectable({ providedIn: 'root', useValue: null })
               export class UseValueService extends ParentService {}

               @Injectable({ providedIn: 'root', useClass: ConcreteServiceWithCtor })
               export class UseClassService extends ParentService {}

               @Injectable({ providedIn: 'root', useExisting: ConcreteServiceWithCtor })
               export class UseExistingService extends ParentService {}
             "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 3, "{diags:#?}");
    assert_eq!(diags[0].code, ng_error_code(ErrorCode::InjectableInheritsInvalidConstructor));
    assert_eq!(get_diagnostic_source_code(&diags[0]), "ConcreteMiddleService");
    assert_eq!(diags[1].code, ng_error_code(ErrorCode::InjectableInheritsInvalidConstructor));
    assert_eq!(get_diagnostic_source_code(&diags[1]), "ConcreteServiceWithoutCtor");
    assert_eq!(diags[2].code, ng_error_code(ErrorCode::InjectableInheritsInvalidConstructor));
    assert_eq!(get_diagnostic_source_code(&diags[2]), "ProvidedInRootService");
}

#[test]
fn invalid_injectables_strict_should_error_when_derived_directive_inherits_from_non_decorated_class() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "test.ts",
        r#"
               import {Directive} from '@angular/core';

               export abstract class ParentClass {
                 constructor(private notInjectable: string) {}
               }

               @Directive()
               export abstract class AbstractMiddleDir extends ParentClass {}

               @Directive()
               export class ConcreteMiddleDir extends AbstractMiddleDir {}

               @Directive()
               export class ConcreteDirWithoutCtor extends ConcreteMiddleDir {}

               @Directive()
               export class ConcreteDirWithCtor extends ConcreteMiddleDir {
                 constructor() {
                   super('correct');
                 }
               }

               @Directive()
               export class ConcreteDerivedDirWithoutCtor extends ConcreteDirWithCtor {}
             "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 3, "{diags:#?}");
    assert_eq!(diags[0].code, ng_error_code(ErrorCode::DirectiveInheritsUndecoratedCtor));
    assert_eq!(get_diagnostic_source_code(&diags[0]), "AbstractMiddleDir");
    assert_eq!(diags[1].code, ng_error_code(ErrorCode::DirectiveInheritsUndecoratedCtor));
    assert_eq!(get_diagnostic_source_code(&diags[1]), "ConcreteMiddleDir");
    assert_eq!(diags[2].code, ng_error_code(ErrorCode::DirectiveInheritsUndecoratedCtor));
    assert_eq!(get_diagnostic_source_code(&diags[2]), "ConcreteDirWithoutCtor");
}

#[test]
fn invalid_injectables_strict_should_not_error_when_class_inherits_from_foreign_compilation_unit() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "node_modules/external/index.d.ts",
        r#"
               import * as i0 from '@angular/core';

               export abstract class ExternalClass {
                 static ɵprov: i0.ɵɵInjectableDeclaration<ExternalClass>;
                 static ɵfac: i0.ɵɵFactoryDeclaration<ExternalClass, never>

                 constructor(invalid: string) {}
               }
          "#,
    );
    env.write(
        "test.ts",
        r#"
               import {Directive} from '@angular/core';
               import {ExternalClass} from 'external';

               @Directive()
               export abstract class AbstractMiddleDir extends ExternalClass {}

               @Directive()
               export class ConcreteMiddleDir extends AbstractMiddleDir {}

               @Directive()
               export class ConcreteDirWithoutCtor extends ConcreteMiddleDir {}
             "#,
    );

    env.drive_main();
}

#[test]
fn invalid_injectables_non_strict_should_compile_on_class_with_non_injectable_constructor() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": false }), None, None);
    env.write(
        "test.ts",
        r#"
            import {Injectable} from '@angular/core';

            @Injectable()
            export class Test {
              constructor(private notInjectable: string) {}
            }
          "#,
    );

    env.drive_main();
    assert!(
        env.get_contents("test.js")
            .contains("Test.ɵfac = function Test_Factory(__ngFactoryType__) { i0.ɵɵinvalidFactory()")
    );
}

#[test]
fn invalid_injectables_non_strict_should_compile_provided_in_root_with_non_injectable_constructor() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": false }), None, None);
    env.write(
        "test.ts",
        r#"
              import {Injectable} from '@angular/core';
              @Injectable({providedIn: 'root'})
              export class Test {
                constructor(private notInjectable: string) {}
              }
            "#,
    );

    env.drive_main();
    assert!(
        env.get_contents("test.js")
            .contains("Test.ɵfac = function Test_Factory(__ngFactoryType__) { i0.ɵɵinvalidFactory()")
    );
}

#[test]
fn invalid_injectables_non_strict_should_compile_when_derived_directive_inherits_invalid_constructor() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": false }), None, None);
    env.write(
        "test.ts",
        r#"
               import {Directive} from '@angular/core';

               @Directive()
               export abstract class ParentDir {
                 constructor(private notInjectable: string) {}
               }

               @Directive()
               export abstract class AbstractMiddleDir extends ParentDir {}

               @Directive()
               export class ConcreteMiddleDir extends AbstractMiddleDir {}

               @Directive()
               export class ConcreteDirWithoutCtor extends ConcreteMiddleDir {}

               @Directive()
               export class ConcreteDirWithCtor extends ConcreteMiddleDir {
                 constructor() {
                   super('correct');
                 }
               }

               @Directive()
               export class ConcreteDerivedDirWithoutCtor extends ConcreteDirWithCtor {}
             "#,
    );

    env.drive_main();
}

#[test]
fn invalid_injectables_non_strict_should_compile_when_derived_injectable_inherits_invalid_constructor() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": false }), None, None);
    env.write(
        "test.ts",
        r#"
               import {Injectable} from '@angular/core';

               @Injectable()
               export abstract class ParentService {
                 constructor(private notInjectable: string) {}
               }

               @Injectable()
               export abstract class AbstractMiddleService extends ParentService {}

               @Injectable()
               export class ConcreteMiddleService extends AbstractMiddleService {}

               @Injectable()
               export class ConcreteServiceWithoutCtor extends ConcreteMiddleService {}

               @Injectable()
               export class ConcreteServiceWithCtor extends ConcreteMiddleService {
                 constructor() {
                   super('correct');
                 }
               }

               @Injectable()
               export class ConcreteDerivedServiceWithoutCtor extends ConcreteServiceWithCtor {}

               @Injectable({ providedIn: 'root' })
               export class ProvidedInRootService extends ParentService {}

               @Injectable({ providedIn: 'root', useFactory: () => null })
               export class UseFactoryService extends ParentService {}

               @Injectable({ providedIn: 'root', useValue: null })
               export class UseValueService extends ParentService {}

               @Injectable({ providedIn: 'root', useClass: ConcreteServiceWithCtor })
               export class UseClassService extends ParentService {}

               @Injectable({ providedIn: 'root', useExisting: ConcreteServiceWithCtor })
               export class UseExistingService extends ParentService {}
             "#,
    );

    env.drive_main();
}

#[test]
fn invalid_injectables_non_strict_should_still_error_when_derived_directive_inherits_from_non_decorated_class() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": false }), None, None);
    env.write(
        "test.ts",
        r#"
               import {Directive} from '@angular/core';

               export abstract class ParentClass {
                 constructor(private notInjectable: string) {}
               }

               @Directive()
               export abstract class AbstractMiddleDir extends ParentClass {}

               @Directive()
               export class ConcreteMiddleDir extends AbstractMiddleDir {}

               @Directive()
               export class ConcreteDirWithoutCtor extends ConcreteMiddleDir {}

               @Directive()
               export class ConcreteDirWithCtor extends ConcreteMiddleDir {
                 constructor() {
                   super('correct');
                 }
               }

               @Directive()
               export class ConcreteDerivedDirWithoutCtor extends ConcreteDirWithCtor {}
             "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 3, "{diags:#?}");
    assert_eq!(diags[0].code, ng_error_code(ErrorCode::DirectiveInheritsUndecoratedCtor));
    assert_eq!(diags[1].code, ng_error_code(ErrorCode::DirectiveInheritsUndecoratedCtor));
    assert_eq!(diags[2].code, ng_error_code(ErrorCode::DirectiveInheritsUndecoratedCtor));
}

#[test]
fn invalid_directives_with_selector_should_error_if_invalid_constructor_is_used() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "test.ts",
        r#"
            import {Directive} from '@angular/core';

            @Directive({selector: 'app-test'})
            export class Test {
              constructor(private notInjectable: string) {}
            }
          "#,
    );

    let errors = env.drive_diagnostics();
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(
        errors[0]
            .flatten_message()
            .contains("No suitable injection token for parameter")
    );
}

#[test]
fn invalid_directives_abstract_should_generate_a_factory_function_that_throws() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": false }), None, None);
    env.write(
        "test.ts",
        r#"
          import {Directive} from '@angular/core';

          @Directive()
          export class Test {
            constructor(private notInjectable: string) {}
          }
        "#,
    );

    env.drive_main();
    assert!(
        env.get_contents("test.js")
            .contains("Test.ɵfac = function Test_Factory(__ngFactoryType__) { i0.ɵɵinvalidFactory()")
    );
}

#[test]
fn invalid_directives_should_generate_a_factory_function_that_throws_even_under_strict_injection_parameters() {
    let mut env = setup_env();
    env.tsconfig(json!({ "strictInjectionParameters": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {Directive} from '@angular/core';

        @Directive()
        export class Test {
          constructor(private notInjectable: string) {}
        }
      "#,
    );

    env.drive_main();
    assert!(
        env.get_contents("test.js")
            .contains("Test.ɵfac = function Test_Factory(__ngFactoryType__) { i0.ɵɵinvalidFactory()")
    );
}

fn resource_test_cases(resource: &str) -> Vec<(String, String, String)> {
    vec![
        ("a/app.ts".into(), format!("a/{resource}"), format!("./{resource}")),
        ("a/app.ts".into(), format!("a/{resource}"), resource.to_owned()),
        ("a/app.ts".into(), format!("a/{resource}"), format!("/a/{resource}")),
        ("a/app.ts".into(), resource.to_owned(), format!("../{resource}")),
        ("a/app.ts".into(), resource.to_owned(), format!("/{resource}")),
        ("a/app.ts".into(), format!("b/{resource}"), format!("../b/{resource}")),
        ("a/app.ts".into(), format!("b/{resource}"), format!("/b/{resource}")),
        ("a/app.ts".into(), format!("a/b/c/{resource}"), format!("./b/c/{resource}")),
        ("a/app.ts".into(), format!("a/b/c/{resource}"), format!("b/c/{resource}")),
        ("a/app.ts".into(), format!("a/b/c/{resource}"), format!("/a/b/c/{resource}")),
    ]
}

#[test]
fn template_url_and_style_urls_processing_should_handle_all_style_css_locations() {
    for (comp_loc, style_loc, style_ref) in resource_test_cases("style.css") {
        let mut env = setup_env();
        env.write(&style_loc, ":host { background-color: blue; }");
        env.write(
            &comp_loc,
            &format!(
                r#"
          import {{Component}} from '@angular/core';

          @Component({{
            selector: 'test-cmp',
            styleUrls: ['{style_ref}'],
            template: '...',
          }})
          export class TestCmp {{}}
        "#
            ),
        );

        env.drive_main();
        let js_contents = env.get_contents(&comp_loc.replace(".ts", ".js"));
        assert!(
            js_contents.contains("background-color: blue"),
            "Failed for {style_ref}: {js_contents}"
        );
    }
}

#[test]
fn template_url_and_style_urls_processing_should_handle_all_template_html_locations() {
    for (comp_loc, template_loc, template_ref) in resource_test_cases("template.html") {
        let mut env = setup_env();
        env.write(&template_loc, "Template Content");
        env.write(
            &comp_loc,
            &format!(
                r#"
          import {{Component}} from '@angular/core';

          @Component({{
            selector: 'test-cmp',
            templateUrl: '{template_ref}'
          }})
          export class TestCmp {{}}
        "#
            ),
        );

        env.drive_main();
        let js_contents = env.get_contents(&comp_loc.replace(".ts", ".js"));
        assert!(
            js_contents.contains("Template Content"),
            "Failed for {template_ref}: {js_contents}"
        );
    }
}
