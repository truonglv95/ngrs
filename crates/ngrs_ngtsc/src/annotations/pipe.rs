//! `@Pipe` decorator handler (`PipeDecoratorHandler`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/annotations/src/pipe.ts`.

use ngrs_compiler::render3::partial::{
    compile_declare_class_metadata, compile_declare_pipe_from_metadata,
};
use ngrs_compiler::render3::r3_class_metadata_compiler::{
    R3ClassMetadata, compile_class_metadata,
};
use ngrs_compiler::render3::r3_factory::{FactoryTarget, R3FactoryDeps};
use ngrs_compiler::render3::r3_pipe_compiler::{
    R3PipeMetadata, compile_pipe_from_metadata, create_pipe_type,
};
use tsrs_ast::{Kind, Node, is_non_null_expression, is_object_literal_expression};
use tsrs_core::P;

use crate::diagnostics::{ErrorCode, FatalDiagnosticError, make_diagnostic};
use crate::imports::Reference;
pub use crate::incremental::semantic_graph::PipeSymbol;
use crate::metadata::{MetaKind, MetadataRegistry, PipeMeta};
use crate::partial_evaluator::PartialEvaluator;
use crate::perf::{PerfEvent, PerfRecorder};
use crate::reflection::{ClassDeclaration, Decorator, ReflectionHost, reflect_object_literal};
use crate::scope::LocalModuleScopeRegistry;

use super::directive::shared::{
    AnalysisOutput, CompilationMode, CompileResult, DetectResult, HandlerPrecedence,
    InjectableMeta, InjectableRegistry, ResolveResult, compile_declare_factory,
    compile_ng_factory_def_field, compile_results, create_value_has_wrong_type_error,
    extract_class_metadata, find_angular_decorator, get_valid_constructor_dependencies,
    make_duplicate_declaration_error, parse_standalone_option, to_factory_metadata,
    unwrap_expression, wrap_type_reference,
};

/// Analyzed metadata produced by [`PipeDecoratorHandler::analyze`].
///
/// Mirrors `PipeHandlerData` in `@angular/compiler-cli/src/ngtsc/annotations/src/pipe.ts`.
#[derive(Debug, Clone, PartialEq)]
pub struct PipeHandlerData {
    pub meta: R3PipeMetadata,
    pub class_metadata: Option<R3ClassMetadata>,
    pub pipe_name_expr: Option<P<Node>>,
    pub decorator: Option<P<Node>>,
}

/// Configuration options for [`PipeDecoratorHandler`].
#[derive(Debug, Clone)]
pub struct PipeHandlerOptions {
    pub is_core: bool,
    pub include_class_metadata: bool,
    pub compilation_mode: CompilationMode,
    pub generate_extra_imports_in_local_mode: bool,
    pub strict_standalone: bool,
    /// Defaults to `true` per modern Angular (`standalone: true` unless `standalone: false`).
    pub implicit_standalone_value: bool,
}

impl Default for PipeHandlerOptions {
    fn default() -> Self {
        Self {
            is_core: false,
            include_class_metadata: true,
            compilation_mode: CompilationMode::Full,
            generate_extra_imports_in_local_mode: false,
            strict_standalone: false,
            implicit_standalone_value: true,
        }
    }
}

/// Decorator handler compiling `@Pipe` declarations to `ɵfac` + `ɵpipe` (full/local) or
/// `ɵfac` + `ɵɵngDeclarePipe` (partial) with `.d.ts` `ɵɵPipeDeclaration<...>` typing.
///
/// Mirrors `PipeDecoratorHandler` in `@angular/compiler-cli/src/ngtsc/annotations/src/pipe.ts`.
pub struct PipeDecoratorHandler<'a> {
    reflector: &'a dyn ReflectionHost,
    evaluator: &'a PartialEvaluator<'a, dyn ReflectionHost>,
    meta_registry: &'a dyn MetadataRegistry,
    scope_registry: Option<&'a LocalModuleScopeRegistry<'a>>,
    injectable_registry: &'a dyn InjectableRegistry,
    perf: &'a dyn PerfRecorder,
    options: PipeHandlerOptions,
}

