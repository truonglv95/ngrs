// 1:1 port of `@angular/compiler-cli/src/ngtsc/typecheck/test/type_parameter_emitter_spec.ts`.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use ngrs_compiler::output::output_ast::{ExpressionType, Type, TypeModifier};
use ngrs_ngtsc::file_system::{LogicalFileSystem, NgtscCompilerHost, absolute_from, get_file_system};
use ngrs_ngtsc::imports::{
    AbsoluteModuleStrategy, ImportFlags, LocalIdentifierStrategy, LogicalProjectStrategy,
    ModuleResolver, ReferenceEmitter, assert_successful_reference_emit,
};
use ngrs_ngtsc::reflection::TypeScriptReflectionHost;
use ngrs_ngtsc::translator::translate_type;
use ngrs_ngtsc::typecheck::{TypeCheckFile, TypeParameterEmitter};
use pretty_assertions::assert_eq;
use tsrs_ast::{SourceFileParseOptions, is_class_declaration};
use tsrs_core::{
    CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptKind, ScriptTarget, Tristate,
    tspath::{ComparePathsOptions, Path},
};
use tsrs_parser::parse_source_file;
use tsrs_printer::{PrintHandlers, PrinterOptions, new_printer};
use tsrs_tsoptions::new_parsed_command_line;

use crate::test_support::{ANGULAR_CORE_DTS, TYPESCRIPT_LIB_DTS, all_enabled_config, init_fs};

struct EmitterHarness {
    emitter: TypeParameterEmitter<'static>,
    env: TypeCheckFile<'static>,
    reflector: &'static TypeScriptReflectionHost<'static>,
}

fn create_emitter(source: &str, additional_files: &[(&str, &str)]) -> EmitterHarness {
    init_fs();
    let fs = get_file_system();
    fs.ensure_dir(&absolute_from("/node_modules/@angular/core"))
        .unwrap();
    fs.ensure_dir(&absolute_from("/app")).unwrap();
    fs.write_file_str(
        &absolute_from("/node_modules/@angular/core/index.d.ts"),
        ANGULAR_CORE_DTS,
    )
    .unwrap();
    fs.write_file_str(&absolute_from("/app/main.ts"), source)
        .unwrap();

    let mut root_files = vec![
        "/node_modules/@angular/core/index.d.ts".to_owned(),
        "/app/main.ts".to_owned(),
    ];
    for &(path, contents) in additional_files {
        let abs = absolute_from(path);
        fs.ensure_dir(&abs.dirname()).unwrap();
        fs.write_file_str(&abs, contents).unwrap();
        root_files.push(abs.into_string());
    }

    let opts = CompilerOptions {
        target: ScriptTarget::ES2022,
        module: ModuleKind::ES_NEXT,
        module_resolution: ModuleResolutionKind::BUNDLER,
        strict_null_checks: Tristate::True,
        no_lib: Tristate::True,
        single_threaded: Tristate::True,
        ..CompilerOptions::default()
    };
    let host = NgtscCompilerHost::new(Arc::clone(&fs), opts.clone());
    let cmd = P::new(new_parsed_command_line(
        P::new(opts),
        root_files,
        Vec::new(),
        ComparePathsOptions {
            use_case_sensitive_file_names: host.use_case_sensitive_file_names(),
            current_directory: host.get_current_directory(),
        },
    ));
    let program = host.create_single_threaded_program(cmd);
    let reflector: &'static TypeScriptReflectionHost<'static> =
        Box::leak(Box::new(TypeScriptReflectionHost::from_program(program)));

    let main_sf = program.get_source_file("/app/main.ts").unwrap();
    let test_class_node = main_sf
        .statements()
        .nodes()
        .iter()
        .copied()
        .find(|&n| is_class_declaration(n) && n.name().is_some_and(|id| id.text() == "TestClass"))
        .expect("TestClass");
    let type_params: Option<&'static [P<tsrs_ast::Node>]> = test_class_node
        .as_class_declaration()
        .type_parameters()
        .map(|list| list.nodes());

    let logical_fs: &'static LogicalFileSystem = Box::leak(Box::new(LogicalFileSystem::new(
        vec![absolute_from("/app")],
        &host,
    )));
    let ref_emitter: &'static ReferenceEmitter<'static> =
        Box::leak(Box::new(ReferenceEmitter::new(vec![
            Box::new(LocalIdentifierStrategy),
            Box::new(AbsoluteModuleStrategy::new(
                program,
                ModuleResolver::from_program(program),
                TypeScriptReflectionHost::from_program(program),
            )),
            Box::new(LogicalProjectStrategy::new(reflector, logical_fs)),
        ])));

    let env = TypeCheckFile::new(
        absolute_from("/app/main.ngtypecheck.ts"),
        all_enabled_config(),
        ref_emitter,
        host.use_case_sensitive_file_names(),
    );
    let emitter = TypeParameterEmitter::new(type_params, reflector);
    EmitterHarness {
        emitter,
        env,
        reflector,
    }
}

