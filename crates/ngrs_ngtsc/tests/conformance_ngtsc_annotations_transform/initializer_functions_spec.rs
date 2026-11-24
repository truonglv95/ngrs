//! 1:1 port of `_submodules/angular/packages/compiler-cli/src/ngtsc/annotations/directive/test/initializer_functions_spec.ts`.

use ngrs_ngtsc::annotations::directive::{
    InitializerApiFunction, try_parse_initializer_api, validate_access_of_initializer_api_member,
};
use ngrs_ngtsc::diagnostics::ErrorCode;
use ngrs_ngtsc::imports::ImportedSymbolsTracker;
use ngrs_ngtsc::reflection::{
    ClassMember, ClassMemberAccessLevel, ReflectionHost, TypeScriptReflectionHost,
};
use pretty_assertions::assert_eq;
use tsrs_ast::Kind;
use tsrs_compiler::Program;
use tsrs_core::{CompilerOptions, ScriptTarget};

use crate::test_helpers_2::{get_class_declaration, make_program};

const MODEL_API: InitializerApiFunction = InitializerApiFunction {
    function_name: "model",
    owning_module: "@angular/core",
    allowed_access_levels: &[ClassMemberAccessLevel::PublicWritable],
};

const INPUT_API: InitializerApiFunction = InitializerApiFunction {
    function_name: "input",
    owning_module: "@angular/core",
    allowed_access_levels: &[ClassMemberAccessLevel::PublicWritable],
};

const OUTPUT_FROM_OBSERVABLE_API: InitializerApiFunction = InitializerApiFunction {
    function_name: "outputFromObservable",
    owning_module: "@angular/core/rxjs-interop",
    allowed_access_levels: &[ClassMemberAccessLevel::PublicWritable],
};

const PRIVATE_MODEL_API: InitializerApiFunction = InitializerApiFunction {
    function_name: "model",
    owning_module: "@angular/core",
    allowed_access_levels: &[ClassMemberAccessLevel::Private],
};

struct SetupEnv {
    member: ClassMember,
    reflector: TypeScriptReflectionHost<'static>,
    import_tracker: ImportedSymbolsTracker,
}

fn setup(contents: &str) -> SetupEnv {
    let opts = CompilerOptions {
        target: ScriptTarget::ES_NEXT,
        ..CompilerOptions::default()
    };
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                r"
        export const Directive: any;
        export const input: any;
        export const model: any;
      ",
            ),
            (
                "/node_modules/@angular/core/rxjs-interop/index.d.ts",
                "export const outputFromObservable: any;",
            ),
            (
                "/node_modules/@unknown/utils/index.d.ts",
                "export declare function toString(value: any): string;",
            ),
            (
                "/node_modules/@not-angular/core/index.d.ts",
                "export const model: any;",
            ),
            ("/test.ts", contents),
        ],
        Some(opts),
        true,
    );

    extract_dir_member(out.program)
}

fn extract_dir_member(program: &'static Program) -> SetupEnv {
    let reflector = TypeScriptReflectionHost::from_program(program);
    let import_tracker = ImportedSymbolsTracker::new();
    let dir_cls = get_class_declaration(program, "/test.ts", "Dir");
    let member = reflector
        .get_members_of_class(&dir_cls)
        .into_iter()
        .find(|m| m.name == "test" || m.name == "#test")
        .expect("Could not find a property named `test` or `#test` in test file");
    SetupEnv {
        member,
        reflector,
        import_tracker,
    }
}

// ============================================================================
// describe('initializer function detection')
// ============================================================================

#[test]
fn should_identify_a_non_required_function_that_is_imported_directly() {
    let env = setup(
        r"
        import {Directive, model} from '@angular/core';

        @Directive()
        export class Dir {
          test = model(1);
        }
      ",
    );
    let result = try_parse_initializer_api(
        &[MODEL_API],
        env.member.value.unwrap(),
        &env.reflector,
        &env.import_tracker,
    )
    .expect("expected match");
    assert_eq!(result.api, MODEL_API);
    assert!(!result.is_required);
    assert_eq!(result.call.kind(), Kind::CallExpression);
}

#[test]
fn should_check_for_multiple_initializer_apis() {
    let env = setup(
        r"
        import {Directive, model} from '@angular/core';

        @Directive()
        export class Dir {
          test = model(1);
        }
      ",
    );
    let result = try_parse_initializer_api(
        &[INPUT_API, MODEL_API],
        env.member.value.unwrap(),
        &env.reflector,
        &env.import_tracker,
    )
    .expect("expected match");
    assert_eq!(result.api, MODEL_API);
    assert!(!result.is_required);
    assert_eq!(result.call.kind(), Kind::CallExpression);
}