impl<'a> PipeDecoratorHandler<'a> {
    /// Creates a new [`PipeDecoratorHandler`].
    pub fn new(
        reflector: &'a dyn ReflectionHost,
        evaluator: &'a PartialEvaluator<'a, dyn ReflectionHost>,
        meta_registry: &'a dyn MetadataRegistry,
        injectable_registry: &'a dyn InjectableRegistry,
        perf: &'a dyn PerfRecorder,
        options: PipeHandlerOptions,
    ) -> Self {
        Self {
            reflector,
            evaluator,
            meta_registry,
            scope_registry: None,
            injectable_registry,
            perf,
            options,
        }
    }

    /// Attaches an optional [`LocalModuleScopeRegistry`] for duplicate-`NgModule` declaration
    /// diagnostics during [`DecoratorHandler::resolve`].
    #[must_use]
    pub fn with_scope_registry(mut self, scope_registry: &'a LocalModuleScopeRegistry<'a>) -> Self {
        self.scope_registry = Some(scope_registry);
        self
    }

    /// Handler precedence (`HandlerPrecedence::Primary`).
    #[inline]
    pub const fn precedence(&self) -> HandlerPrecedence {
        HandlerPrecedence::Primary
    }

    /// Handler diagnostic/registration name (`"PipeDecoratorHandler"`).
    #[inline]
    pub const fn name(&self) -> &'static str {
        "PipeDecoratorHandler"
    }

    /// Returns the handler configuration options.
    #[inline]
    pub const fn options(&self) -> &PipeHandlerOptions {
        &self.options
    }

    /// Detects `@Pipe` on `node`.
    pub fn detect(
        &self,
        _node: &ClassDeclaration,
        decorators: Option<&[Decorator]>,
    ) -> Option<DetectResult<Decorator>> {
        let decs = decorators?;
        let decorator = find_angular_decorator(decs, "Pipe", self.options.is_core)?.clone();
        Some(DetectResult {
            trigger: Some(decorator.node),
            decorator: Some(decorator.clone()),
            metadata: decorator,
        })
    }

    /// Evaluates whether the `@Pipe` decorator is standalone.
    pub fn is_standalone(&self, decorator: &Decorator) -> bool {
        parse_standalone_option(
            Some(decorator),
            self.evaluator,
            self.options.implicit_standalone_value,
        )
    }

    /// Analyzes `@Pipe` metadata and constructor DI dependencies into [`PipeHandlerData`].
    pub fn analyze(
        &self,
        clazz: &ClassDeclaration,
        decorator: &Decorator,
    ) -> Result<AnalysisOutput<PipeHandlerData>, FatalDiagnosticError> {
        self.perf.event_count(PerfEvent::AnalyzePipe);

        let name = clazz.name.clone();
        let r#type = wrap_type_reference(clazz);

        let Some(args) = &decorator.args else {
            return Err(FatalDiagnosticError::new(
                ErrorCode::DecoratorNotCalled,
                decorator.node,
                "@Pipe must be called",
            ));
        };

        let meta_opt = if args.is_empty()
            || (is_non_null_expression(args[0])
                && args[0]
                    .expression()
                    .is_some_and(|inner| inner.kind() == Kind::NullKeyword))
        {
            None
        } else {
            Some(unwrap_expression(args[0]))
        };

        let mut pipe_name: Option<String> = None;
        let mut pipe_name_expr: Option<P<Node>> = None;
        let mut pure = true;
        let mut is_standalone = self.options.implicit_standalone_value;
        let mut diagnostics = Vec::new();

        if let Some(meta) = meta_opt {
            if !is_object_literal_expression(meta) {
                return Err(FatalDiagnosticError::new(
                    ErrorCode::DecoratorArgNotLiteral,
                    meta,
                    "@Pipe must have a literal argument",
                ));
            }

            let pipe = reflect_object_literal(meta);
            let Some(&name_expr) = pipe.get("name") else {
                return Err(FatalDiagnosticError::new(
                    ErrorCode::PipeMissingName,
                    meta,
                    "@Pipe decorator is missing name field",
                ));
            };
            pipe_name_expr = Some(name_expr);
            let evaluated_name = self.evaluator.evaluate(name_expr);
            let Some(resolved_name) = evaluated_name.as_string() else {
                return Err(create_value_has_wrong_type_error(
                    name_expr,
                    &evaluated_name,
                    "@Pipe.name must be a string",
                ));
            };
            pipe_name = Some(resolved_name.to_owned());

            if let Some(&pure_expr) = pipe.get("pure") {
                let pure_val = self.evaluator.evaluate(pure_expr);
                let Some(b) = pure_val.as_bool() else {
                    return Err(create_value_has_wrong_type_error(
                        pure_expr,
                        &pure_val,
                        "@Pipe.pure must be a boolean",
                    ));
                };
                pure = b;
            }

            if let Some(&standalone_expr) = pipe.get("standalone") {
                let resolved = self.evaluator.evaluate(standalone_expr);
                let Some(b) = resolved.as_bool() else {
                    return Err(create_value_has_wrong_type_error(
                        standalone_expr,
                        &resolved,
                        "standalone flag must be a boolean",
                    ));
                };
                is_standalone = b;
                if !is_standalone && self.options.strict_standalone {
                    diagnostics.push(make_diagnostic(
                        ErrorCode::NonStandaloneNotAllowed,
                        standalone_expr,
                        "Only standalone pipes are allowed when 'strictStandalone' is enabled.",
                        None,
                    ));
                }
            }
        }

        let deps = get_valid_constructor_dependencies(clazz, self.reflector, self.options.is_core)?;
        let class_metadata = if self.options.include_class_metadata {
            extract_class_metadata(clazz, self.reflector, self.options.is_core, false, None)?
        } else {
            None
        };

        Ok(AnalysisOutput {
            analysis: Some(PipeHandlerData {
                meta: R3PipeMetadata {
                    name,
                    r#type,
                    type_argument_count: self.reflector.get_generic_arity_of_class(clazz).unwrap_or(0),
                    pipe_name,
                    deps,
                    pure,
                    is_standalone,
                },
                class_metadata,
                pipe_name_expr,
                decorator: Some(decorator.node),
            }),
            diagnostics: (!diagnostics.is_empty()).then_some(diagnostics),
            is_standalone,
        })
    }

    /// Creates the incremental [`PipeSymbol`] for `node` and `analysis`.
    pub fn symbol(&self, node: &ClassDeclaration, analysis: &PipeHandlerData) -> PipeSymbol {
        let name = analysis
            .meta
            .pipe_name
            .as_deref()
            .unwrap_or(&analysis.meta.name);
        PipeSymbol::new(node.clone(), name)
    }

    /// Registers [`PipeMeta`] in [`MetadataRegistry`] and [`InjectableMeta`] in
    /// [`InjectableRegistry`].
    pub fn register(&self, node: &ClassDeclaration, analysis: &PipeHandlerData) {
        let ref_ = Reference::new(node.clone());
        self.meta_registry.register_pipe_metadata(PipeMeta {
            kind: MetaKind::Pipe,
            r#ref: ref_,
            name: analysis.meta.pipe_name.clone(),
            name_expr: analysis.pipe_name_expr,
            is_standalone: analysis.meta.is_standalone,
            is_pure: analysis.meta.pure,
            decorator: analysis.decorator,
            is_explicitly_deferred: false,
            deferred_blocks: None,
        });

        let ctor_deps = match &analysis.meta.deps {
            Some(list) => R3FactoryDeps::Valid(list.clone()),
            None => R3FactoryDeps::None,
        };
        self.injectable_registry
            .register_injectable(node.clone(), InjectableMeta { ctor_deps });
    }

    /// Performs whole-program resolution checks using `self.scope_registry`.
    pub fn resolve(&self, node: &ClassDeclaration) -> ResolveResult<()> {
        self.resolve_with_scope(node, self.scope_registry)
    }

    /// Performs whole-program resolution checks against `scope_registry` (checking duplicate
    /// `NgModule` declarations).
    pub fn resolve_with_scope(
        &self,
        node: &ClassDeclaration,
        scope_registry: Option<&LocalModuleScopeRegistry<'_>>,
    ) -> ResolveResult<()> {
        if self.options.compilation_mode == CompilationMode::Local {
            return ResolveResult::default();
        }

        if let Some(scope_reg) = scope_registry
            && let Some(dup_data) = scope_reg.get_duplicate_declarations(node)
        {
            return ResolveResult::from_diagnostics(vec![make_duplicate_declaration_error(
                node, &dup_data, "Pipe",
            )]);
        }

        ResolveResult::default()
    }

    /// Builds the `.d.ts` `ɵɵPipeDeclaration<...>` output [`ngrs_compiler::output::output_ast::Type`]
    /// for `analysis`.
    pub fn dts_pipe_type(&self, analysis: &PipeHandlerData) -> ngrs_compiler::output::output_ast::Type {
        create_pipe_type(&analysis.meta)
    }

    /// Compiles full Ivy definitions (`ɵfac` + `ɵpipe` + `setClassMetadata`).
    pub fn compile_full(
        &self,
        _node: &ClassDeclaration,
        analysis: &PipeHandlerData,
    ) -> Vec<CompileResult> {
        let ctor_deps = match &analysis.meta.deps {
            Some(list) => R3FactoryDeps::Valid(list.clone()),
            None => R3FactoryDeps::None,
        };
        let fac_meta = to_factory_metadata(
            analysis.meta.name.clone(),
            analysis.meta.r#type.clone(),
            analysis.meta.type_argument_count,
            ctor_deps,
            FactoryTarget::Pipe,
        );
        let fac = compile_ng_factory_def_field(&fac_meta);
        let def = compile_pipe_from_metadata(&analysis.meta);
        let class_metadata = analysis
            .class_metadata
            .as_ref()
            .map(|cm| compile_class_metadata(cm).to_stmt());

        compile_results(fac, def, class_metadata, "ɵpipe", None, None)
    }

    /// Compiles partial linker declarations (`ɵfac` via `ɵɵngDeclareFactory` + `ɵpipe` via
    /// `ɵɵngDeclarePipe` + `ɵɵngDeclareClassMetadata`).
    pub fn compile_partial(
        &self,
        _node: &ClassDeclaration,
        analysis: &PipeHandlerData,
    ) -> Vec<CompileResult> {
        let ctor_deps = match &analysis.meta.deps {
            Some(list) => R3FactoryDeps::Valid(list.clone()),
            None => R3FactoryDeps::None,
        };
        let fac_meta = to_factory_metadata(
            analysis.meta.name.clone(),
            analysis.meta.r#type.clone(),
            analysis.meta.type_argument_count,
            ctor_deps,
            FactoryTarget::Pipe,
        );
        let fac = compile_declare_factory(&fac_meta);
        let def = compile_declare_pipe_from_metadata(&analysis.meta);
        let class_metadata = analysis
            .class_metadata
            .as_ref()
            .map(|cm| compile_declare_class_metadata(cm).to_stmt());

        compile_results(fac, def, class_metadata, "ɵpipe", None, None)
    }

    /// Compiles local-mode Ivy definitions (`ɵfac` + `ɵpipe` + `setClassMetadata`).
    pub fn compile_local(
        &self,
        node: &ClassDeclaration,
        analysis: &PipeHandlerData,
    ) -> Vec<CompileResult> {
        self.compile_full(node, analysis)
    }
}