fn try_emit(mut h: EmitterHarness, flags: Option<ImportFlags>) -> Result<String, String> {
    let can_emit = h.emitter.can_emit(|ref_| {
        if let Some(f) = flags {
            h.env.can_reference_type_with_flags(ref_, f)
        } else {
            h.env.can_reference_type(ref_)
        }
    });

    let combined_flags = flags.unwrap_or(
        ImportFlags::NoAliasing
            | ImportFlags::AllowTypeImports
            | ImportFlags::AllowRelativeDtsImports,
    );

    let context_file = h.env.env.context_file();
    let ref_emitter = h.env.env.emit_env.ref_emitter;
    let reflector = h.reflector;
    let emitter = &h.emitter;
    let import_manager = &mut h.env.env.emit_env.import_manager;

    let res = catch_unwind(AssertUnwindSafe(|| {
        emitter.emit(|ref_| {
            let emitted_res = ref_emitter.emit(ref_, context_file, combined_flags);
            let emitted = assert_successful_reference_emit(
                emitted_res,
                context_file.as_node(),
                "symbol",
            )
            .unwrap_or_else(|e| panic!("{}", e.to_diagnostic().flatten_message()));
            Some(translate_type(
                &Type::Expression(ExpressionType::new(
                    emitted.expression,
                    TypeModifier::None,
                    None,
                )),
                context_file,
                reflector,
                ref_emitter,
                import_manager,
            ))
        })
    }));

    match res {
        Ok(None) => {
            assert!(can_emit);
            Ok(String::new())
        }
        Ok(Some(params)) => {
            assert!(can_emit);
            let dummy_sf = parse_source_file(
                SourceFileParseOptions {
                    file_name: "/test.ts".to_owned(),
                    path: Path::new("/test.ts"),
                    ..Default::default()
                },
                "",
                ScriptKind::TS,
            );
            let mut printer =
                new_printer(PrinterOptions::default(), PrintHandlers::default(), None);
            let generics: Vec<String> = params
                .into_iter()
                .map(|param| printer.emit(param, Some(dummy_sf)))
                .collect();
            Ok(format!("<{}>", generics.join(", ")))
        }
        Err(payload) => {
            let err = if let Some(s) = payload.downcast_ref::<&str>() {
                (*s).to_owned()
            } else if let Some(s) = payload.downcast_ref::<String>() {
                s.clone()
            } else {
                "panic during emit".to_owned()
            };
            assert!(
                !can_emit,
                "Expected can_emit to be false when emit failed with: {err}"
            );
            Err(err)
        }
    }
}

fn emit(h: EmitterHarness) -> String {
    try_emit(h, None).expect("expected emit to succeed")
}

#[test]
fn can_emit_for_simple_generic_types() {
    assert_eq!(emit(create_emitter("export class TestClass {}", &[])), "");
    assert_eq!(emit(create_emitter("export class TestClass<T> {}", &[])), "<T>");
    assert_eq!(
        emit(create_emitter("export class TestClass<T extends any> {}", &[])),
        "<T extends any>"
    );
    assert_eq!(
        emit(create_emitter("export class TestClass<T extends unknown> {}", &[])),
        "<T extends unknown>"
    );
    assert_eq!(
        emit(create_emitter("export class TestClass<T extends string> {}", &[])),
        "<T extends string>"
    );
    assert_eq!(
        emit(create_emitter("export class TestClass<T extends number> {}", &[])),
        "<T extends number>"
    );
    assert_eq!(
        emit(create_emitter("export class TestClass<T extends boolean> {}", &[])),
        "<T extends boolean>"
    );
    assert_eq!(
        emit(create_emitter("export class TestClass<T extends object> {}", &[])),
        "<T extends object>"
    );
    assert_eq!(
        emit(create_emitter("export class TestClass<T extends null> {}", &[])),
        "<T extends null>"
    );
    assert_eq!(
        emit(create_emitter("export class TestClass<T extends undefined> {}", &[])),
        "<T extends undefined>"
    );
    assert_eq!(
        emit(create_emitter("export class TestClass<T extends string[]> {}", &[])),
        "<T extends string[]>"
    );
    assert_eq!(
        emit(create_emitter(
            "export class TestClass<T extends [string, boolean]> {}",
            &[]
        )),
        "<T extends [\n    string,\n    boolean\n]>"
    );
    assert_eq!(
        emit(create_emitter(
            "export class TestClass<T extends string | boolean> {}",
            &[]
        )),
        "<T extends string | boolean>"
    );
    assert_eq!(
        emit(create_emitter(
            "export class TestClass<T extends string & boolean> {}",
            &[]
        )),
        "<T extends string & boolean>"
    );
    assert_eq!(
        emit(create_emitter(
            "export class TestClass<T extends { [key: string]: boolean }> {}",
            &[]
        )),
        "<T extends {\n    [key: string]: boolean;\n}>"
    );
}