#[test]
fn should_support_initializer_apis_from_different_modules() {
    let env = setup(
        r"
        import {Directive} from '@angular/core';
        import {outputFromObservable} from '@angular/core/rxjs-interop';

        @Directive()
        export class Dir {
          test = outputFromObservable(1);
        }
      ",
    );
    let result = try_parse_initializer_api(
        &[MODEL_API, OUTPUT_FROM_OBSERVABLE_API],
        env.member.value.unwrap(),
        &env.reflector,
        &env.import_tracker,
    )
    .expect("expected match");
    assert_eq!(result.api, OUTPUT_FROM_OBSERVABLE_API);
    assert!(!result.is_required);
    assert_eq!(result.call.kind(), Kind::CallExpression);
}

#[test]
fn should_identify_a_required_function_that_is_imported_directly() {
    let env = setup(
        r"
        import {Directive, model} from '@angular/core';

        @Directive()
        export class Dir {
          test = model.required();
        }
      ",
    );
    let result = try_parse_initializer_api(
        &[MODEL_API],
        env.member.value.unwrap(),
        &env.reflector,
        &env.import_tracker,
    )
    .expect("expected match");
    assert_eq!(result.api, MODEL_API);
    assert!(result.is_required);
    assert_eq!(result.call.kind(), Kind::CallExpression);
}

#[test]
fn should_identify_a_non_required_function_that_is_aliased() {
    let env = setup(
        r"
        import {Directive, model as alias} from '@angular/core';

        @Directive()
        export class Dir {
          test = alias(1);
        }
      ",
    );
    let result = try_parse_initializer_api(
        &[MODEL_API],
        env.member.value.unwrap(),
        &env.reflector,
        &env.import_tracker,
    )
    .expect("expected match");
    assert_eq!(result.api, MODEL_API);
    assert!(!result.is_required);
    assert_eq!(result.call.kind(), Kind::CallExpression);
}

#[test]
fn should_identify_a_required_function_that_is_aliased() {
    let env = setup(
        r"
        import {Directive, model as alias} from '@angular/core';

        @Directive()
        export class Dir {
          test = alias.required();
        }
      ",
    );
    let result = try_parse_initializer_api(
        &[MODEL_API],
        env.member.value.unwrap(),
        &env.reflector,
        &env.import_tracker,
    )
    .expect("expected match");
    assert_eq!(result.api, MODEL_API);
    assert!(result.is_required);
    assert_eq!(result.call.kind(), Kind::CallExpression);
}

#[test]
fn should_identify_a_non_required_function_that_is_imported_via_namespace_import() {
    let env = setup(
        r"
        import * as core from '@angular/core';

        @core.Directive()
        export class Dir {
          test = core.model(1);
        }
      ",
    );
    let result = try_parse_initializer_api(
        &[MODEL_API],
        env.member.value.unwrap(),
        &env.reflector,
        &env.import_tracker,
    )
    .expect("expected match");
    assert_eq!(result.api, MODEL_API);
    assert!(!result.is_required);
    assert_eq!(result.call.kind(), Kind::CallExpression);
}

#[test]
fn should_identify_a_required_function_that_is_imported_via_namespace_import() {
    let env = setup(
        r"
        import * as core from '@angular/core';

        @core.Directive()
        export class Dir {
          test = core.model.required();
        }
      ",
    );
    let result = try_parse_initializer_api(
        &[MODEL_API],
        env.member.value.unwrap(),
        &env.reflector,
        &env.import_tracker,
    )
    .expect("expected match");
    assert_eq!(result.api, MODEL_API);
    assert!(result.is_required);
    assert_eq!(result.call.kind(), Kind::CallExpression);
}

#[test]
fn should_not_identify_a_valid_core_function_that_is_not_being_checked_for() {
    let env = setup(
        r"
        import {Directive, input} from '@angular/core';

        @Directive()
        export class Dir {
          test = input(1);
        }
      ",
    );
    let result = try_parse_initializer_api(
        &[MODEL_API],
        env.member.value.unwrap(),
        &env.reflector,
        &env.import_tracker,
    );
    assert!(result.is_none());
}

#[test]
fn should_not_identify_a_function_coming_from_a_different_module() {
    let env = setup(
        r"
        import {Directive} from '@angular/core';
        import {model} from '@not-angular/core';

        @Directive()
        export class Dir {
          test = model(1);
        }
      ",
    );
    let result = try_parse_initializer_api(
        &[MODEL_API],
        env.member.value.unwrap(),
        &env.reflector,
        &env.import_tracker,
    );
    assert!(result.is_none());
}

#[test]
fn should_not_identify_an_invalid_call_on_a_core_function() {
    let env = setup(
        r"
        import {Directive, model} from '@angular/core';

        @Directive()
        export class Dir {
          test = model.unknown();
        }
      ",
    );
    let result = try_parse_initializer_api(
        &[MODEL_API],
        env.member.value.unwrap(),
        &env.reflector,
        &env.import_tracker,
    );
    assert!(result.is_none());
}

