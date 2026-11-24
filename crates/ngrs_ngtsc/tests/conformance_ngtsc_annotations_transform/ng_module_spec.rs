//! 1:1 port of `_submodules/angular/packages/compiler-cli/src/ngtsc/annotations/ng_module/test/ng_module_spec.ts`.

use std::rc::Rc;

use ngrs_compiler::render3::{R3NgModuleMetadata, R3Reference};
use ngrs_ngtsc::annotations::common::{
    InjectableClassRegistry, JitDeclarationRegistry, NoopReferencesRegistry,
    is_wrapped_ts_node_expr,
};
use ngrs_ngtsc::annotations::{NgModuleDecoratorHandler, NgModuleHandlerOptions};
use ngrs_ngtsc::imports::{LocalIdentifierStrategy, ReferenceEmitter};
use ngrs_ngtsc::metadata::{
    CompoundMetadataReader, DtsMetadataReader, ExportedProviderStatusResolver,
    LocalMetadataRegistry, MetadataReader,
};
use ngrs_ngtsc::partial_evaluator::PartialEvaluator;
use ngrs_ngtsc::perf::NOOP_PERF_RECORDER;
use ngrs_ngtsc::reflection::{ClassDeclaration, ReflectionHost, TypeScriptReflectionHost};
use ngrs_ngtsc::scope::{LocalModuleScopeRegistry, MetadataDtsModuleScopeResolver};
use ngrs_ngtsc::transform::{AnalysisOutput, CompilationMode};
use pretty_assertions::assert_eq;
use tsrs_compiler::Program;

use crate::test_helpers_2::{get_class_declaration, make_program};

fn analyze_ng_module(
    program: &'static Program,
    class_name: &str,
    compilation_mode: CompilationMode,
) -> AnalysisOutput<ngrs_ngtsc::annotations::NgModuleAnalysis> {
    let reflection_host = TypeScriptReflectionHost::from_program_with_options(
        program,
        compilation_mode == CompilationMode::Local,
        false,
    );
    let dts_reflector = TypeScriptReflectionHost::from_program(program);
    let evaluator = PartialEvaluator::new(&reflection_host, None);
    let references_registry = NoopReferencesRegistry;
    let meta_registry = Rc::new(LocalMetadataRegistry::new());
    let dts_reader = Rc::new(DtsMetadataReader::new(dts_reflector));
    let compound_reader = CompoundMetadataReader::new(vec![
        Box::new(Rc::clone(&meta_registry)),
        Box::new(Rc::clone(&dts_reader)),
    ]);
    let meta_reader: &dyn MetadataReader = &compound_reader;
    let dts_scope_resolver = MetadataDtsModuleScopeResolver::new(dts_reader, None);
    let empty_emitter = ReferenceEmitter::new(Vec::new());
    let scope_registry = LocalModuleScopeRegistry::new(
        meta_registry.as_ref(),
        meta_reader,
        &dts_scope_resolver,
        &empty_emitter,
        None,
    );
    let ref_emitter = ReferenceEmitter::new(vec![Box::new(LocalIdentifierStrategy)]);
    let injectable_registry = InjectableClassRegistry::new(&reflection_host, false);
    let exported_provider_status_resolver = ExportedProviderStatusResolver::new(meta_reader);
    let jit_declaration_registry = JitDeclarationRegistry::new();

    let handler = NgModuleDecoratorHandler::new(
        &reflection_host,
        &evaluator,
        meta_reader,
        meta_registry.as_ref(),
        &scope_registry,
        &references_registry,
        &exported_provider_status_resolver,
        None,
        &ref_emitter,
        &injectable_registry,
        Some(&NOOP_PERF_RECORDER),
        None,
        &jit_declaration_registry,
        NgModuleHandlerOptions {
            compilation_mode,
            ..NgModuleHandlerOptions::default()
        },
    );

    let module_cls: ClassDeclaration = get_class_declaration(program, "/entry.ts", class_name);
    let decorators = reflection_host
        .get_decorators_of_declaration(module_cls.node)
        .unwrap();
    let detected = handler
        .detect(&module_cls, Some(&decorators))
        .expect("Failed to recognize @NgModule");
    handler
        .analyze(&module_cls, &detected.metadata)
        .expect("analyze should not fail with fatal error")
}

fn get_reference_identifier_texts(references: &[R3Reference]) -> Vec<String> {
    references
        .iter()
        .map(|r| {
            is_wrapped_ts_node_expr(&r.value)
                .expect("expected WrappedNodeExpr")
                .text()
                .to_owned()
        })
        .collect()
}