#[test]
fn can_emit_literal_types() {
    assert_eq!(
        emit(create_emitter(r#"export class TestClass<T extends 'a"a'> {}"#, &[])),
        r#"<T extends "a\"a">"#
    );
    assert_eq!(
        emit(create_emitter(r#"export class TestClass<T extends "b\"b"> {}"#, &[])),
        r#"<T extends "b\"b">"#
    );
    assert_eq!(
        emit(create_emitter("export class TestClass<T extends `c\\`c`> {}", &[])),
        "<T extends `c\\`c`>"
    );
    assert_eq!(
        emit(create_emitter("export class TestClass<T extends -1> {}", &[])),
        "<T extends -1>"
    );
    assert_eq!(
        emit(create_emitter("export class TestClass<T extends 1> {}", &[])),
        "<T extends 1>"
    );
    assert_eq!(
        emit(create_emitter("export class TestClass<T extends 1n> {}", &[])),
        "<T extends 1n>"
    );
}

#[test]
fn cannot_emit_import_types() {
    let h = create_emitter("export class TestClass<T extends import('module')> {}", &[]);
    let err = try_emit(h, None).expect_err("expected error");
    assert!(err.contains("Unable to emit import type"), "err: {err}");
}

#[test]
fn can_emit_references_into_external_modules() {
    let h = create_emitter(
        "import {NgIterable} from '@angular/core';\nexport class TestClass<T extends NgIterable<any>> {}",
        &[],
    );
    assert_eq!(emit(h), "<T extends i0.NgIterable<any>>");
}

#[test]
fn can_emit_references_into_external_modules_using_qualified_name() {
    let h = create_emitter(
        "import * as ng from '@angular/core';\nexport class TestClass<T extends ng.NgIterable<any>> {}",
        &[],
    );
    assert_eq!(emit(h), "<T extends i0.NgIterable<any>>");
}

#[test]
fn can_emit_references_to_other_type_parameters() {
    let h = create_emitter(
        "import {NgIterable} from '@angular/core';\nexport class TestClass<T, U extends NgIterable<T>> {}",
        &[],
    );
    assert_eq!(emit(h), "<T, U extends i0.NgIterable<T>>");
}

#[test]
fn can_emit_references_to_local_exported_declarations() {
    let h = create_emitter(
        "class Local {};\nexport {Local};\nexport class TestClass<T extends Local> {}",
        &[],
    );
    assert_eq!(emit(h), "<T extends i0.Local>");
}

#[test]
fn cannot_emit_references_to_non_exported_local_declarations() {
    let h = create_emitter("class Local {};\nexport class TestClass<T extends Local> {}", &[]);
    assert!(try_emit(h, None).is_err());
}

#[test]
fn cannot_emit_references_to_local_declarations_as_nested_type_arguments() {
    let h = create_emitter(
        "import {NgIterable} from '@angular/core';\nclass Local {};\nexport class TestClass<T extends NgIterable<Local>> {}",
        &[],
    );
    assert!(try_emit(h, None).is_err());
}

#[test]
fn can_emit_references_into_external_modules_within_array_types() {
    let h = create_emitter(
        "import {NgIterable} from '@angular/core';\nexport class TestClass<T extends NgIterable[]> {}",
        &[],
    );
    assert_eq!(emit(h), "<T extends i0.NgIterable[]>");
}

#[test]
fn cannot_emit_references_to_local_declarations_within_array_types() {
    let h = create_emitter("class Local {};\nexport class TestClass<T extends Local[]> {}", &[]);
    assert!(try_emit(h, None).is_err());
}

#[test]
fn can_emit_references_into_relative_files() {
    let h = create_emitter(
        "import {Internal} from './internal';\nexport class TestClass<T extends Internal> {}",
        &[("/app/internal.ts", "export class Internal {}")],
    );
    assert_eq!(emit(h), "<T extends i0.Internal>");
}

#[test]
fn cannot_emit_references_into_relative_source_files_that_are_outside_of_root_dirs() {
    let h = create_emitter(
        "import {Internal} from '../internal';\nexport class TestClass<T extends Internal> {}",
        &[("/internal.ts", "export class Internal {}")],
    );
    assert!(try_emit(h, None).is_err());
}

#[test]
fn can_emit_references_into_relative_declaration_files_that_are_outside_of_root_dirs() {
    let h = create_emitter(
        "import {Internal} from '../internal';\nexport class TestClass<T extends Internal> {}",
        &[("/internal.d.ts", "export class Internal {}")],
    );
    assert_eq!(emit(h), "<T extends i0.Internal>");
}

#[test]
fn cannot_emit_unresolved_references() {
    let h = create_emitter(
        "import {Internal} from 'unresolved';\nexport class TestClass<T extends Internal> {}",
        &[],
    );
    assert!(try_emit(h, None).is_err());
}

#[test]
fn can_emit_references_to_exported_classes_imported_using_a_namespace_import() {
    let h = create_emitter(
        "import * as ns from './internal';\nexport class TestClass<T extends ns.Internal> {}",
        &[("/app/internal.ts", "export class Internal {}")],
    );
    assert_eq!(emit(h), "<T extends i0.Internal>");
}

#[test]
fn cannot_emit_references_to_local_classes_exported_within_a_namespace() {
    let h = create_emitter(
        "import {ns} from './ns';\nexport class TestClass<T extends ns.Nested> {}",
        &[("/app/ns.ts", "export namespace ns { export class Nested {} }")],
    );
    assert!(try_emit(h, None).is_err());
}

#[test]
fn cannot_emit_references_to_external_classes_exported_within_a_namespace() {
    let h = create_emitter(
        "import {ns} from 'ns';\nexport class TestClass<T extends ns.Nested> {}",
        &[(
            "/node_modules/ns/index.d.ts",
            "export namespace ns { export declare class Nested {} }",
        )],
    );
    assert!(try_emit(h, None).is_err());
}

#[test]
fn can_emit_references_to_interfaces() {
    let h = create_emitter(
        "import {MyInterface} from 'types';\nexport class TestClass<T extends MyInterface> {}",
        &[(
            "/node_modules/types/index.d.ts",
            "export declare interface MyInterface {}",
        )],
    );
    assert_eq!(emit(h), "<T extends i0.MyInterface>");
}

#[test]
fn can_emit_references_to_enums() {
    let h = create_emitter(
        "import {MyEnum} from 'types';\nexport class TestClass<T extends MyEnum> {}",
        &[("/node_modules/types/index.d.ts", "export declare enum MyEnum {}")],
    );
    assert_eq!(emit(h), "<T extends i0.MyEnum>");
}

#[test]
fn can_emit_references_to_type_aliases() {
    let h = create_emitter(
        "import {MyType} from 'types';\nexport class TestClass<T extends MyType> {}",
        &[(
            "/node_modules/types/index.d.ts",
            "export declare type MyType = string;",
        )],
    );
    assert_eq!(emit(h), "<T extends i0.MyType>");
}

#[test]
fn transforms_generic_type_parameter_defaults() {
    let h = create_emitter(
        "import {MyType} from 'types';\nexport class TestClass<T extends MyType = MyType> {}",
        &[(
            "/node_modules/types/index.d.ts",
            "export declare type MyType = string;",
        )],
    );
    assert_eq!(emit(h), "<T extends i0.MyType = i0.MyType>");
}

#[test]
fn cannot_emit_when_a_type_parameter_default_cannot_be_emitted() {
    let h = create_emitter(
        "interface Local {}\nexport class TestClass<T extends object = Local> {}",
        &[],
    );
    assert!(try_emit(h, None).is_err());
}

#[test]
fn can_opt_into_emitting_references_to_ambient_types() {
    let h = create_emitter(
        "export class TestClass<T extends HTMLElement> {}",
        &[("/lib.d.ts", TYPESCRIPT_LIB_DTS)],
    );
    assert_eq!(
        try_emit(h, Some(ImportFlags::AllowAmbientReferences)).unwrap(),
        "<T extends HTMLElement>"
    );
}
