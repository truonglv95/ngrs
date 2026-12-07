//! `@Service` decorator handler (`ServiceDecoratorHandler` / `InjectableServiceHandler`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/annotations/src/service.ts`.

use ngrs_compiler::output::output_ast::{Expression, WrappedNodeExpr};
use ngrs_compiler::render3::partial::{
    compile_declare_class_metadata, compile_declare_service_from_metadata,
};
use ngrs_compiler::render3::r3_class_metadata_compiler::{
    R3ClassMetadata, compile_class_metadata,
};
use ngrs_compiler::render3::r3_factory::{FactoryTarget, R3FactoryDeps, R3FactoryMetadata};
use ngrs_compiler::render3::util::R3CompiledExpression;
use ngrs_compiler::service_compiler::{R3ServiceMetadata, compile_service};
use rustc_hash::FxHashSet;
use tsrs_ast::{Kind, is_object_literal_expression};

use crate::diagnostics::{ErrorCode, FatalDiagnosticError, NgDiagnostic, make_diagnostic};
use crate::imports::CORE_MODULE;
use crate::metadata::{BaseClass, read_base_class};
use crate::perf::{PerfEvent, PerfRecorder};
use crate::reflection::{ClassDeclaration, Decorator, ReflectionHost, reflect_object_literal};

use super::directive::shared::{
    AnalysisOutput, CompilationMode, CompileResult, DetectResult, HandlerPrecedence, ResolveResult,
    compile_declare_factory, compile_ng_factory_def_field, extract_class_metadata,
    find_angular_decorator, to_factory_metadata, wrap_type_reference,
};

/// Analyzed metadata produced by [`ServiceDecoratorHandler::analyze`].
///
/// Mirrors `ServiceHandlerData` in `@angular/compiler-cli/src/ngtsc/annotations/src/service.ts`.
#[derive(Debug, Clone, PartialEq)]
pub struct ServiceHandlerData {
    pub meta: R3ServiceMetadata,
    pub class_metadata: Option<R3ClassMetadata>,
}

/// Alias matching [`InjectableServiceHandler`].
pub type InjectableServiceHandlerData = ServiceHandlerData;

/// Configuration options for [`ServiceDecoratorHandler`].
#[derive(Debug, Clone)]
pub struct ServiceHandlerOptions {
    pub is_core: bool,
    pub include_class_metadata: bool,
    pub compilation_mode: CompilationMode,
}

impl Default for ServiceHandlerOptions {
    fn default() -> Self {
        Self {
            is_core: false,
            include_class_metadata: true,
            compilation_mode: CompilationMode::Full,
        }
    }
}

/// Alias matching [`InjectableServiceHandler`].
pub type InjectableServiceHandlerOptions = ServiceHandlerOptions;

/// Decorator handler compiling `@Service` declarations to `ɵfac` + `ɵprov` (`ɵɵdefineService`) in
/// full/local mode or `ɵfac` + `ɵɵngDeclareService` in partial mode.
///
/// Mirrors `ServiceDecoratorHandler` in
/// `@angular/compiler-cli/src/ngtsc/annotations/src/service.ts`.
pub struct ServiceDecoratorHandler<'a> {
    reflector: &'a dyn ReflectionHost,
    perf: &'a dyn PerfRecorder,
    options: ServiceHandlerOptions,
}

/// Type alias `InjectableServiceHandler` for [`ServiceDecoratorHandler`].
pub type InjectableServiceHandler<'a> = ServiceDecoratorHandler<'a>;

impl<'a> ServiceDecoratorHandler<'a> {
    /// Creates a new [`ServiceDecoratorHandler`].
    pub fn new(
        reflector: &'a dyn ReflectionHost,
        perf: &'a dyn PerfRecorder,
        options: ServiceHandlerOptions,
    ) -> Self {
        Self {
            reflector,
            perf,
            options,
        }
    }

    /// Handler precedence (`HandlerPrecedence::Shared`).
    #[inline]
    pub const fn precedence(&self) -> HandlerPrecedence {
        HandlerPrecedence::Shared
    }

