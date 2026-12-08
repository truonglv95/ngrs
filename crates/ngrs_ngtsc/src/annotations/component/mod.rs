//! Port of `@angular/compiler-cli/src/ngtsc/annotations/component/`.
//!
//! Reference: `_submodules/angular/packages/compiler-cli/src/ngtsc/annotations/component/`

pub mod animations;
pub mod diagnostics;
pub mod foreign_component;
pub mod handler;
pub mod metadata;
mod parallel_worker;
pub mod resources;
pub mod symbol;
pub mod util;

pub use animations::{AnimationsAnalysis, analyze_template_for_animations};
pub use diagnostics::{check_custom_element_selector_for_errors, make_cyclic_import_info};
pub use foreign_component::analyze_foreign_component_features;
pub use handler::{ComponentDecoratorHandler, ComponentHandlerOptions};
pub use metadata::{
    ComponentAnalysisData, ComponentResolutionData, DeferredComponentDependency,
    ForeignComponentMeta, HostBindingNodes,
};
pub use resources::{
    CommonTemplateDeclaration, CompilerResourceLoaderAdapter, ComponentResourceLoader,
    ExternalTemplateDeclaration, ExtractTemplateOptions, ExtractedComponentResources,
    InlineTemplateDeclaration, ParsedComponentTemplate, ParsedTemplateWithSource,
    ResourceTypeForDiagnostics, SourceMapping, StyleUrlMeta, TemplateDeclaration,
    TemplateRelatedMessage, create_empty_template, extract_component_resources,
    extract_component_style_urls, extract_inline_style_resources, extract_template,
    extract_template_style_urls, get_template_declaration_node_for_error, get_template_diagnostics,
    make_resource_not_found_error, make_template_diagnostic, parse_directive_styles,
    parse_extracted_template, parse_template_declaration, preload_and_parse_template,
    transform_decorator_resources,
};
pub use symbol::ComponentSymbol;
pub use util::{
    ExtractedDirectiveData, ExtractedDirectiveOutcome, ExtractedForeignImports, FlattenedImports,
    LegacyAnimationTriggerResolver, collect_legacy_animation_names, compile_input_transform_fields,
    create_source_span, extract_class_debug_info, extract_component_directive_metadata,
    extract_foreign_imports_from_ast, extract_host_binding_resources, get_directive_diagnostics,
    is_legacy_angular_animations_reference, legacy_animation_trigger_resolver,
    resolve_encapsulation_enum_value_locally, resolve_enum_value, resolve_imported_file,
    to_factory_metadata, validate_and_flatten_component_imports, validate_host_directives,
};

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::Arc;

    use ngrs_compiler::constant_pool::ConstantPool;
    use ngrs_compiler::render3::view::api::DeclarationListEmitMode;
    use pretty_assertions::assert_eq;
    use rustc_hash::FxHashMap;
    use tsrs_compiler::{Program, ProgramOptions, new_compiler_host, new_program};
    use tsrs_core::{
        CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate,
        tspath::ComparePathsOptions,
    };
    use tsrs_tsoptions::new_parsed_command_line;
    use tsrs_vfs::{FS, bundled, vfstest};

    use super::super::ng_module::{
        InjectableClassRegistry, JitDeclarationRegistry, NgModuleDecoratorHandler,
        NgModuleHandlerOptions, NoopReferencesRegistry,
    };
    use super::*;
    use crate::cycles::{CycleAnalyzer, CycleHandlingStrategy, ImportGraph};
    use crate::diagnostics::{ErrorCode, ng_error_code};
    use crate::file_system::testing::{MockOsKind, init_mock_file_system};
    use crate::imports::{
        AbsoluteModuleStrategy, DeferredSymbolTracker, ImportedSymbolsTracker,
        LocalIdentifierStrategy, ModuleResolver, Reference, ReferenceEmitter,
        RelativePathStrategy,
    };
    use crate::metadata::{
        CompoundMetadataReader, CompoundMetadataRegistry, DirectiveMeta, DtsMetadataReader,
        ExportedProviderStatusResolver, LocalMetadataRegistry, MetadataReader, MetadataRegistry,
        PipeMeta, ResourceRegistry,
    };
    use crate::partial_evaluator::PartialEvaluator;
    use crate::reflection::{ClassDeclaration, ReflectionHost, TypeScriptReflectionHost};
    use crate::resource::{AdapterResourceLoader, ResourceHost};
    use crate::scope::{
        ComponentScopeReader, CompoundComponentScopeReader, LocalModuleScopeRegistry,
        MetadataDtsModuleScopeResolver, StandaloneComponentScopeReader,
    };
    use crate::translator::{
        ImportManager, ImportManagerConfig, TranslatorOptions, print_node, translate_expression,
        translate_statements, translate_type,
    };

    const CORE_DTS: &str = r"
        export declare function Component(meta: any): ClassDecorator;
        export declare function Directive(meta?: any): ClassDecorator;
        export declare function Pipe(meta: any): ClassDecorator;
        export declare function NgModule(meta?: any): ClassDecorator;
        export declare function Injectable(meta?: any): ClassDecorator;
        export declare function Input(opts?: any): PropertyDecorator;
        export declare function Output(alias?: string): PropertyDecorator;
        export declare function forwardRef(fn: () => any): any;
        export declare const input: {
            <T>(initial?: T): () => T;
            required<T>(opts?: { alias?: string }): () => T;
        };
        export declare function output<T = void>(opts?: { alias?: string }): any;
        export enum ViewEncapsulation {
            Emulated = 0,
            None = 2,
            ShadowDom = 3,
            ExperimentalIsolatedShadowDom = 4,
        }
        export enum ChangeDetectionStrategy {
            OnPush = 0,
            Default = 1,
        }
        export interface SchemaMetadata { name: string; }
        export declare const CUSTOM_ELEMENTS_SCHEMA: SchemaMetadata;
        export type ɵɵComponentDeclaration<
            T,
            Selector,
            ExportAs,
            InputMap,
            OutputMap,
            QueryFields,
            NgContentSelectors,
            IsStandalone = false,
            HostDirectives = never
        > = unknown;
        export type ɵɵFactoryDeclaration<T, CtorDeps> = unknown;
    ";

    #[derive(Default)]
    struct MapResourceHost {
        files: FxHashMap<String, String>,
    }

    impl ResourceHost for MapResourceHost {
        fn read_resource(&self, file_name: &str) -> Result<String, String> {
            self.files
                .get(file_name)
                .cloned()
                .ok_or_else(|| format!("ENOENT: {file_name}"))
        }

        fn file_exists(&self, file_name: &str) -> bool {
            self.files.contains_key(file_name)
        }

        fn get_current_directory(&self) -> String {
            "/".to_owned()
        }
    }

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
    fn compiles_standalone_component_with_external_resources_defer_and_dts_types() {
        let program = make_program(&[
            ("/node_modules/@angular/core/index.d.ts", CORE_DTS),
            (
                "/lazy.cmp.ts",
                r"
                import { Component } from '@angular/core';
                @Component({ selector: 'lazy-card', standalone: true, template: '<p>Lazy</p>' })
                export class LazyCardCmp {}
                ",
            ),
            (
                "/app.cmp.ts",
                r"
                import { Component, ChangeDetectionStrategy, ViewEncapsulation, input, output } from '@angular/core';
                import { LazyCardCmp } from './lazy.cmp';

                export class BadgeDir {}
                export class UpperPipe {}

                @Component({
                    selector: 'app-root',
                    standalone: true,
                    imports: [BadgeDir, UpperPipe, LazyCardCmp],
                    templateUrl: './app.cmp.html',
                    styleUrl: './app.cmp.css',
                    changeDetection: ChangeDetectionStrategy.OnPush,
                    encapsulation: ViewEncapsulation.Emulated,
                })
                export class AppComponent {
                    readonly title = input.required<string>();
                    readonly saved = output<boolean>();
                }
                ",
            ),
        ]);

        let mut res_host = MapResourceHost::default();
        res_host.files.insert(
            "/app.cmp.html".to_owned(),
            "<div [badge]=\"title()\">{{ title() | upper }}</div>@defer {<lazy-card></lazy-card>}"
                .to_owned(),
        );
        res_host
            .files
            .insert("/app.cmp.css".to_owned(), ".box { color: red; }".to_owned());
        let res_loader = AdapterResourceLoader::with_default_options(res_host);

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
        let dts_scope_for_mod = MetadataDtsModuleScopeResolver::new(Rc::clone(&dts_reader), None);
        let dts_scope_for_sa = MetadataDtsModuleScopeResolver::new(Rc::clone(&dts_reader), None);
        let ref_emitter = ReferenceEmitter::new(vec![
            Box::new(LocalIdentifierStrategy::new()),
            Box::new(AbsoluteModuleStrategy::new(
                program,
                ModuleResolver::from_program(program),
                &host,
            )),
            Box::new(RelativePathStrategy::new(&host)),
        ]);
        let scope_reg = Rc::new(LocalModuleScopeRegistry::new(
            Rc::clone(&local_meta),
            Rc::clone(&full_reader),
            dts_scope_for_mod,
            &ref_emitter,
            None,
        ));
        let standalone_reader =
            StandaloneComponentScopeReader::new(Rc::clone(&full_reader), &scope_reg, dts_scope_for_sa);
        let scope_reader = CompoundComponentScopeReader::new(vec![
            Box::new(Rc::clone(&scope_reg)),
            Box::new(standalone_reader),
        ]);
        let compound_reg = CompoundMetadataRegistry::new(vec![
            Box::new(Rc::clone(&local_meta)),
            Box::new(Rc::clone(&scope_reg)),
        ]);

        let badge_cls = get_class(program, "/app.cmp.ts", "BadgeDir");
        let mut badge_meta = DirectiveMeta::new(Reference::new(badge_cls));
        badge_meta.selector = Some("[badge]".to_owned());
        badge_meta.is_standalone = true;
        compound_reg.register_directive_metadata(badge_meta);

        let upper_cls = get_class(program, "/app.cmp.ts", "UpperPipe");
        let mut upper_meta = PipeMeta::new(Reference::new(upper_cls), Some("upper".to_owned()));
        upper_meta.is_standalone = true;
        compound_reg.register_pipe_metadata(upper_meta);

        let res_reg = ResourceRegistry::new();
        let mod_resolver = ModuleResolver::from_program(program);
        let cycle_analyzer = CycleAnalyzer::new(ImportGraph::from_program_noop(program));
        let noop_refs = NoopReferencesRegistry;
        let inj_reg = InjectableClassRegistry::new(&host, false);
        let import_tracker = ImportedSymbolsTracker::new();
        let defer_tracker = RefCell::new(DeferredSymbolTracker::from_program(program, false));
        let jit_reg = JitDeclarationRegistry::new();

        let handler = ComponentDecoratorHandler::new(
            &host,
            &evaluator,
            &compound_reg,
            &*full_reader,
            &scope_reader,
            &scope_reg,
            &res_reg,
            &res_loader,
            &mod_resolver,
            &cycle_analyzer,
            &ref_emitter,
            &noop_refs,
            None,
            &inj_reg,
            None,
            None,
            &import_tracker,
            Some(&defer_tracker),
            None,
            &jit_reg,
            ComponentHandlerOptions::default(),
        );

        // Analyze + register LazyCardCmp first
        let lazy_cls = get_class(program, "/lazy.cmp.ts", "LazyCardCmp");
        let lazy_decs = host.get_decorators_of_declaration(lazy_cls.node).unwrap();
        let lazy_det = handler.detect(&lazy_cls, Some(&lazy_decs)).unwrap();
        let lazy_out = handler.analyze(&lazy_cls, &lazy_det.metadata).unwrap();
        handler.register(&lazy_cls, lazy_out.analysis.as_ref().unwrap());

        // Preanalyze + analyze + register + resolve AppComponent
        let app_cls = get_class(program, "/app.cmp.ts", "AppComponent");
        let app_decs = host.get_decorators_of_declaration(app_cls.node).unwrap();
        let app_det = handler.detect(&app_cls, Some(&app_decs)).unwrap();
        assert!(handler.preanalyze(&app_cls, &app_det.metadata).unwrap());

        let analyzed = handler.analyze(&app_cls, &app_det.metadata).unwrap();
        assert!(
            analyzed.diagnostics.is_none(),
            "unexpected diagnostics: {:?}",
            analyzed.diagnostics
        );
        let analysis = analyzed.analysis.unwrap();
        let sym = handler.symbol(&app_cls, &analysis);
        handler.register(&app_cls, &analysis);

        // Verify ResourceRegistry registered external template & stylesheet
        assert!(res_reg.get_template(&app_cls).unwrap().path.is_some());
        assert_eq!(res_reg.get_styles(&app_cls).len(), 1);

        let resolved = handler.resolve(&app_cls, &analysis, &sym).unwrap();
        assert!(
            resolved.diagnostics.is_none(),
            "unexpected resolve diagnostics: {:?}",
            resolved.diagnostics
        );
        let resolution = resolved.data.unwrap();
        assert_eq!(
            resolution.declaration_list_emit_mode,
            DeclarationListEmitMode::Direct
        );
        // Eager declarations = BadgeDir + UpperPipe (LazyCardCmp is inside @defer!)
        assert_eq!(resolution.declarations.len(), 2);
        assert_eq!(resolution.defer_per_block_dependencies.len(), 1);
        assert_eq!(resolution.defer_per_block_dependencies[0].1.len(), 1);

        // Compile Full
        let app_sf = program.get_source_file("/app.cmp.ts").unwrap();
        let mut import_manager = ImportManager::new(ImportManagerConfig::default());
        let mut pool = ConstantPool::default();
        let full_res = handler.compile_full(&app_cls, &analysis, &resolution, &mut pool);
        assert_eq!(full_res[0].name, "ɵfac");
        assert_eq!(full_res[1].name, "ɵcmp");
        let cmp_js = print_node(translate_expression(
            app_sf,
            full_res[1].initializer.as_ref().unwrap(),
            &mut import_manager,
            TranslatorOptions::default(),
        ));
        assert!(cmp_js.contains("ɵɵdefineComponent"), "got: {cmp_js}");
        assert!(cmp_js.contains("_ngcontent-%COMP%"), "got: {cmp_js}");

        let pool_stmts: String = translate_statements(
            app_sf,
            &pool.statements,
            &mut import_manager,
            TranslatorOptions::default(),
        )
        .into_iter()
        .map(print_node)
        .collect::<Vec<_>>()
        .join("\n");
        let all_js = format!("{pool_stmts}\n{cmp_js}");
        assert!(
            all_js.contains("import(\"./lazy.cmp\")") || all_js.contains("import('./lazy.cmp')"),
            "expected dynamic import for @defer LazyCardCmp, got: {all_js}"
        );
        assert!(all_js.contains("LazyCardCmp"), "got: {all_js}");

        let cmp_stmts: String = translate_statements(
            app_sf,
            &full_res[1].statements,
            &mut import_manager,
            TranslatorOptions::default(),
        )
        .into_iter()
        .map(print_node)
        .collect::<Vec<_>>()
        .join("\n");
        assert!(cmp_stmts.contains("ɵsetClassMetadataAsync"), "got: {cmp_stmts}");

        // Verify .d.ts `ɵcmp` type generation
        let cmp_type_ts = print_node(translate_type(
            &full_res[1].type_,
            app_sf,
            &host,
            &ref_emitter,
            &mut import_manager,
        ));
        assert!(
            cmp_type_ts.contains("ɵɵComponentDeclaration<AppComponent, \"app-root\""),
            "unexpected ɵcmp type: {cmp_type_ts}"
        );

        // Compile Partial
        let partial_res = handler.compile_partial(&app_cls, &analysis, &resolution);
        let partial_js = print_node(translate_expression(
            app_sf,
            partial_res[1].initializer.as_ref().unwrap(),
            &mut import_manager,
            TranslatorOptions::default(),
        ));
        assert!(partial_js.contains("ɵɵngDeclareComponent"), "got: {partial_js}");
        assert!(partial_js.contains("deferBlockDependencies"), "got: {partial_js}");

        // Verify DynDecoratorHandler trait object compatibility
        let dyn_handler: &dyn crate::transform::DynDecoratorHandler = &handler;
        assert_eq!(dyn_handler.name(), "ComponentDecoratorHandler");
        assert!(dyn_handler
            .analyze_erased(&app_cls, &crate::transform::TraitData::new(app_det.metadata))
            .unwrap()
            .is_standalone);
    }

    #[test]
    fn supports_closure_and_runtime_resolved_emit_modes_and_foreign_component_diagnostics() {
        let program = make_program(&[
            ("/node_modules/@angular/core/index.d.ts", CORE_DTS),
            (
                "/forward.cmp.ts",
                r#"
                import { Component, forwardRef } from '@angular/core';

                @Component({
                    selector: 'host-cmp',
                    standalone: true,
                    imports: [forwardRef(() => ForwardChildCmp)],
                    template: '<fwd-child></fwd-child>',
                })
                export class HostCmp {}

                @Component({
                    selector: 'fwd-child',
                    standalone: true,
                    template: '<span>fwd</span>',
                })
                export class ForwardChildCmp {}

                declare function ReactCard(props: any): any;
                declare function reactImport(cmp: any): any;

                @Component({
                    selector: 'foreign-host',
                    standalone: true,
                    foreignImports: [reactImport(ReactCard)],
                    template: '<ReactCard (click)="onClick()" [title]="1">@content (title) {<span>bad</span>}</ReactCard>@content (orphan) {<i>x</i>}',
                })
                export class ForeignHostCmp {}
                "#,
            ),
        ]);

        let res_loader = AdapterResourceLoader::with_default_options(MapResourceHost::default());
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
        let ref_emitter = ReferenceEmitter::new(vec![Box::new(LocalIdentifierStrategy::new())]);
        let scope_reg = Rc::new(LocalModuleScopeRegistry::new(
            Rc::clone(&local_meta),
            Rc::clone(&full_reader),
            MetadataDtsModuleScopeResolver::new(Rc::clone(&dts_reader), None),
            &ref_emitter,
            None,
        ));
        let standalone_reader = StandaloneComponentScopeReader::new(
            Rc::clone(&full_reader),
            &scope_reg,
            MetadataDtsModuleScopeResolver::new(Rc::clone(&dts_reader), None),
        );
        let scope_reader = CompoundComponentScopeReader::new(vec![
            Box::new(Rc::clone(&scope_reg)),
            Box::new(standalone_reader),
        ]);
        let compound_reg = CompoundMetadataRegistry::new(vec![
            Box::new(Rc::clone(&local_meta)),
            Box::new(Rc::clone(&scope_reg)),
        ]);
        let res_reg = ResourceRegistry::new();
        let mod_resolver = ModuleResolver::from_program(program);
        let cycle_analyzer = CycleAnalyzer::new(ImportGraph::from_program_noop(program));
        let noop_refs = NoopReferencesRegistry;
        let inj_reg = InjectableClassRegistry::new(&host, false);
        let import_tracker = ImportedSymbolsTracker::new();
        let jit_reg = JitDeclarationRegistry::new();

        let handler = ComponentDecoratorHandler::new(
            &host,
            &evaluator,
            &compound_reg,
            &*full_reader,
            &scope_reader,
            &scope_reg,
            &res_reg,
            &res_loader,
            &mod_resolver,
            &cycle_analyzer,
            &ref_emitter,
            &noop_refs,
            None,
            &inj_reg,
            None,
            None,
            &import_tracker,
            None,
            None,
            &jit_reg,
            ComponentHandlerOptions::default(),
        );

        // 1) Forward reference triggers DeclarationListEmitMode::Closure
        let host_cls = get_class(program, "/forward.cmp.ts", "HostCmp");
        let fwd_cls = get_class(program, "/forward.cmp.ts", "ForwardChildCmp");
        for cls in [&host_cls, &fwd_cls] {
            let decs = host.get_decorators_of_declaration(cls.node).unwrap();
            let det = handler.detect(cls, Some(&decs)).unwrap();
            let out = handler.analyze(cls, &det.metadata).unwrap();
            handler.register(cls, out.analysis.as_ref().unwrap());
        }
        let host_decs = host.get_decorators_of_declaration(host_cls.node).unwrap();
        let host_det = handler.detect(&host_cls, Some(&host_decs)).unwrap();
        let host_analysis = handler
            .analyze(&host_cls, &host_det.metadata)
            .unwrap()
            .analysis
            .unwrap();
        let host_sym = handler.symbol(&host_cls, &host_analysis);
        let host_res = handler
            .resolve(&host_cls, &host_analysis, &host_sym)
            .unwrap()
            .data
            .unwrap();
        assert_eq!(
            host_res.declaration_list_emit_mode,
            DeclarationListEmitMode::Closure
        );

        // 2) Local compilation mode triggers DeclarationListEmitMode::RuntimeResolved
        let local_opts = ComponentHandlerOptions {
            compilation_mode: super::super::ng_module::CompilationMode::Local,
            ..ComponentHandlerOptions::default()
        };
        let local_handler = ComponentDecoratorHandler::new(
            &host,
            &evaluator,
            &compound_reg,
            &*full_reader,
            &scope_reader,
            &scope_reg,
            &res_reg,
            &res_loader,
            &mod_resolver,
            &cycle_analyzer,
            &ref_emitter,
            &noop_refs,
            None,
            &inj_reg,
            None,
            None,
            &import_tracker,
            None,
            None,
            &jit_reg,
            local_opts,
        );
        let local_res = local_handler
            .resolve(&host_cls, &host_analysis, &host_sym)
            .unwrap()
            .data
            .unwrap();
        assert_eq!(
            local_res.declaration_list_emit_mode,
            DeclarationListEmitMode::RuntimeResolved
        );

        // 3) Foreign component feature validation reports unsupported event, conflicting prop/@content, and misplaced @content
        let foreign_cls = get_class(program, "/forward.cmp.ts", "ForeignHostCmp");
        let foreign_decs = host.get_decorators_of_declaration(foreign_cls.node).unwrap();
        let foreign_det = handler.detect(&foreign_cls, Some(&foreign_decs)).unwrap();
        let foreign_out = handler.analyze(&foreign_cls, &foreign_det.metadata).unwrap();
        let foreign_diags = foreign_out
            .diagnostics
            .expect("expected foreign component diagnostics");
        assert!(foreign_diags.iter().any(|d| {
            d.code == ng_error_code(ErrorCode::ForeignComponentUnsupportedBinding)
        }));
        assert!(foreign_diags.iter().any(|d| {
            d.code == ng_error_code(ErrorCode::ConflictingContentAndProperty)
        }));
        assert!(foreign_diags.iter().any(|d| {
            d.code == ng_error_code(ErrorCode::InvalidContentPlacement)
        }));
    }

    #[test]
    fn falls_back_to_remote_scoping_on_import_cycle_and_errors_when_configured() {
        // `/child.ts` imports `/parent.ts`, and `/parent.ts` declares `ParentCmp` whose template
        // uses `<child-cmp>` from `AppModule` -> importing `/child.ts` into `/parent.ts` would create
        // a cycle!
        let program = make_program(&[
            ("/node_modules/@angular/core/index.d.ts", CORE_DTS),
            (
                "/parent.ts",
                r"
                import { Component } from '@angular/core';
                @Component({
                    selector: 'parent-cmp',
                    standalone: false,
                    template: '<child-cmp></child-cmp>',
                })
                export class ParentCmp {}
                ",
            ),
            (
                "/child.ts",
                r"
                import { Component } from '@angular/core';
                import { ParentCmp } from './parent';
                export const REF_PARENT = ParentCmp;
                @Component({
                    selector: 'child-cmp',
                    standalone: false,
                    template: '<span>child</span>',
                })
                export class ChildCmp {}
                ",
            ),
            (
                "/app.module.ts",
                r"
                import { NgModule } from '@angular/core';
                import { ParentCmp } from './parent';
                import { ChildCmp } from './child';
                @NgModule({
                    declarations: [ParentCmp, ChildCmp],
                })
                export class AppModule {}
                ",
            ),
        ]);

        let res_loader = AdapterResourceLoader::with_default_options(MapResourceHost::default());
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
            Box::new(RelativePathStrategy::new(&host)),
        ]);
        let scope_reg = Rc::new(LocalModuleScopeRegistry::new(
            Rc::clone(&local_meta),
            Rc::clone(&full_reader),
            dts_scope,
            &ref_emitter,
            None,
        ));
        let compound_reg = CompoundMetadataRegistry::new(vec![
            Box::new(Rc::clone(&local_meta)),
            Box::new(Rc::clone(&scope_reg)),
        ]);
        let res_reg = ResourceRegistry::new();
        let mod_resolver = ModuleResolver::from_program(program);
        let cycle_analyzer = CycleAnalyzer::new(ImportGraph::from_program_noop(program));
        let noop_refs = NoopReferencesRegistry;
        let inj_reg = InjectableClassRegistry::new(&host, false);
        let import_tracker = ImportedSymbolsTracker::new();
        let jit_reg = JitDeclarationRegistry::new();
        let provider_resolver = ExportedProviderStatusResolver::new(&*full_reader);

        let cmp_handler = ComponentDecoratorHandler::new(
            &host,
            &evaluator,
            &compound_reg,
            &*full_reader,
            &*scope_reg,
            &scope_reg,
            &res_reg,
            &res_loader,
            &mod_resolver,
            &cycle_analyzer,
            &ref_emitter,
            &noop_refs,
            None,
            &inj_reg,
            None,
            None,
            &import_tracker,
            None,
            None,
            &jit_reg,
            ComponentHandlerOptions::default(),
        );
        let mod_handler = NgModuleDecoratorHandler::new(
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

        let parent_cls = get_class(program, "/parent.ts", "ParentCmp");
        let child_cls = get_class(program, "/child.ts", "ChildCmp");
        let mod_cls = get_class(program, "/app.module.ts", "AppModule");

        let p_det = cmp_handler
            .detect(&parent_cls, host.get_decorators_of_declaration(parent_cls.node).as_deref())
            .unwrap();
        let p_analysis = cmp_handler
            .analyze(&parent_cls, &p_det.metadata)
            .unwrap()
            .analysis
            .unwrap();
        let p_sym = cmp_handler.symbol(&parent_cls, &p_analysis);
        cmp_handler.register(&parent_cls, &p_analysis);

        let c_det = cmp_handler
            .detect(&child_cls, host.get_decorators_of_declaration(child_cls.node).as_deref())
            .unwrap();
        let c_analysis = cmp_handler
            .analyze(&child_cls, &c_det.metadata)
            .unwrap()
            .analysis
            .unwrap();
        cmp_handler.register(&child_cls, &c_analysis);

        let m_det = mod_handler
            .detect(&mod_cls, host.get_decorators_of_declaration(mod_cls.node).as_deref())
            .unwrap();
        let m_analysis = mod_handler
            .analyze(&mod_cls, &m_det.metadata)
            .unwrap()
            .analysis
            .unwrap();
        mod_handler.register(&mod_cls, &m_analysis);

        // 1) With default UseRemoteScoping: resolves cleanly and records remote scope on ParentCmp!
        let p_resolved = cmp_handler.resolve(&parent_cls, &p_analysis, &p_sym).unwrap();
        assert!(p_resolved.diagnostics.is_none());
        assert!(p_sym.is_remotely_scoped());
        assert!(p_resolved.data.unwrap().declarations.is_empty());
        assert!(scope_reg.get_remote_scope(&parent_cls).is_some());

        // 2) With CycleHandlingStrategy::Error: raises ErrorCode::ImportCycleDetected!
        let err_opts = ComponentHandlerOptions {
            cycle_handling_strategy: CycleHandlingStrategy::Error,
            ..ComponentHandlerOptions::default()
        };
        let strict_handler = ComponentDecoratorHandler::new(
            &host,
            &evaluator,
            &compound_reg,
            &*full_reader,
            &*scope_reg,
            &scope_reg,
            &res_reg,
            &res_loader,
            &mod_resolver,
            &cycle_analyzer,
            &ref_emitter,
            &noop_refs,
            None,
            &inj_reg,
            None,
            None,
            &import_tracker,
            None,
            None,
            &jit_reg,
            err_opts,
        );
        let cycle_err = strict_handler
            .resolve(&parent_cls, &p_analysis, &p_sym)
            .unwrap_err();
        assert_eq!(cycle_err.code, ErrorCode::ImportCycleDetected);
    }

    #[test]
    fn validates_shadow_dom_selector_and_animations_conflict() {
        assert!(check_custom_element_selector_for_errors("my-widget").is_none());
        assert!(check_custom_element_selector_for_errors("widget").is_some());
        assert!(check_custom_element_selector_for_errors("My-Widget").is_some());
        assert!(check_custom_element_selector_for_errors("123-widget").is_some());

        let program = make_program(&[
            ("/node_modules/@angular/core/index.d.ts", CORE_DTS),
            (
                "/bad.cmp.ts",
                r#"
                import { Component, ViewEncapsulation } from '@angular/core';
                @Component({
                    selector: 'invalidselector',
                    standalone: true,
                    encapsulation: ViewEncapsulation.ShadowDom,
                    animations: [],
                    template: '<div animate.enter="fade-in"></div>',
                })
                export class BadCmp {}
                "#,
            ),
        ]);

        let res_loader = AdapterResourceLoader::with_default_options(MapResourceHost::default());
        let host = TypeScriptReflectionHost::from_program(program);
        let evaluator = PartialEvaluator::new(&host, None);
        let local_meta = Rc::new(LocalMetadataRegistry::new());
        let dts_reader = Rc::new(DtsMetadataReader::new(TypeScriptReflectionHost::from_program(
            program,
        )));
        let dts_scope = MetadataDtsModuleScopeResolver::new(dts_reader, None);
        let ref_emitter = ReferenceEmitter::new(vec![Box::new(LocalIdentifierStrategy::new())]);
        let scope_reg = LocalModuleScopeRegistry::new(
            Rc::clone(&local_meta),
            Rc::clone(&local_meta),
            dts_scope,
            &ref_emitter,
            None,
        );
        let res_reg = ResourceRegistry::new();
        let mod_resolver = ModuleResolver::from_program(program);
        let cycle_analyzer = CycleAnalyzer::new(ImportGraph::from_program_noop(program));
        let noop_refs = NoopReferencesRegistry;
        let inj_reg = InjectableClassRegistry::new(&host, false);
        let import_tracker = ImportedSymbolsTracker::new();
        let jit_reg = JitDeclarationRegistry::new();

        let handler = ComponentDecoratorHandler::new(
            &host,
            &evaluator,
            &*local_meta,
            &*local_meta,
            &scope_reg,
            &scope_reg,
            &res_reg,
            &res_loader,
            &mod_resolver,
            &cycle_analyzer,
            &ref_emitter,
            &noop_refs,
            None,
            &inj_reg,
            None,
            None,
            &import_tracker,
            None,
            None,
            &jit_reg,
            ComponentHandlerOptions::default(),
        );

        let bad_cls = get_class(program, "/bad.cmp.ts", "BadCmp");
        let det = handler
            .detect(&bad_cls, host.get_decorators_of_declaration(bad_cls.node).as_deref())
            .unwrap();
        let out = handler.analyze(&bad_cls, &det.metadata).unwrap();
        let diags = out.diagnostics.expect("expected diagnostics");
        assert!(diags.iter().any(|d| {
            d.code == ng_error_code(ErrorCode::ComponentInvalidShadowDomSelector)
        }));
        assert!(
            diags
                .iter()
                .any(|d| d.code == ng_error_code(ErrorCode::ComponentAnimationsConflict))
        );
    }
}
