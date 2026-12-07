//! Port of `@angular/compiler-cli/src/ngtsc/annotations/ng_module/`.
//!
//! Reference: `_submodules/angular/packages/compiler-cli/src/ngtsc/annotations/ng_module/`

pub mod handler;
pub mod module_with_providers;

pub use crate::incremental::semantic_graph::symbols::{NgModuleSymbol, RemotelyScopedComponent};
pub use handler::{
    AnalysisOutput, CompilationMode, CompileResult, ConstructorDepError, ConstructorDeps,
    DecoratorHandler, DetectResult, HandlerPrecedence, InjectableClassRegistry, InjectableMeta,
    JitDeclarationRegistry, NgModuleAnalysis, NgModuleDecoratorHandler, NgModuleHandlerOptions,
    NgModuleResolution, NoopReferencesRegistry, ReferencesRegistry, ResolveResult,
    TopLevelImportedExpression,
};
pub use module_with_providers::{
    ModuleWithProvidersResolver, ResolvedModuleWithProviders, as_resolved_module_with_providers,
    create_module_with_providers_resolver, is_resolved_module_with_providers,
};

#[cfg(test)]
mod tests {
    use std::rc::Rc;
    use std::sync::Arc;

    use pretty_assertions::assert_eq;
    use tsrs_compiler::{Program, ProgramOptions, new_compiler_host, new_program};
    use tsrs_core::{
        CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate,
        tspath::ComparePathsOptions,
    };
    use tsrs_tsoptions::new_parsed_command_line;
    use tsrs_vfs::{FS, bundled, vfstest};

    use super::*;
    use crate::diagnostics::{ErrorCode, NgDiagnosticCategory, ng_error_code};
    use crate::file_system::testing::{MockOsKind, init_mock_file_system};
    use crate::imports::{
        AbsoluteModuleStrategy, LocalIdentifierStrategy, ModuleResolver, Reference,
        ReferenceEmitter, RelativePathStrategy,
    };
    use crate::metadata::{
        CompoundMetadataReader, CompoundMetadataRegistry, DirectiveMeta, DtsMetadataReader,
        ExportedProviderStatusResolver, LocalMetadataRegistry, MetadataReader, MetadataRegistry,
        PipeMeta,
    };
    use crate::partial_evaluator::PartialEvaluator;
    use crate::reflection::{ClassDeclaration, ReflectionHost, TypeScriptReflectionHost};
    use crate::scope::{LocalModuleScopeRegistry, MetadataDtsModuleScopeResolver};
    use crate::translator::{
        ImportManager, ImportManagerConfig, TranslatorOptions, print_node, translate_expression,
        translate_statements, translate_type,
    };

    const CORE_DTS: &str = r"
        export declare function NgModule(meta?: any): ClassDecorator;
        export declare function Component(meta?: any): ClassDecorator;
        export declare function Directive(meta?: any): ClassDecorator;
        export declare function Pipe(meta?: any): ClassDecorator;
        export declare function Injectable(meta?: any): ClassDecorator;
        export declare function forwardRef(fn: () => any): any;
        export interface SchemaMetadata { name: string; }
        export declare const CUSTOM_ELEMENTS_SCHEMA: SchemaMetadata;
        export declare const NO_ERRORS_SCHEMA: SchemaMetadata;
        export interface ModuleWithProviders<T> { ngModule: T; providers?: any[]; }
        export type ɵɵNgModuleDeclaration<T, Declarations, Imports, Exports> = unknown;
        export type ɵɵInjectorDeclaration<T> = unknown;
        export type ɵɵFactoryDeclaration<T, CtorDeps> = unknown;
    ";