#[test]
fn should_not_identify_an_invalid_call_on_a_core_function_through_a_namespace_import() {
    let env = setup(
        r"
        import {Directive} from '@angular/core';
        import * as core from '@angular/core';

        @Directive()
        export class Dir {
          test = core.model.unknown();
        }
      ",
    );
    let result = try_parse_initializer_api(
        &[MODEL_API],
        env.member.value.unwrap(),
        &env.reflector,
        &env.import_tracker,
    );
    assert!(result.is_none());
}

#[test]
fn should_identify_shadowed_declarations() {
    let env = setup(
        r"
        import {Directive, model} from '@angular/core';

        function wrapper() {
          function model(value: number): any {}

          @Directive()
          class Dir {
            test = model(1);
          }
        }
      ",
    );
    let result = try_parse_initializer_api(
        &[MODEL_API],
        env.member.value.unwrap(),
        &env.reflector,
        &env.import_tracker,
    );
    assert!(result.is_none());
}

#[test]
fn should_identify_an_initializer_function_in_a_file_containing_an_import_whose_name_overlaps_with_an_object_prototype_member()
{
    let env = setup(
        r"
          import {Directive, model} from '@angular/core';
          import {toString} from '@unknown/utils';

          @Directive()
          export class Dir {
            test = model(1);
          }
        ",
    );
    let result = try_parse_initializer_api(
        &[MODEL_API],
        env.member.value.unwrap(),
        &env.reflector,
        &env.import_tracker,
    )
    .expect("expected match");
    assert_eq!(result.api, MODEL_API);
    assert!(!result.is_required);
    assert_eq!(result.call.kind(), Kind::CallExpression);
}

// ============================================================================
// describe('`validateAccessOfInitializerApiMember`')
// ============================================================================

#[test]
fn validate_access_should_report_errors_if_a_private_field_is_used_but_not_allowed() {
    let env = setup(
        r"
        import {Directive, model} from '@angular/core';

        @Directive()
        class Dir {
          private test = model(1);
        }
      ",
    );
    let result = try_parse_initializer_api(
        &[MODEL_API],
        env.member.value.unwrap(),
        &env.reflector,
        &env.import_tracker,
    )
    .expect("expected match");
    let err = validate_access_of_initializer_api_member(&result, env.member.access_level)
        .expect_err("expected visibility error");
    assert_eq!(err.code, ErrorCode::InitializerApiDisallowedMemberVisibility);
}

#[test]
fn validate_access_should_report_errors_if_a_protected_field_is_used_but_not_allowed() {
    let env = setup(
        r"
        import {Directive, model} from '@angular/core';

        @Directive()
        class Dir {
          protected test = model(1);
        }
      ",
    );
    let result = try_parse_initializer_api(
        &[MODEL_API],
        env.member.value.unwrap(),
        &env.reflector,
        &env.import_tracker,
    )
    .expect("expected match");
    let err = validate_access_of_initializer_api_member(&result, env.member.access_level)
        .expect_err("expected visibility error");
    assert_eq!(err.code, ErrorCode::InitializerApiDisallowedMemberVisibility);
}

#[test]
fn validate_access_should_report_errors_if_an_ecmascript_private_field_is_used_but_not_allowed() {
    let env = setup(
        r"
        import {Directive, model} from '@angular/core';

        @Directive()
        class Dir {
          #test = model(1);
        }
      ",
    );
    let result = try_parse_initializer_api(
        &[MODEL_API],
        env.member.value.unwrap(),
        &env.reflector,
        &env.import_tracker,
    )
    .expect("expected match");
    let err = validate_access_of_initializer_api_member(&result, env.member.access_level)
        .expect_err("expected visibility error");
    assert_eq!(err.code, ErrorCode::InitializerApiDisallowedMemberVisibility);
}

#[test]
fn validate_access_should_report_errors_if_a_readonly_public_field_is_used_but_not_allowed() {
    let env = setup(
        r"
        import {Directive, model} from '@angular/core';

        @Directive()
        class Dir {
          // test model initializer API definition doesn't even allow readonly!
          readonly test = model(1);
        }
      ",
    );
    let result = try_parse_initializer_api(
        &[MODEL_API],
        env.member.value.unwrap(),
        &env.reflector,
        &env.import_tracker,
    )
    .expect("expected match");
    let err = validate_access_of_initializer_api_member(&result, env.member.access_level)
        .expect_err("expected visibility error");
    assert_eq!(err.code, ErrorCode::InitializerApiDisallowedMemberVisibility);
}

#[test]
fn validate_access_should_allow_private_field_if_api_explicitly_allows_it() {
    let env = setup(
        r"
        import {Directive, model} from '@angular/core';

        @Directive()
        class Dir {
          // test model initializer API definition doesn't even allow readonly!
          private test = model(1);
        }
      ",
    );
    let result = try_parse_initializer_api(
        &[PRIVATE_MODEL_API],
        env.member.value.unwrap(),
        &env.reflector,
        &env.import_tracker,
    )
    .expect("expected match");
    assert_eq!(result.api.function_name, "model");
    validate_access_of_initializer_api_member(&result, env.member.access_level)
        .expect("private access should be allowed");
}