    /// Handler diagnostic/registration name (`"ServiceDecoratorHandler"`).
    #[inline]
    pub const fn name(&self) -> &'static str {
        "ServiceDecoratorHandler"
    }

    /// Returns the handler configuration options.
    #[inline]
    pub const fn options(&self) -> &ServiceHandlerOptions {
        &self.options
    }

    /// Detects `@Service` on `node`.
    pub fn detect(
        &self,
        _node: &ClassDeclaration,
        decorators: Option<&[Decorator]>,
    ) -> Option<DetectResult<Decorator>> {
        let decs = decorators?;
        let decorator = find_angular_decorator(decs, "Service", self.options.is_core)?.clone();
        Some(DetectResult {
            trigger: Some(decorator.node),
            decorator: Some(decorator.clone()),
            metadata: decorator,
        })
    }

    /// Analyzes `@Service` metadata (`autoProvided`, `factory`) and validates decorator collisions.
    pub fn analyze(
        &self,
        node: &ClassDeclaration,
        decorator: &Decorator,
    ) -> Result<AnalysisOutput<ServiceHandlerData>, FatalDiagnosticError> {
        self.perf.event_count(PerfEvent::AnalyzeService);

        let mut diagnostics = Vec::new();
        if let Some(decorators) = self.reflector.get_decorators_of_declaration(node.node)
            && decorators.len() > 1
        {
            let non_service = decorators.iter().find(|dec| {
                let from_core = if self.options.is_core {
                    true
                } else {
                    dec.import.as_ref().is_some_and(|i| i.from == CORE_MODULE)
                };
                let exported_name = dec
                    .import
                    .as_ref()
                    .map_or(dec.name.as_str(), |i| i.name.as_str());
                from_core && exported_name != "Service"
            });

            if let Some(colliding) = non_service {
                diagnostics.push(make_diagnostic(
                    ErrorCode::DecoratorCollision,
                    colliding.node,
                    "Cannot apply more than one Angular decorator on an @Service class.",
                    None,
                ));
            }
        }

        let meta = self.extract_service_metadata(node, decorator)?;
        let class_metadata = if self.options.include_class_metadata {
            extract_class_metadata(node, self.reflector, self.options.is_core, false, None)?
        } else {
            None
        };

        Ok(AnalysisOutput {
            analysis: Some(ServiceHandlerData {
                meta,
                class_metadata,
            }),
            diagnostics: (!diagnostics.is_empty()).then_some(diagnostics),
            is_standalone: false,
        })
    }

    /// `@Service` has `HandlerPrecedence::Shared` and produces no semantic symbol (`None`).
    #[inline]
    pub const fn symbol(&self) -> Option<()> {
        None
    }

    /// Validates that neither `node` nor any of its inherited base classes use constructor
    /// dependency injection (`ErrorCode::ServiceConstructorDi`).
    pub fn resolve(&self, node: &ClassDeclaration) -> ResolveResult<()> {
        match self.get_dependency_injection_diagnostics(node) {
            Some(diags) => ResolveResult::from_diagnostics(diags),
            None => ResolveResult::default(),
        }
    }

    /// Compiles full Ivy definitions (`ɵfac` + `ɵprov` via `ɵɵdefineService` + `setClassMetadata`).
    pub fn compile_full(
        &self,
        node: &ClassDeclaration,
        analysis: &ServiceHandlerData,
    ) -> Result<Vec<CompileResult>, FatalDiagnosticError> {
        self.compile_inner(
            compile_ng_factory_def_field,
            |meta| compile_service(meta, false),
            compile_class_metadata,
            node,
            analysis,
        )
    }

    /// Compiles partial linker declarations (`ɵfac` via `ɵɵngDeclareFactory` + `ɵprov` via
    /// `ɵɵngDeclareService` + `ɵɵngDeclareClassMetadata`).
    pub fn compile_partial(
        &self,
        node: &ClassDeclaration,
        analysis: &ServiceHandlerData,
    ) -> Result<Vec<CompileResult>, FatalDiagnosticError> {
        self.compile_inner(
            compile_declare_factory,
            compile_declare_service_from_metadata,
            compile_declare_class_metadata,
            node,
            analysis,
        )
    }

    /// Compiles local-mode Ivy definitions (`ɵfac` + `ɵprov` via `ɵɵdefineService`).
    pub fn compile_local(
        &self,
        node: &ClassDeclaration,
        analysis: &ServiceHandlerData,
    ) -> Result<Vec<CompileResult>, FatalDiagnosticError> {
        self.compile_full(node, analysis)
    }

    fn compile_inner<FFac, FServ, FMeta>(
        &self,
        compile_factory_fn: FFac,
        compile_service_fn: FServ,
        compile_class_metadata_fn: FMeta,
        node: &ClassDeclaration,
        analysis: &ServiceHandlerData,
    ) -> Result<Vec<CompileResult>, FatalDiagnosticError>
    where
        FFac: Fn(&R3FactoryMetadata) -> CompileResult,
        FServ: Fn(&R3ServiceMetadata) -> R3CompiledExpression,
        FMeta: Fn(&R3ClassMetadata) -> Expression,
    {
        let mut results = Vec::new();
        let fac_meta = to_factory_metadata(
            analysis.meta.name.clone(),
            analysis.meta.r#type.clone(),
            analysis.meta.type_argument_count,
            R3FactoryDeps::Valid(Vec::new()),
            FactoryTarget::Service,
        );
        let mut factory_res = compile_factory_fn(&fac_meta);
        if let Some(cm) = &analysis.class_metadata {
            factory_res
                .statements
                .push(compile_class_metadata_fn(cm).to_stmt());
        }
        results.push(factory_res);

        let existing_prov = self
            .reflector
            .get_members_of_class(node)
            .into_iter()
            .find(|member| member.name == "ɵprov");

        if let Some(prov_member) = existing_prov {
            return Err(FatalDiagnosticError::new(
                ErrorCode::InjectableDuplicateProv,
                prov_member
                    .name_node
                    .or(prov_member.node)
                    .unwrap_or(node.node),
                "Services cannot contain a static ɵprov property, because the compiler is going to generate one.",
            ));
        }

        let res = compile_service_fn(&analysis.meta);
        results.push(CompileResult::new(
            "ɵprov",
            Some(res.expression),
            res.statements,
            res.r#type,
        ));

        Ok(results)
    }

    fn extract_service_metadata(
        &self,
        clazz: &ClassDeclaration,
        decorator: &Decorator,
    ) -> Result<R3ServiceMetadata, FatalDiagnosticError> {
        let name = clazz.name.clone();
        let r#type = wrap_type_reference(clazz);
        let type_argument_count = self.reflector.get_generic_arity_of_class(clazz).unwrap_or(0);

        let Some(args) = &decorator.args else {
            return Err(FatalDiagnosticError::new(
                ErrorCode::DecoratorNotCalled,
                decorator.node,
                "@Service must be called",
            ));
        };

        if args.is_empty() {
            return Ok(R3ServiceMetadata {
                name,
                r#type,
                type_argument_count,
                auto_provided: None,
                factory: None,
            });
        }

        if args.len() > 1 {
            let err_anchor = args.get(2).copied().unwrap_or(args[1]);
            return Err(FatalDiagnosticError::new(
                ErrorCode::DecoratorArityWrong,
                err_anchor,
                "Too many arguments to @Service",
            ));
        }

        let meta_node = args[0];
        if !is_object_literal_expression(meta_node) {
            return Err(FatalDiagnosticError::new(
                ErrorCode::DecoratorArgNotLiteral,
                meta_node,
                "@Service argument must be an object literal",
            ));
        }

        let meta = reflect_object_literal(meta_node);
        let mut auto_provided: Option<bool> = None;

        if let Some(&value) = meta.get("autoProvided") {
            match value.kind() {
                Kind::TrueKeyword => auto_provided = Some(true),
                Kind::FalseKeyword => auto_provided = Some(false),
                _ => {
                    return Err(FatalDiagnosticError::new(
                        ErrorCode::ValueHasWrongType,
                        meta_node,
                        "`autoProvided` property must be a boolean literal",
                    ));
                }
            }
        }

        let factory = meta
            .get("factory")
            .map(|&f| Expression::WrappedNode(WrappedNodeExpr::new(f)));

        Ok(R3ServiceMetadata {
            name,
            r#type,
            type_argument_count,
            auto_provided,
            factory,
        })
    }

    fn get_dependency_injection_diagnostics(
        &self,
        node: &ClassDeclaration,
    ) -> Option<Vec<NgDiagnostic>> {
        if let Some(own_ctor_params) = self.reflector.get_constructor_parameters(node) {
            return (!own_ctor_params.is_empty())
                .then(|| vec![make_constructor_dependency_injection_diagnostic(node)]);
        }

        if self.options.compilation_mode == CompilationMode::Local {
            return None;
        }

        let mut base_class = read_base_class(node, self.reflector);
        let mut visited: FxHashSet<ClassDeclaration> = FxHashSet::default();
        visited.insert(node.clone());

        while let Some(current) = base_class {
            let BaseClass::Reference(base_ref) = current else {
                return None;
            };
            if !visited.insert(base_ref.node.clone()) {
                return None;
            }
            if let Some(base_ctor_params) =
                self.reflector.get_constructor_parameters(&base_ref.node)
            {
                return (!base_ctor_params.is_empty())
                    .then(|| vec![make_constructor_dependency_injection_diagnostic(node)]);
            }
            base_class = read_base_class(&base_ref.node, self.reflector);
        }

        None
    }
}