impl crate::transform::DecoratorHandler for PipeDecoratorHandler<'_> {
    type Metadata = Decorator;
    type Analysis = PipeHandlerData;
    type Resolution = ();

    fn name(&self) -> &str {
        PipeDecoratorHandler::name(self)
    }

    fn precedence(&self) -> HandlerPrecedence {
        PipeDecoratorHandler::precedence(self)
    }

    fn detect(
        &self,
        node: &ClassDeclaration,
        decorators: Option<&[Decorator]>,
    ) -> Option<DetectResult<Self::Metadata>> {
        PipeDecoratorHandler::detect(self, node, decorators)
    }

    fn analyze(
        &self,
        node: &ClassDeclaration,
        metadata: &Self::Metadata,
    ) -> Result<AnalysisOutput<Self::Analysis>, FatalDiagnosticError> {
        PipeDecoratorHandler::analyze(self, node, metadata)
    }

    fn is_standalone(&self, analysis: &Self::Analysis) -> bool {
        analysis.meta.is_standalone
    }

    fn symbol(
        &self,
        node: &ClassDeclaration,
        analysis: &Self::Analysis,
    ) -> Option<crate::incremental::semantic_graph::SemanticSymbolRef> {
        Some(crate::incremental::semantic_graph::SemanticSymbolRef::new(
            PipeDecoratorHandler::symbol(self, node, analysis),
        ))
    }

    fn register(&self, node: &ClassDeclaration, analysis: &Self::Analysis) {
        PipeDecoratorHandler::register(self, node, analysis);
    }

    fn resolve(
        &self,
        node: &ClassDeclaration,
        _analysis: &Self::Analysis,
        _symbol: Option<&crate::incremental::semantic_graph::SemanticSymbolRef>,
    ) -> Result<ResolveResult<Self::Resolution>, FatalDiagnosticError> {
        Ok(PipeDecoratorHandler::resolve(self, node))
    }

    fn compile_full(
        &self,
        node: &ClassDeclaration,
        analysis: &Self::Analysis,
        _resolution: Option<&Self::Resolution>,
        _constant_pool: &mut ngrs_compiler::ConstantPool,
    ) -> Vec<CompileResult> {
        PipeDecoratorHandler::compile_full(self, node, analysis)
    }

    fn compile_partial(
        &self,
        node: &ClassDeclaration,
        analysis: &Self::Analysis,
        _resolution: Option<&Self::Resolution>,
    ) -> Option<Vec<CompileResult>> {
        Some(PipeDecoratorHandler::compile_partial(self, node, analysis))
    }

    fn compile_local(
        &self,
        node: &ClassDeclaration,
        analysis: &Self::Analysis,
        _resolution: Option<&Self::Resolution>,
        _constant_pool: &mut ngrs_compiler::ConstantPool,
    ) -> Vec<CompileResult> {
        PipeDecoratorHandler::compile_local(self, node, analysis)
    }
}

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
    use crate::annotations::directive::InjectableClassRegistry;
    use crate::diagnostics::{ErrorCode, ng_error_code};
    use crate::imports::{
        ImportManager, LocalIdentifierStrategy, ReferenceEmitter, RelativePathStrategy,
    };
    use crate::incremental::semantic_graph::SemanticSymbol;
    use crate::metadata::{LocalMetadataRegistry, MetadataReader};
    use crate::partial_evaluator::PartialEvaluator;
    use crate::perf::NOOP_PERF_RECORDER;
    use crate::reflection::{ClassDeclaration, ReflectionHost, TypeScriptReflectionHost};
    use crate::translator::{TranslatorOptions, print_node, translate_expression, translate_type};

    const CORE_DTS: &str = r"
        export declare function Pipe(meta?: any): ClassDecorator;
        export declare function Injectable(meta?: any): ClassDecorator;
    ";

    fn make_program(files: &[(&str, &str)]) -> &'static Program {
        let mut all_files: Vec<(&str, &str)> =
            vec![("/node_modules/@angular/core/index.d.ts", CORE_DTS)];
        all_files.extend_from_slice(files);

        let root_files: Vec<String> = files
            .iter()
            .filter(|(p, _)| !p.starts_with("/node_modules/"))
            .map(|(p, _)| (*p).to_owned())
            .collect();
        let vfs = vfstest::from_map(all_files, true);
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
        let sf = program.get_source_file(file_name).unwrap();
        for &stmt in sf.statements().nodes() {
            if let Some(cls) = ClassDeclaration::try_from_node(stmt)
                && cls.name == class_name
            {
                return cls;
            }
        }
        panic!("class {class_name} not found");
    }

    #[test]
    fn compiles_pipe_full_partial_dts_type_and_validates_errors() {
        let program = make_program(&[(
            "/pipe.ts",
            r"
            import { Pipe, Injectable } from '@angular/core';

            @Injectable()
            export class FormatService {}

            @Pipe({ name: 'shout', pure: false })
            export class ShoutPipe {
                constructor(private fmt: FormatService) {}
                transform(v: string): string { return v.toUpperCase(); }
            }

            @Pipe({} as any)
            export class MissingNamePipe {}
            ",
        )]);

        let host = TypeScriptReflectionHost::from_program(program);
        let reflector: &dyn ReflectionHost = &host;
        let evaluator = PartialEvaluator::new(reflector, None);
        let meta_reg = Rc::new(LocalMetadataRegistry::new());
        let inj_reg = InjectableClassRegistry::new(reflector, false);

        let handler = PipeDecoratorHandler::new(
            reflector,
            &evaluator,
            meta_reg.as_ref(),
            &inj_reg,
            &NOOP_PERF_RECORDER,
            PipeHandlerOptions::default(),
        );

        let cls = get_class(program, "/pipe.ts", "ShoutPipe");
        let decs = reflector.get_decorators_of_declaration(cls.node);
        let det = handler.detect(&cls, decs.as_deref()).expect("detect @Pipe");
        assert!(handler.is_standalone(&det.metadata));

        let analysis = handler
            .analyze(&cls, &det.metadata)
            .expect("analyze pipe")
            .analysis
            .expect("analysis present");

        assert_eq!(analysis.meta.pipe_name.as_deref(), Some("shout"));
        assert!(!analysis.meta.pure);
        assert!(analysis.meta.is_standalone); // default true!
        assert_eq!(analysis.meta.deps.as_ref().unwrap().len(), 1);

        handler.register(&cls, &analysis);
        let reg_pipe = meta_reg
            .get_pipe_metadata(&Reference::new(cls.clone()))
            .expect("registered in MetadataRegistry");
        assert_eq!(reg_pipe.name.as_deref(), Some("shout"));
        assert!(!reg_pipe.is_pure);
        assert!(reg_pipe.is_standalone);
        assert!(inj_reg.get_injectable_meta(&cls).is_some());

        let sym = handler.symbol(&cls, &analysis);
        assert_eq!(sym.name, "shout");
        assert_eq!(sym.decl().name, "ShoutPipe");

        let sf = program.get_source_file("/pipe.ts").unwrap();
        let ref_emitter = ReferenceEmitter::new(vec![
            Box::new(LocalIdentifierStrategy),
            Box::new(RelativePathStrategy::new(reflector)),
        ]);
        let mut import_mgr = ImportManager::default();

        // Full compilation: ɵfac + ɵpipe
        let full = handler.compile_full(&cls, &analysis);
        assert_eq!(full.len(), 2);
        assert_eq!(full[0].name, "ɵfac");
        assert_eq!(full[1].name, "ɵpipe");

        let full_fac_js = print_node(translate_expression(
            sf,
            full[0].initializer.as_ref().unwrap(),
            &mut import_mgr,
            TranslatorOptions::default(),
        ));
        assert!(full_fac_js.contains("ɵɵdirectiveInject(FormatService, 16)"));

        let full_pipe_js = print_node(translate_expression(
            sf,
            full[1].initializer.as_ref().unwrap(),
            &mut import_mgr,
            TranslatorOptions::default(),
        ));
        assert!(full_pipe_js.contains("ɵɵdefinePipe"));
        assert!(full_pipe_js.contains("\"shout\""));
        assert!(full_pipe_js.contains("pure: false"));

        // .d.ts ɵpipe type
        let dts_type = print_node(translate_type(
            &full[1].type_,
            sf,
            reflector,
            &ref_emitter,
            &mut import_mgr,
        ));
        assert!(dts_type.contains("ɵɵPipeDeclaration<ShoutPipe, \"shout\", true>"));

        // Partial compilation: ɵfac + ɵɵngDeclarePipe
        let partial = handler.compile_partial(&cls, &analysis);
        let partial_pipe_js = print_node(translate_expression(
            sf,
            partial[1].initializer.as_ref().unwrap(),
            &mut import_mgr,
            TranslatorOptions::default(),
        ));
        assert!(partial_pipe_js.contains("ɵɵngDeclarePipe"));
        assert!(partial_pipe_js.contains("isStandalone: true"));

        // Missing name error
        let bad_cls = get_class(program, "/pipe.ts", "MissingNamePipe");
        let bad_decs = reflector.get_decorators_of_declaration(bad_cls.node);
        let bad_det = handler.detect(&bad_cls, bad_decs.as_deref()).unwrap();
        let err = handler.analyze(&bad_cls, &bad_det.metadata).unwrap_err();
        assert_eq!(err.code, ErrorCode::PipeMissingName);
        assert_eq!(err.to_diagnostic().code, ng_error_code(ErrorCode::PipeMissingName));
    }
}
