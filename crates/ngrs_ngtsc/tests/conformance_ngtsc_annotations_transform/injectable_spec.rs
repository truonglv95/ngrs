//! 1:1 port of `_submodules/angular/packages/compiler-cli/src/ngtsc/annotations/test/injectable_spec.ts`.

use ngrs_ngtsc::annotations::{
    InjectableClassRegistry, InjectableDecoratorHandler, InjectableHandlerData,
    InjectableHandlerOptions,
};
use ngrs_ngtsc::diagnostics::{ErrorCode, ng_error_code};
use ngrs_ngtsc::perf::NOOP_PERF_RECORDER;
use ngrs_ngtsc::reflection::{ClassDeclaration, ClassMember, ReflectionHost, TypeScriptReflectionHost};
use ngrs_ngtsc::transform::{CompilationMode, CompileResult};
use ngrs_ngtsc::util::typescript::node_start;
use pretty_assertions::assert_eq;

use crate::test_helpers_2::{get_class_declaration, make_program};

fn run_with_handler<R>(
    error_on_duplicate_prov: bool,
    f: impl FnOnce(&InjectableDecoratorHandler<'_>, &ClassDeclaration, &ClassMember, &InjectableHandlerData) -> R,
) -> R {
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export const Injectable: any; export const ɵɵdefineInjectable: any",
            ),
            (
                "/entry.ts",
                r#"
        import {Injectable, ɵɵdefineInjectable} from '@angular/core';
        export const TestClassToken = 'TestClassToken';
        @Injectable({providedIn: 'module'})
        export class TestClass {
          static ɵprov = ɵɵdefineInjectable({ factory: () => {}, token: TestClassToken, providedIn: "module" });
        }"#,
            ),
        ],
        None,
        true,
    );

    let reflection_host = TypeScriptReflectionHost::from_program(out.program);
    let injectable_registry = InjectableClassRegistry::new(&reflection_host, false);
    let handler = InjectableDecoratorHandler::new(
        &reflection_host,
        &injectable_registry,
        &NOOP_PERF_RECORDER,
        InjectableHandlerOptions {
            is_core: false,
            strict_ctor_deps: false,
            include_class_metadata: true,
            compilation_mode: CompilationMode::Full,
            error_on_duplicate_prov,
        },
    );

    let test_class = get_class_declaration(out.program, "/entry.ts", "TestClass");
    let prov = reflection_host
        .get_members_of_class(&test_class)
        .into_iter()
        .find(|m| m.name == "ɵprov")
        .expect("TestClass did not contain a `ɵprov` member");
    let decorators = reflection_host
        .get_decorators_of_declaration(test_class.node)
        .unwrap();
    let detected = handler
        .detect(&test_class, Some(&decorators))
        .expect("Failed to recognize TestClass");
    let analysis = handler
        .analyze(&test_class, &detected.metadata)
        .expect("Failed to analyze TestClass")
        .analysis
        .expect("Expected analysis");

    f(&handler, &test_class, &prov, &analysis)
}

#[test]
fn compile_should_produce_a_diagnostic_when_injectable_already_has_a_static_prov_property_with_error_on_duplicate_prov_true()
{
    run_with_handler(true, |handler, test_class, prov, analysis| {
        let err = handler
            .compile_full(test_class, analysis)
            .expect_err("Compilation should have failed");
        let diag = err.to_diagnostic();
        assert_eq!(diag.code, ng_error_code(ErrorCode::InjectableDuplicateProv));
        assert!(diag.file.unwrap().file_name().ends_with("entry.ts"));
        let prov_name_node = prov.name_node.expect("expected ɵprov name_node");
        assert_eq!(diag.start, node_start(prov_name_node, None));
    });
}

#[test]
fn compile_should_not_add_new_prov_property_when_injectable_already_has_one_with_error_on_duplicate_prov_false()
{
    let res: Vec<CompileResult> = run_with_handler(false, |handler, test_class, _prov, analysis| {
        handler
            .compile_full(test_class, analysis)
            .expect("Compilation should succeed when error_on_duplicate_prov is false")
    });
    assert!(!res.iter().any(|r| r.name == "ɵprov"), "actual: {res:?}");
}