    fn make_program(files: &[(&str, &str)]) -> &'static Program {
        init_mock_file_system(MockOsKind::Unix, Some("/"));
        let root_files: Vec<String> = files
            .iter()
            .filter(|(p, _)| !p.starts_with("/node_modules/"))
            .map(|(p, _)| (*p).to_owned())
            .collect();
        let vfs = vfstest::from_map(files.iter().map(|&(k, v)| (k, v)), true);
        let fs: Arc<dyn FS> = Arc::new(bundled::wrap_fs(vfs));

        let opts = P::new(CompilerOptions {
            target: ScriptTarget::ES2022,
            module: ModuleKind::ES_NEXT,
            module_resolution: ModuleResolutionKind::BUNDLER,
            experimental_decorators: Tristate::True,
            strict: Tristate::True,
            no_lib: Tristate::True,
            single_threaded: Tristate::True,
            ..CompilerOptions::default()
        });

        let cmd = P::new(new_parsed_command_line(
            opts,
            root_files,
            Vec::new(),
            ComparePathsOptions {
                use_case_sensitive_file_names: true,
                current_directory: "/".to_owned(),
            },
        ));

        let host = new_compiler_host("/", fs, &bundled::default_lib_path(), None, None, None);
        let mut prog_opts = ProgramOptions::new(cmd, host);
        prog_opts.single_threaded = Tristate::True;
        new_program(&tsrs_core::Context::background(), prog_opts).expect("background Context cannot be canceled")
    }

    fn get_class(program: &'static Program, file_name: &str, class_name: &str) -> ClassDeclaration {
        let sf = program
            .get_source_file(file_name)
            .unwrap_or_else(|| panic!("missing source file {file_name}"));
        for &stmt in sf.statements().nodes() {
            if let Some(cls) = ClassDeclaration::try_from_node(stmt)
                && cls.name == class_name
            {
                return cls;
            }
        }
        panic!("class {class_name} not found in {file_name}");
    }

    #[test]
    fn compiles_ng_module_full_partial_mwp_remote_scoping_and_dts_types() {
        let program = make_program(&[
            ("/node_modules/@angular/core/index.d.ts", CORE_DTS),
            (
                "/router.ts",
                r"
                import { NgModule, ModuleWithProviders } from '@angular/core';
                @NgModule({})
                export class RouterModule {
                    static forRoot(): ModuleWithProviders<RouterModule> {
                        return { ngModule: RouterModule, providers: [] };
                    }
                }
                ",
            ),
            (
                "/app.module.ts",
                r"
                import { NgModule, CUSTOM_ELEMENTS_SCHEMA, Injectable } from '@angular/core';
                import { RouterModule } from './router';

                @Injectable()
                export class AppService {}

                export class AppComponent {}
                export class HighlightDir {}
                export class UpperPipe {}

                @NgModule({
                    declarations: [AppComponent, HighlightDir, UpperPipe],
                    imports: [RouterModule.forRoot()],
                    exports: [HighlightDir, UpperPipe],
                    bootstrap: [AppComponent],
                    providers: [AppService],
                    schemas: [CUSTOM_ELEMENTS_SCHEMA],
                    id: 'app-root-mod',
                })
                export class AppModule {
                    constructor(svc: AppService) {}
                }
                ",
            ),
        ]);

        let host = TypeScriptReflectionHost::from_program(program);
        let evaluator = PartialEvaluator::new(&host, None);
        let local_meta = Rc::new(LocalMetadataRegistry::new());
        let dts_reader = Rc::new(DtsMetadataReader::new(TypeScriptReflectionHost::from_program(
            program,
        )));
        let full_reader: Rc<dyn MetadataReader> = Rc::new(CompoundMetadataReader::new(vec![
            Box::new(Rc::clone(&local_meta)),
            Box::new(Rc::clone(&dts_reader)),
        ]));
        let dts_scope = MetadataDtsModuleScopeResolver::new(Rc::clone(&dts_reader), None);
        let ref_emitter = ReferenceEmitter::new(vec![
            Box::new(LocalIdentifierStrategy::new()),
            Box::new(AbsoluteModuleStrategy::new(
                program,
                ModuleResolver::from_program(program),
                &host,
            )),
            Box::new(RelativePathStrategy::new(&host)),
        ]);
        let scope_reg = LocalModuleScopeRegistry::new(
            Rc::clone(&local_meta),
            Rc::clone(&full_reader),
            dts_scope,
            &ref_emitter,
            None,
        );
        let compound_reg = CompoundMetadataRegistry::new(vec![
            Box::new(Rc::clone(&local_meta)),
            Box::new(&scope_reg),
        ]);
        let inj_reg = InjectableClassRegistry::new(&host, false);
        let jit_reg = JitDeclarationRegistry::new();
        let noop_refs = NoopReferencesRegistry;
        let provider_resolver = ExportedProviderStatusResolver::new(&*full_reader);

        // Register AppService, AppComponent, HighlightDir, UpperPipe, and RouterModule
        let svc_cls = get_class(program, "/app.module.ts", "AppService");
        inj_reg.register_injectable(svc_cls, InjectableMeta::default());

        let app_cmp = get_class(program, "/app.module.ts", "AppComponent");
        let mut cmp_meta = DirectiveMeta::new(Reference::new(app_cmp.clone()));
        cmp_meta.is_component = true;
        cmp_meta.selector = Some("app-root".to_owned());
        compound_reg.register_directive_metadata(cmp_meta);

        let hl_dir = get_class(program, "/app.module.ts", "HighlightDir");
        let mut dir_meta = DirectiveMeta::new(Reference::new(hl_dir.clone()));
        dir_meta.selector = Some("[hl]".to_owned());
        compound_reg.register_directive_metadata(dir_meta);

        let up_pipe = get_class(program, "/app.module.ts", "UpperPipe");
        compound_reg.register_pipe_metadata(PipeMeta::new(
            Reference::new(up_pipe.clone()),
            Some("upper".to_owned()),
        ));

        let handler = NgModuleDecoratorHandler::new(
            &host,
            &evaluator,
            &*full_reader,
            &compound_reg,
            &scope_reg,
            &noop_refs,
            &provider_resolver,
            None,
            &ref_emitter,
            &inj_reg,
            None,
            None,
            &jit_reg,
            NgModuleHandlerOptions::default(),
        );

        // Analyze + register RouterModule first
        let router_cls = get_class(program, "/router.ts", "RouterModule");
        let router_decs = host.get_decorators_of_declaration(router_cls.node).unwrap();
        let router_det = handler.detect(&router_cls, Some(&router_decs)).unwrap();
        let router_out = handler.analyze(&router_cls, &router_det.metadata).unwrap();
        handler.register(&router_cls, router_out.analysis.as_ref().unwrap());

        // Analyze + register + resolve AppModule
        let app_mod = get_class(program, "/app.module.ts", "AppModule");
        let app_decs = host.get_decorators_of_declaration(app_mod.node).unwrap();
        let det = handler.detect(&app_mod, Some(&app_decs)).unwrap();
        let analyzed = handler.analyze(&app_mod, &det.metadata).unwrap();
        assert!(analyzed.diagnostics.is_none());
        let analysis = analyzed.analysis.unwrap();
        assert_eq!(analysis.declarations.len(), 3);
        assert_eq!(analysis.import_refs.len(), 1);
        assert_eq!(analysis.import_refs[0].node, router_cls);
        assert!(analysis.imports[0].has_module_with_providers);

        handler.register(&app_mod, &analysis);

        // Simulate remote scoping for AppComponent
        scope_reg.set_component_remote_scope(
            app_cmp,
            vec![Reference::new(hl_dir.node)],
            vec![Reference::new(up_pipe.node)],
        );

        let resolved = handler.resolve(&app_mod, &analysis).unwrap();
        assert!(resolved.diagnostics.is_none());
        let resolution = resolved.data.unwrap();
        assert_eq!(resolution.injector_imports.len(), 1);

        // Compile Full
        let full_results = handler
            .compile_full(&app_mod, &analysis, &resolution)
            .unwrap();
        assert_eq!(full_results.len(), 3);
        assert_eq!(full_results[0].name, "ɵfac");
        assert_eq!(full_results[1].name, "ɵmod");
        assert_eq!(full_results[2].name, "ɵinj");

        let app_sf = program.get_source_file("/app.module.ts").unwrap();
        let mut import_manager = ImportManager::new(ImportManagerConfig::default());
        let mod_init = print_node(translate_expression(
            app_sf,
            full_results[1].initializer.as_ref().unwrap(),
            &mut import_manager,
            TranslatorOptions::default(),
        ));
        assert!(mod_init.contains("ɵɵdefineNgModule"), "got: {mod_init}");
        assert!(mod_init.contains("bootstrap: [AppComponent]"), "got: {mod_init}");
        assert!(mod_init.contains("'app-root-mod'") || mod_init.contains("\"app-root-mod\""), "got: {mod_init}");

        let mod_stmts: String = translate_statements(
            app_sf,
            &full_results[1].statements,
            &mut import_manager,
            TranslatorOptions::default(),
        )
        .into_iter()
        .map(print_node)
        .collect::<Vec<_>>()
        .join("\n");
        assert!(mod_stmts.contains("ɵsetClassMetadata"), "got: {mod_stmts}");
        assert!(mod_stmts.contains("ɵɵsetNgModuleScope"), "got: {mod_stmts}");
        assert!(mod_stmts.contains("ɵɵregisterNgModuleType"), "got: {mod_stmts}");
        assert!(
            mod_stmts.contains("ɵɵsetComponentScope")
                && mod_stmts.contains("AppComponent")
                && mod_stmts.contains("HighlightDir")
                && mod_stmts.contains("UpperPipe"),
            "got: {mod_stmts}"
        );

        let inj_init = print_node(translate_expression(
            app_sf,
            full_results[2].initializer.as_ref().unwrap(),
            &mut import_manager,
            TranslatorOptions::default(),
        ));
        assert!(inj_init.contains("ɵɵdefineInjector"), "got: {inj_init}");

        // Verify .d.ts type emission for ɵmod and ɵinj
        let mod_type_ts = print_node(translate_type(
            &full_results[1].type_,
            app_sf,
            &host,
            &ref_emitter,
            &mut import_manager,
        ));
        assert!(
            mod_type_ts.contains("ɵɵNgModuleDeclaration<AppModule"),
            "unexpected ɵmod type: {mod_type_ts}"
        );
        let inj_type_ts = print_node(translate_type(
            &full_results[2].type_,
            app_sf,
            &host,
            &ref_emitter,
            &mut import_manager,
        ));
        assert!(
            inj_type_ts.contains("ɵɵInjectorDeclaration<AppModule>"),
            "unexpected ɵinj type: {inj_type_ts}"
        );

        // Compile Partial
        let partial_results = handler.compile_partial(&app_mod, &analysis, &resolution);
        let partial_mod = print_node(translate_expression(
            app_sf,
            partial_results[1].initializer.as_ref().unwrap(),
            &mut import_manager,
            TranslatorOptions::default(),
        ));
        assert!(partial_mod.contains("ɵɵngDeclareNgModule"), "got: {partial_mod}");
        let partial_inj = print_node(translate_expression(
            app_sf,
            partial_results[2].initializer.as_ref().unwrap(),
            &mut import_manager,
            TranslatorOptions::default(),
        ));
        assert!(partial_inj.contains("ɵɵngDeclareInjector"), "got: {partial_inj}");

        // Verify DynDecoratorHandler trait object compatibility
        let dyn_handler: &dyn crate::transform::DynDecoratorHandler = &handler;
        assert_eq!(dyn_handler.name(), "NgModuleDecoratorHandler");
        assert_eq!(dyn_handler.precedence(), HandlerPrecedence::Primary);
    }

    #[test]
    fn reports_standalone_declaration_standalone_bootstrap_and_module_id_warning() {
        let program = make_program(&[
            ("/node_modules/@angular/core/index.d.ts", CORE_DTS),
            (
                "/bad.module.ts",
                r"
                import { NgModule } from '@angular/core';
                declare const module: { id: string };

                export class StandaloneCmp {}

                @NgModule({
                    declarations: [StandaloneCmp],
                    bootstrap: [StandaloneCmp],
                    id: module.id,
                })
                export class BadModule {}
                ",
            ),
        ]);

        let host = TypeScriptReflectionHost::from_program(program);
        let evaluator = PartialEvaluator::new(&host, None);
        let local_meta = Rc::new(LocalMetadataRegistry::new());
        let full_reader: Rc<dyn MetadataReader> = Rc::clone(&local_meta) as _;
        let dts_reader = Rc::new(DtsMetadataReader::new(TypeScriptReflectionHost::from_program(
            program,
        )));
        let dts_scope = MetadataDtsModuleScopeResolver::new(dts_reader, None);
        let ref_emitter = ReferenceEmitter::new(vec![Box::new(LocalIdentifierStrategy::new())]);
        let scope_reg = LocalModuleScopeRegistry::new(
            Rc::clone(&local_meta),
            Rc::clone(&full_reader),
            dts_scope,
            &ref_emitter,
            None,
        );
        let compound_reg = CompoundMetadataRegistry::new(vec![
            Box::new(Rc::clone(&local_meta)),
            Box::new(&scope_reg),
        ]);
        let inj_reg = InjectableClassRegistry::new(&host, false);
        let jit_reg = JitDeclarationRegistry::new();
        let noop_refs = NoopReferencesRegistry;
        let provider_resolver = ExportedProviderStatusResolver::new(&*full_reader);

        let sa_cmp = get_class(program, "/bad.module.ts", "StandaloneCmp");
        let mut cmp_meta = DirectiveMeta::new(Reference::new(sa_cmp));
        cmp_meta.is_component = true;
        cmp_meta.is_standalone = true;
        cmp_meta.selector = Some("sa-cmp".to_owned());
        compound_reg.register_directive_metadata(cmp_meta);

        let handler = NgModuleDecoratorHandler::new(
            &host,
            &evaluator,
            &*full_reader,
            &compound_reg,
            &scope_reg,
            &noop_refs,
            &provider_resolver,
            None,
            &ref_emitter,
            &inj_reg,
            None,
            None,
            &jit_reg,
            NgModuleHandlerOptions::default(),
        );

        let bad_mod = get_class(program, "/bad.module.ts", "BadModule");
        let decs = host.get_decorators_of_declaration(bad_mod.node).unwrap();
        let det = handler.detect(&bad_mod, Some(&decs)).unwrap();
        let analyzed = handler.analyze(&bad_mod, &det.metadata).unwrap();
        let analyze_diags = analyzed.diagnostics.expect("expected analyze diagnostics");
        assert!(
            analyze_diags
                .iter()
                .any(|d| d.code == ng_error_code(ErrorCode::NgModuleBootstrapIsStandalone))
        );
        assert!(analyze_diags.iter().any(|d| {
            d.code == ng_error_code(ErrorCode::WarnNgModuleIdUnnecessary)
                && d.category == NgDiagnosticCategory::Warning
        }));

        let analysis = analyzed.analysis.unwrap();
        handler.register(&bad_mod, &analysis);
        let resolved = handler.resolve(&bad_mod, &analysis).unwrap();
        let resolve_diags = resolved.diagnostics.expect("expected resolve diagnostics");
        assert!(
            resolve_diags
                .iter()
                .any(|d| d.code == ng_error_code(ErrorCode::NgModuleDeclarationIsStandalone))
        );
    }
}