fn make_constructor_dependency_injection_diagnostic(node: &ClassDeclaration) -> NgDiagnostic {
    make_diagnostic(
        ErrorCode::ServiceConstructorDi,
        node.name_node,
        "@Service class cannot use constructor dependency injection. Use the `inject` function instead.",
        None,
    )
}

impl crate::transform::DecoratorHandler for ServiceDecoratorHandler<'_> {
    type Metadata = Decorator;
    type Analysis = ServiceHandlerData;
    type Resolution = ();

    fn name(&self) -> &str {
        ServiceDecoratorHandler::name(self)
    }

    fn precedence(&self) -> HandlerPrecedence {
        ServiceDecoratorHandler::precedence(self)
    }

    fn detect(
        &self,
        node: &ClassDeclaration,
        decorators: Option<&[Decorator]>,
    ) -> Option<DetectResult<Self::Metadata>> {
        ServiceDecoratorHandler::detect(self, node, decorators)
    }

    fn analyze(
        &self,
        node: &ClassDeclaration,
        metadata: &Self::Metadata,
    ) -> Result<AnalysisOutput<Self::Analysis>, FatalDiagnosticError> {
        ServiceDecoratorHandler::analyze(self, node, metadata)
    }

    fn symbol(
        &self,
        _node: &ClassDeclaration,
        _analysis: &Self::Analysis,
    ) -> Option<crate::incremental::semantic_graph::SemanticSymbolRef> {
        None
    }

    fn resolve(
        &self,
        node: &ClassDeclaration,
        _analysis: &Self::Analysis,
        _symbol: Option<&crate::incremental::semantic_graph::SemanticSymbolRef>,
    ) -> Result<ResolveResult<Self::Resolution>, FatalDiagnosticError> {
        Ok(ServiceDecoratorHandler::resolve(self, node))
    }

    fn compile_full(
        &self,
        node: &ClassDeclaration,
        analysis: &Self::Analysis,
        _resolution: Option<&Self::Resolution>,
        _constant_pool: &mut ngrs_compiler::ConstantPool,
    ) -> Vec<CompileResult> {
        match ServiceDecoratorHandler::compile_full(self, node, analysis) {
            Ok(results) => results,
            Err(fatal) => vec![CompileResult::new(
                "ɵprov",
                None,
                Vec::new(),
                ngrs_compiler::output::output_ast::DYNAMIC_TYPE,
            )
            .with_diagnostics(vec![fatal.to_diagnostic()])],
        }
    }

    fn compile_partial(
        &self,
        node: &ClassDeclaration,
        analysis: &Self::Analysis,
        _resolution: Option<&Self::Resolution>,
    ) -> Option<Vec<CompileResult>> {
        Some(
            match ServiceDecoratorHandler::compile_partial(self, node, analysis) {
                Ok(results) => results,
                Err(fatal) => vec![CompileResult::new(
                    "ɵprov",
                    None,
                    Vec::new(),
                    ngrs_compiler::output::output_ast::DYNAMIC_TYPE,
                )
                .with_diagnostics(vec![fatal.to_diagnostic()])],
            },
        )
    }

    fn compile_local(
        &self,
        node: &ClassDeclaration,
        analysis: &Self::Analysis,
        _resolution: Option<&Self::Resolution>,
        _constant_pool: &mut ngrs_compiler::ConstantPool,
    ) -> Vec<CompileResult> {
        match ServiceDecoratorHandler::compile_local(self, node, analysis) {
            Ok(results) => results,
            Err(fatal) => vec![CompileResult::new(
                "ɵprov",
                None,
                Vec::new(),
                ngrs_compiler::output::output_ast::DYNAMIC_TYPE,
            )
            .with_diagnostics(vec![fatal.to_diagnostic()])],
        }
    }
}