#[test]
fn should_resolve_forward_ref() {
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                r"
          export const Component: any;
          export const NgModule: any;
          export declare function forwardRef(fn: () => any): any;
        ",
            ),
            (
                "/entry.ts",
                r"
          import {Component, forwardRef, NgModule} from '@angular/core';

          @Component({
            template: '',
          })
          export class TestComp {}

          @NgModule()
          export class TestModuleDependency {}

          @NgModule({
            declarations: [forwardRef(() => TestComp)],
            exports: [forwardRef(() => TestComp)],
            imports: [forwardRef(() => TestModuleDependency)]
          })
          export class TestModule {}
        ",
            ),
        ],
        None,
        true,
    );

    let analysis_out = analyze_ng_module(out.program, "TestModule", CompilationMode::Full);
    let analysis = analysis_out.analysis.expect("expected analysis");
    let R3NgModuleMetadata::Global(module_def) = &analysis.r#mod else {
        panic!("expected Global R3NgModuleMetadata");
    };

    assert_eq!(
        get_reference_identifier_texts(&module_def.declarations),
        vec!["TestComp"]
    );
    assert_eq!(
        get_reference_identifier_texts(&module_def.exports),
        vec!["TestComp"]
    );
    assert_eq!(
        get_reference_identifier_texts(&module_def.imports),
        vec!["TestModuleDependency"]
    );
}

#[test]
fn local_compilation_mode_should_not_produce_diagnostic_for_cross_file_imports() {
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export const NgModule: any;",
            ),
            (
                "/entry.ts",
                r"
                  import {NgModule} from '@angular/core';
                  import {SomeModule} from './some_where';

                  @NgModule({
                    imports: [SomeModule],
                  }) class TestModule {}
              ",
            ),
        ],
        None,
        false,
    );
    let res = analyze_ng_module(out.program, "TestModule", CompilationMode::Local);
    assert!(res.diagnostics.is_none());
}

#[test]
fn local_compilation_mode_should_not_produce_diagnostic_for_cross_file_exports() {
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export const NgModule: any;",
            ),
            (
                "/entry.ts",
                r"
                  import {NgModule} from '@angular/core';
                  import {SomeModule} from './some_where';

                  @NgModule({
                    exports: [SomeModule],
                  }) class TestModule {}
              ",
            ),
        ],
        None,
        false,
    );
    let res = analyze_ng_module(out.program, "TestModule", CompilationMode::Local);
    assert!(res.diagnostics.is_none());
}

#[test]
fn local_compilation_mode_should_not_produce_diagnostic_for_cross_file_declarations() {
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export const NgModule: any;",
            ),
            (
                "/entry.ts",
                r"
                  import {NgModule} from '@angular/core';
                  import {SomeComponent} from './some_where';

                  @NgModule({
                    declarations: [SomeComponent],
                  }) class TestModule {}
              ",
            ),
        ],
        None,
        false,
    );
    let res = analyze_ng_module(out.program, "TestModule", CompilationMode::Local);
    assert!(res.diagnostics.is_none());
}

#[test]
fn local_compilation_mode_should_not_produce_diagnostic_for_cross_file_bootstrap() {
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export const NgModule: any;",
            ),
            (
                "/entry.ts",
                r"
                  import {NgModule} from '@angular/core';
                  import {SomeComponent} from './some_where';

                  @NgModule({
                    bootstrap: [SomeComponent],
                  }) class TestModule {}
              ",
            ),
        ],
        None,
        false,
    );
    let res = analyze_ng_module(out.program, "TestModule", CompilationMode::Local);
    assert!(res.diagnostics.is_none());
}

#[test]
fn local_compilation_mode_should_not_produce_diagnostic_for_schemas() {
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export const NgModule: any; export const CUSTOM_ELEMENTS_SCHEMA: any;",
            ),
            (
                "/entry.ts",
                r"
                  import {NgModule, CUSTOM_ELEMENTS_SCHEMA} from '@angular/core';
                  import {SomeComponent} from './some_where';

                  @NgModule({
                    schemas: [CUSTOM_ELEMENTS_SCHEMA],
                  }) class TestModule {}
              ",
            ),
        ],
        None,
        false,
    );
    let res = analyze_ng_module(out.program, "TestModule", CompilationMode::Local);
    assert!(res.diagnostics.is_none());
}
