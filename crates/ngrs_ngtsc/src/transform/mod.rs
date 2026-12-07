//! Port of `@angular/compiler-cli/src/ngtsc/transform/` and `transform/jit/`
//!
//! Orchestrates `DecoratorHandler` detection, analysis, registration, resolution, and Ivy code
//! generation via [`TraitCompiler`], transforms TypeScript `SourceFile`s into Ivy JS/TS output via
//! [`ivy_source_file_transformer`], transforms `.d.ts` declarations via [`IvyDeclarationDtsTransform`],
//! injects signal `debugName` metadata via [`signal_metadata_transform`], and downlevels Angular
//! decorators/initializers for JIT via [`downlevel_decorators_transform`] and
//! [`angular_jit_application_transform`].
//!
//! Reference: `_submodules/angular/packages/compiler-cli/src/ngtsc/transform/`

pub mod alias;
pub mod api;
pub mod compilation;
pub mod declaration;
pub mod fast_js_emit;
pub mod implicit_signal_debug_name_transform;
pub mod jit;
pub mod trait_;
#[allow(clippy::module_inception)]
pub mod transform;

pub use alias::alias_transform;
pub use api::{
    AnalysisOutput, CompilationMode, CompileResult, DecoratorHandler, DetectResult, DtsTransform,
    DynDecoratorHandler, HandlerPrecedence, NoopSourceFileTypeIdentifier, ResolveResult,
    SourceFileTypeIdentifier, TraitData,
};
pub use compilation::{ClassRecord, TraitCompiler, TraitCompilerOptions};
pub use declaration::{
    DtsTransformRegistry, IvyDeclarationDtsTransform, IvyDeclarationField,
    apply_dts_transforms_to_source_file, mark_for_emit_as_single_line, transform_dts_source_file,
};
pub use implicit_signal_debug_name_transform::signal_metadata_transform;
pub use jit::{
    angular_jit_application_transform, downlevel_decorators_transform,
    downlevel_decorators_transform_with_program, initializer_api_jit_transform,
};
pub use trait_::{TraitRecord, TraitState};
pub use transform::{
    IvyTransformOptions, emit_ivy_dts, emit_ivy_js, emit_transformed_js_with_program,
    ivy_source_file_transformer,
};

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::sync::Arc;

    use indexmap::IndexMap;
    use ngrs_compiler::ConstantPool;
    use ngrs_compiler::output::output_ast::{
        BOOL_TYPE, ExternalReference, TypeModifier, expression_type, import_expr, literal,
    };
    use ngrs_compiler::render3::{
        FactoryTarget, R3ClassMetadata, R3ConstructorFactoryMetadata, R3FactoryDeps,
        R3FactoryMetadata, R3Reference, compile_class_metadata, compile_factory_function,
    };
    use pretty_assertions::assert_eq;
    use tsrs_ast::{SourceFile, SourceFileParseOptions};
    use tsrs_compiler::{Program, ProgramOptions, new_compiler_host, new_program};
    use tsrs_core::{
        CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptKind, ScriptTarget, Tristate,
        tspath::ComparePathsOptions,
    };
    use tsrs_parser::parse_source_file;
    use tsrs_printer::new_emit_context;
    use tsrs_tsoptions::new_parsed_command_line;
    use tsrs_vfs::{FS, bundled, vfstest};

    use super::*;
    use crate::diagnostics::{ErrorCode, FatalDiagnosticError, ng_error_code};
    use crate::imports::{
        AbsoluteModuleStrategy, LocalIdentifierStrategy, ModuleResolver, Reexport,
        ReferenceEmitter,
    };
    use crate::reflection::{ClassDeclaration, Decorator, TypeScriptReflectionHost};
    use crate::translator::print_source_file;
    use crate::util::typescript::is_dts_path;

    const CORE_DTS: &str = r"
        export declare function Component(meta?: any): any;
        export declare function Directive(meta?: any): any;
        export declare function Injectable(meta?: any): any;
        export declare function Pipe(meta?: any): any;
        export declare function Input(alias?: any): any;
        export declare function Output(alias?: any): any;
        export declare function Inject(token: any): any;
        export declare function Optional(): any;
        export declare function signal<T>(initialValue: T, opts?: any): any;
        export declare const input: {
            <T>(initialValue?: T, opts?: any): any;
            required: <T>(opts?: any) => any;
        };
        export declare function output<T>(opts?: any): any;
        export type ɵɵFactoryDeclaration<T, CtorDependencies> = unknown;
        export type ɵɵComponentDeclaration<T, Selector, ExportAs, InputMap, OutputMap, QueryFields, NgContentSelectors, IsStandalone, HostDirectives> = unknown;
    ";

    fn make_program(files: &[(&str, &str)]) -> &'static Program {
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

    fn parse_dts(file_name: &str, code: &str) -> P<SourceFile> {
        let opts = SourceFileParseOptions {
            file_name: file_name.to_owned(),
            path: tsrs_core::tspath::Path::new(file_name),
            ..Default::default()
        };
        let sf = parse_source_file(opts, code, ScriptKind::TS);
        if is_dts_path(file_name) {
            sf.is_declaration_file.set(true);
        }
        sf
    }

    fn get_class(program: &'static Program, file_name: &str, class_name: &str) -> ClassDeclaration {
        let sf = program.get_source_file(file_name).unwrap();
        for &stmt in sf.statements().nodes() {
            if let Some(cls) = ClassDeclaration::try_from_node(stmt)
                && cls.name == class_name
            {
                return cls;
            }
        }
        panic!("class {class_name} not found in {file_name}");
    }

    struct ModeTestHandler {
        handler_name: &'static str,
        target_class: &'static str,
        precedence: HandlerPrecedence,
        has_partial: bool,
        standalone: bool,
        registered: Cell<usize>,
        resolved: Cell<usize>,
        updated_resources: Cell<usize>,
    }

    impl ModeTestHandler {
        fn new(
            handler_name: &'static str,
            target_class: &'static str,
            precedence: HandlerPrecedence,
            has_partial: bool,
            standalone: bool,
        ) -> Self {
            Self {
                handler_name,
                target_class,
                precedence,
                has_partial,
                standalone,
                registered: Cell::new(0),
                resolved: Cell::new(0),
                updated_resources: Cell::new(0),
            }
        }
    }

    impl DecoratorHandler for ModeTestHandler {
        type Metadata = String;
        type Analysis = String;
        type Resolution = String;

        fn name(&self) -> &str {
            self.handler_name
        }

        fn precedence(&self) -> HandlerPrecedence {
            self.precedence
        }

        fn detect(
            &self,
            node: &ClassDeclaration,
            decorators: Option<&[Decorator]>,
        ) -> Option<DetectResult<Self::Metadata>> {
            if !self.target_class.is_empty() && node.name != self.target_class {
                return None;
            }
            let dec = decorators.and_then(|d| d.first().cloned());
            let trigger = dec.as_ref().map(|d| d.node).or(Some(node.node));
            Some(DetectResult::new(trigger, dec, node.name.clone()))
        }

        fn analyze(
            &self,
            _node: &ClassDeclaration,
            metadata: &Self::Metadata,
        ) -> Result<AnalysisOutput<Self::Analysis>, FatalDiagnosticError> {
            Ok(AnalysisOutput::of(format!("analyzed:{metadata}")).with_standalone(self.standalone))
        }

        fn register(&self, _node: &ClassDeclaration, _analysis: &Self::Analysis) {
            self.registered.set(self.registered.get() + 1);
        }

        fn resolve(
            &self,
            _node: &ClassDeclaration,
            analysis: &Self::Analysis,
            _symbol: Option<&crate::incremental::semantic_graph::SemanticSymbolRef>,
        ) -> Result<ResolveResult<Self::Resolution>, FatalDiagnosticError> {
            self.resolved.set(self.resolved.get() + 1);
            Ok(ResolveResult::from_data(format!("resolved:{analysis}")).with_reexports(vec![
                Reexport {
                    from_module: "./dep".to_owned(),
                    symbol_name: "Dep".to_owned(),
                    as_alias: "ɵngReexportDep".to_owned(),
                },
            ]))
        }

        fn update_resources(
            &self,
            _node: &ClassDeclaration,
            _analysis: &Self::Analysis,
            _resolution: Option<&Self::Resolution>,
        ) {
            self.updated_resources.set(self.updated_resources.get() + 1);
        }

        fn compile_full(
            &self,
            _node: &ClassDeclaration,
            _analysis: &Self::Analysis,
            _resolution: Option<&Self::Resolution>,
            _constant_pool: &mut ConstantPool,
        ) -> Vec<CompileResult> {
            vec![CompileResult::new(
                "compileFull",
                Some(literal(true)),
                Vec::new(),
                BOOL_TYPE,
            )]
        }

        fn compile_partial(
            &self,
            _node: &ClassDeclaration,
            _analysis: &Self::Analysis,
            _resolution: Option<&Self::Resolution>,
        ) -> Option<Vec<CompileResult>> {
            self.has_partial.then(|| {
                vec![CompileResult::new(
                    "compilePartial",
                    Some(literal(true)),
                    Vec::new(),
                    BOOL_TYPE,
                )]
            })
        }

        fn compile_local(
            &self,
            _node: &ClassDeclaration,
            _analysis: &Self::Analysis,
            _resolution: Option<&Self::Resolution>,
            _constant_pool: &mut ConstantPool,
        ) -> Vec<CompileResult> {
            vec![CompileResult::new(
                "compileLocal",
                Some(literal(true)),
                Vec::new(),
                BOOL_TYPE,
            )]
        }
    }

    #[test]
    fn skips_declaration_files_and_supports_full_partial_local_modes() {
        let program = make_program(&[
            ("/node_modules/@angular/core/index.d.ts", CORE_DTS),
            ("/types.d.ts", "export declare class DtsClass {}"),
            (
                "/app.ts",
                "export class Full {}\nexport class Partial {}\nexport class Local {}",
            ),
        ]);
        let host = TypeScriptReflectionHost::from_program(program);
        let dts_sf = program.get_source_file("/types.d.ts").unwrap();
        let app_sf = program.get_source_file("/app.ts").unwrap();

        // 1. `.d.ts` files are never analyzed
        let dts_reg = DtsTransformRegistry::new();
        let mut compiler = TraitCompiler::new(
            vec![Box::new(ModeTestHandler::new(
                "DtsPanic",
                "DtsClass",
                HandlerPrecedence::Primary,
                false,
                false,
            ))],
            &host,
            TraitCompilerOptions::new(&dts_reg),
        );
        compiler.analyze_sync(dts_sf);
        assert!(compiler.get_analyzed_records().is_empty());

        // 2. Partial mode uses `compile_partial` when present, falling back to `compile_full`
        let dts_reg = DtsTransformRegistry::new();
        let mut partial_compiler = TraitCompiler::new(
            vec![
                Box::new(ModeTestHandler::new(
                    "PartialH",
                    "Partial",
                    HandlerPrecedence::Primary,
                    true,
                    false,
                )),
                Box::new(ModeTestHandler::new(
                    "FullH",
                    "Full",
                    HandlerPrecedence::Primary,
                    false,
                    false,
                )),
            ],
            &host,
            TraitCompilerOptions::new(&dts_reg).with_compilation_mode(CompilationMode::Partial),
        );
        partial_compiler.analyze_sync(app_sf);
        partial_compiler.resolve();
        let partial_cls = get_class(program, "/app.ts", "Partial");
        let full_cls = get_class(program, "/app.ts", "Full");
        let mut pool = ConstantPool::default();
        assert_eq!(
            partial_compiler.compile(partial_cls.node, &mut pool).unwrap()[0].name,
            "compilePartial"
        );
        assert_eq!(
            partial_compiler.compile(full_cls.node, &mut pool).unwrap()[0].name,
            "compileFull"
        );

        // 3. Local mode uses `compile_local` and skips `update_resources`
        let dts_reg = DtsTransformRegistry::new();
        let mut local_compiler = TraitCompiler::new(
            vec![Box::new(ModeTestHandler::new(
                "LocalH",
                "Local",
                HandlerPrecedence::Primary,
                true,
                false,
            ))],
            &host,
            TraitCompilerOptions::new(&dts_reg).with_compilation_mode(CompilationMode::Local),
        );
        local_compiler.analyze_sync(app_sf);
        local_compiler.resolve();
        let local_cls = get_class(program, "/app.ts", "Local");
        local_compiler.update_resources(local_cls.node);
        assert_eq!(
            local_compiler.compile(local_cls.node, &mut pool).unwrap()[0].name,
            "compileLocal"
        );
    }

    #[test]
    fn enforces_primary_collision_weak_precedence_and_non_exported_standalone_rules() {
        let program = make_program(&[
            ("/node_modules/@angular/core/index.d.ts", CORE_DTS),
            (
                "/app.ts",
                "export class Collide {}\nexport class WithWeak {}\nclass NonExportedModuleCmp {}\nclass NonExportedStandaloneCmp {}",
            ),
        ]);
        let host = TypeScriptReflectionHost::from_program(program);
        let sf = program.get_source_file("/app.ts").unwrap();
        let dts_reg = DtsTransformRegistry::new();

        let mut compiler = TraitCompiler::new(
            vec![
                // Two PRIMARY handlers matching `Collide` -> DecoratorCollision
                Box::new(ModeTestHandler::new(
                    "PrimaryA",
                    "Collide",
                    HandlerPrecedence::Primary,
                    false,
                    false,
                )),
                Box::new(ModeTestHandler::new(
                    "PrimaryB",
                    "Collide",
                    HandlerPrecedence::Primary,
                    false,
                    false,
                )),
                // WEAK followed by PRIMARY on `WithWeak` -> WEAK dropped
                Box::new(ModeTestHandler::new(
                    "WeakH",
                    "WithWeak",
                    HandlerPrecedence::Weak,
                    false,
                    false,
                )),
                Box::new(ModeTestHandler::new(
                    "StrongH",
                    "WithWeak",
                    HandlerPrecedence::Primary,
                    false,
                    false,
                )),
                // Non-exported non-standalone -> skipped (`analysis == None`)
                Box::new(ModeTestHandler::new(
                    "NonStandaloneH",
                    "NonExportedModuleCmp",
                    HandlerPrecedence::Primary,
                    false,
                    false,
                )),
                // Non-exported standalone -> retained (`analysis.is_some()`)
                Box::new(ModeTestHandler::new(
                    "StandaloneH",
                    "NonExportedStandaloneCmp",
                    HandlerPrecedence::Primary,
                    false,
                    true,
                )),
            ],
            &host,
            TraitCompilerOptions::new(&dts_reg).with_compile_non_exported_classes(false),
        );

        compiler.analyze_sync(sf);
        compiler.resolve();

        let diags = compiler.diagnostics();
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].code, ng_error_code(ErrorCode::DecoratorCollision));

        let weak_cls = get_class(program, "/app.ts", "WithWeak");
        let weak_rec = compiler.record_for(&weak_cls).unwrap();
        assert_eq!(weak_rec.traits.len(), 1);
        assert_eq!(weak_rec.traits[0].handler_name, "StrongH");

        let non_standalone_cls = get_class(program, "/app.ts", "NonExportedModuleCmp");
        assert!(
            compiler
                .record_for(&non_standalone_cls)
                .unwrap()
                .traits[0]
                .analysis
                .is_none()
        );

        let standalone_cls = get_class(program, "/app.ts", "NonExportedStandaloneCmp");
        assert_eq!(
            compiler
                .record_for(&standalone_cls)
                .unwrap()
                .traits[0]
                .state,
            TraitState::Resolved
        );
    }

    struct MiniComponentHandler;

    impl DecoratorHandler for MiniComponentHandler {
        type Metadata = Decorator;
        type Analysis = ClassDeclaration;
        type Resolution = ();

        #[allow(clippy::unnecessary_literal_bound)]
        fn name(&self) -> &str {
            "ComponentDecoratorHandler"
        }

        fn precedence(&self) -> HandlerPrecedence {
            HandlerPrecedence::Primary
        }

        fn detect(
            &self,
            _node: &ClassDeclaration,
            decorators: Option<&[Decorator]>,
        ) -> Option<DetectResult<Self::Metadata>> {
            let dec = decorators?.iter().find(|d| {
                d.import
                    .as_ref()
                    .is_some_and(|i| i.from == "@angular/core" && i.name == "Component")
            })?;
            Some(DetectResult::new(
                Some(dec.node),
                Some(dec.clone()),
                dec.clone(),
            ))
        }

        fn analyze(
            &self,
            node: &ClassDeclaration,
            _metadata: &Self::Metadata,
        ) -> Result<AnalysisOutput<Self::Analysis>, FatalDiagnosticError> {
            Ok(AnalysisOutput::of(node.clone()).with_standalone(true))
        }

        fn compile_full(
            &self,
            node: &ClassDeclaration,
            _analysis: &Self::Analysis,
            _resolution: Option<&Self::Resolution>,
            _constant_pool: &mut ConstantPool,
        ) -> Vec<CompileResult> {
            let class_expr = ngrs_compiler::output::output_ast::Expression::WrappedNode(
                ngrs_compiler::output::output_ast::WrappedNodeExpr::new(node.name_node),
            );
            let fac_meta = R3FactoryMetadata::Constructor(R3ConstructorFactoryMetadata {
                name: node.name.clone(),
                r#type: R3Reference {
                    value: class_expr.clone(),
                    r#type: class_expr.clone(),
                },
                type_argument_count: 0,
                deps: R3FactoryDeps::Valid(Vec::new()),
                target: FactoryTarget::Component,
            });
            let fac = compile_factory_function(&fac_meta);

            let define_cmp = import_expr(ExternalReference::new(
                Some("@angular/core"),
                Some("ɵɵdefineComponent"),
            ))
            .call_fn(vec![literal("ok")]);
            let cmp_type = expression_type(
                import_expr(ExternalReference::new(
                    Some("@angular/core"),
                    Some("ɵɵComponentDeclaration"),
                )),
                TypeModifier::None,
                None,
            );

            let set_meta = compile_class_metadata(&R3ClassMetadata {
                r#type: class_expr,
                decorators: ngrs_compiler::output::output_ast::literal_arr(Vec::new()),
                ctor_parameters: None,
                prop_decorators: None,
            })
            .to_stmt();

            vec![
                CompileResult::new("ɵfac", Some(fac.expression), fac.statements, fac.r#type),
                CompileResult::new("ɵcmp", Some(define_cmp), vec![set_meta], cmp_type),
            ]
        }
    }

    #[test]
    fn ivy_source_file_transformer_emits_clean_js_and_dts_with_static_fields_and_metadata() {
        let program = make_program(&[
            ("/node_modules/@angular/core/index.d.ts", CORE_DTS),
            (
                "/cmp.ts",
                r"
                import {Component, Input, Optional} from '@angular/core';

                @Component({selector: 'app-cmp'})
                export class AppCmp {
                    @Input() title: string = 'hi';
                    constructor(@Optional() dep?: string) {}
                }
                ",
            ),
        ]);
        let host = TypeScriptReflectionHost::from_program(program);
        let sf = program.get_source_file("/cmp.ts").unwrap();
        let dts_reg = DtsTransformRegistry::new();

        let mut compiler = TraitCompiler::new(
            vec![Box::new(MiniComponentHandler)],
            &host,
            TraitCompilerOptions::new(&dts_reg),
        );
        compiler.analyze_sync(sf);
        compiler.resolve();

        let emit_ctx = new_emit_context();
        let transformed_sf = ivy_source_file_transformer(
            sf,
            &mut compiler,
            &host,
            IvyTransformOptions {
                emit_context: Some(emit_ctx),
                ..IvyTransformOptions::default()
            },
        );

        let js = emit_ivy_js(transformed_sf, None, Some(emit_ctx));
        assert!(
            js.contains("import * as i0 from \"@angular/core\";")
                || js.contains("import * as i0 from '@angular/core';"),
            "missing i0 namespace import:\n{js}"
        );
        assert!(
            !js.contains("@Component") && !js.contains("@Input") && !js.contains("@Optional"),
            "Angular decorators must be stripped:\n{js}"
        );
        assert!(
            !js.contains(": string"),
            "TypeScript types must be erased in JS output:\n{js}"
        );
        assert!(
            js.contains("static ɵfac =") && js.contains("static ɵcmp = i0.ɵɵdefineComponent"),
            "missing static Ivy fields:\n{js}"
        );
        assert!(
            js.contains("i0.ɵsetClassMetadata(AppCmp"),
            "missing trailing setClassMetadata IIFE:\n{js}"
        );

        // Verify `.d.ts` output with `IvyDeclarationDtsTransform`
        let dts_input = parse_dts(
            "/cmp.d.ts",
            "export declare class AppCmp {\n    title: string;\n    constructor(dep?: string);\n}\n",
        );
        let ref_emitter = ReferenceEmitter::new(vec![
            Box::new(LocalIdentifierStrategy),
            Box::new(AbsoluteModuleStrategy::new(
                program,
                ModuleResolver::from_program(program),
                &host,
            )),
        ]);
        let dts_out = emit_ivy_dts(dts_input, &dts_reg, &host, &ref_emitter, None, None);
        assert!(
            dts_out.contains("import * as i0 from \"@angular/core\";")
                || dts_out.contains("import * as i0 from '@angular/core';"),
            "missing i0 import in .d.ts:\n{dts_out}"
        );
        assert!(
            dts_out.contains("static ɵfac: i0.ɵɵFactoryDeclaration<AppCmp, never>;"),
            "missing ɵfac in .d.ts:\n{dts_out}"
        );
        assert!(
            dts_out.contains("static ɵcmp: i0.ɵɵComponentDeclaration"),
            "missing ɵcmp in .d.ts:\n{dts_out}"
        );
    }

    #[test]
    fn alias_signal_debug_name_and_jit_transforms_work() {
        let program = make_program(&[
            ("/node_modules/@angular/core/index.d.ts", CORE_DTS),
            (
                "/signals.ts",
                r"
                import {Component, Inject, Input, signal, input, output} from '@angular/core';
                export class DepService {}
                const count = signal(0);
                @Component({selector: 'jit-cmp'})
                export class JitCmp {
                    name = input.required<string>();
                    clicked = output<void>();
                    @Input() plain = 1;
                    constructor(@Inject('TOKEN') tok: any, dep: DepService) {}
                }
                ",
            ),
        ]);
        let host = TypeScriptReflectionHost::from_program(program);
        let sf = program.get_source_file("/signals.ts").unwrap();

        // 1. Signal debugName transform
        let sig_ctx = new_emit_context();
        let sig_sf = signal_metadata_transform(sf, &host, Some(sig_ctx));
        let sig_printed = print_source_file(sig_sf, Some(sig_ctx));
        assert!(
            sig_printed.contains("debugName: \"count\""),
            "expected debugName for `count` signal:\n{sig_printed}"
        );
        assert!(
            sig_printed.contains("debugName: \"name\""),
            "expected debugName for `name` input.required:\n{sig_printed}"
        );

        // 2. Alias transform
        let mut exports: IndexMap<String, IndexMap<String, (String, String)>> = IndexMap::new();
        exports
            .entry("/signals.ts".to_owned())
            .or_default()
            .insert("ɵAliasDep".to_owned(), ("./dep".to_owned(), "Dep".to_owned()));
        let aliased_sf = alias_transform(sf, &exports, None);
        let aliased_printed = print_source_file(aliased_sf, None);
        assert!(
            aliased_printed.contains("export { Dep as ɵAliasDep } from \"./dep\";"),
            "expected alias export:\n{aliased_printed}"
        );

        // 3. JIT transform (`initializer_api_jit_transform` + `downlevel_decorators_transform`)
        let jit_ctx = new_emit_context();
        let mut jit_diags = Vec::new();
        let jit_sf = angular_jit_application_transform(
            sf,
            &host,
            false,
            None,
            &mut jit_diags,
            Some(jit_ctx),
        );
        assert!(jit_diags.is_empty(), "unexpected JIT diagnostics: {jit_diags:?}");
        let jit_printed = print_source_file(jit_sf, Some(jit_ctx));
        assert!(
            jit_printed.contains("@Component({ selector: 'jit-cmp' })")
                || jit_printed.contains("@Component({selector: 'jit-cmp'})"),
            "class @Component decorator must be preserved for JIT:\n{jit_printed}"
        );
        assert!(
            jit_printed.contains("static ctorParameters = () =>")
                && jit_printed.contains("type: DepService"),
            "expected downleveled ctorParameters:\n{jit_printed}"
        );
        assert!(
            jit_printed.contains("static propDecorators =")
                && jit_printed.contains("plain:")
                && jit_printed.contains("name:")
                && jit_printed.contains("clicked:"),
            "expected downleveled propDecorators including signal input/output:\n{jit_printed}"
        );
    }
}