#[cfg(test)]
mod tests {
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
    use crate::diagnostics::{ErrorCode, ng_error_code};
    use crate::imports::ImportManager;
    use crate::perf::NOOP_PERF_RECORDER;
    use crate::reflection::{ClassDeclaration, ReflectionHost, TypeScriptReflectionHost};
    use crate::translator::{TranslatorOptions, print_node, translate_expression};

    const CORE_DTS: &str = r"
        export declare function Service(meta?: any): ClassDecorator;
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
    fn compiles_service_full_and_partial_and_rejects_constructor_di_and_collisions() {
        let program = make_program(&[(
            "/svc.ts",
            r"
            import { Service, Injectable } from '@angular/core';

            export function makeCustom() { return new CustomService(); }

            @Service({ autoProvided: false, factory: makeCustom })
            export class CustomService {}

            export class BaseWithCtor {
                constructor(dep: string) {}
            }

            @Service()
            export class InheritedCtorService extends BaseWithCtor {}

            @Service()
            @Injectable()
            export class CollidingService {}
            ",
        )]);

        let host = TypeScriptReflectionHost::from_program(program);
        let reflector: &dyn ReflectionHost = &host;

        let handler = InjectableServiceHandler::new(
            reflector,
            &NOOP_PERF_RECORDER,
            InjectableServiceHandlerOptions::default(),
        );

        let sf = program.get_source_file("/svc.ts").unwrap();
        let mut import_mgr = ImportManager::default();

        // 1. CustomService full + partial compilation
        let custom_cls = get_class(program, "/svc.ts", "CustomService");
        let custom_det = handler
            .detect(
                &custom_cls,
                reflector
                    .get_decorators_of_declaration(custom_cls.node)
                    .as_deref(),
            )
            .unwrap();
        let out = handler.analyze(&custom_cls, &custom_det.metadata).unwrap();
        assert!(out.diagnostics.is_none());
        let analysis = out.analysis.unwrap();

        assert!(handler.resolve(&custom_cls).diagnostics.is_none());

        let full = handler.compile_full(&custom_cls, &analysis).unwrap();
        assert_eq!(full.len(), 2);
        assert_eq!(full[0].name, "ɵfac");
        assert_eq!(full[1].name, "ɵprov");
        let full_prov_js = print_node(translate_expression(
            sf,
            full[1].initializer.as_ref().unwrap(),
            &mut import_mgr,
            TranslatorOptions::default(),
        ));
        assert!(full_prov_js.contains("ɵɵdefineService"));
        assert!(full_prov_js.contains("autoProvided: false"));

        let partial = handler.compile_partial(&custom_cls, &analysis).unwrap();
        let partial_prov_js = print_node(translate_expression(
            sf,
            partial[1].initializer.as_ref().unwrap(),
            &mut import_mgr,
            TranslatorOptions::default(),
        ));
        assert!(partial_prov_js.contains("ɵɵngDeclareService"));

        // 2. InheritedCtorService -> ServiceConstructorDi diagnostic in resolve
        let bad_ctor_cls = get_class(program, "/svc.ts", "InheritedCtorService");
        let res = handler.resolve(&bad_ctor_cls);
        let diags = res.diagnostics.expect("expected ServiceConstructorDi");
        assert_eq!(diags[0].code, ng_error_code(ErrorCode::ServiceConstructorDi));

        // 3. CollidingService -> DecoratorCollision diagnostic in analyze
        let colliding_cls = get_class(program, "/svc.ts", "CollidingService");
        let col_det = handler
            .detect(
                &colliding_cls,
                reflector
                    .get_decorators_of_declaration(colliding_cls.node)
                    .as_deref(),
            )
            .unwrap();
        let col_out = handler
            .analyze(&colliding_cls, &col_det.metadata)
            .unwrap();
        let col_diags = col_out.diagnostics.expect("expected DecoratorCollision");
        assert_eq!(
            col_diags[0].code,
            ng_error_code(ErrorCode::DecoratorCollision)
        );
    }
}
