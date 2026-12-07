//! `@Injectable` decorator handler (`InjectableDecoratorHandler`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/annotations/src/injectable.ts`.

use ngrs_compiler::injectable_compiler_2::{R3InjectableMetadata, compile_injectable};
use ngrs_compiler::output::output_ast::{Expression, NULL_EXPR, WrappedNodeExpr};
use ngrs_compiler::render3::partial::{
    compile_declare_class_metadata, compile_declare_injectable_from_metadata,
};
use ngrs_compiler::render3::r3_class_metadata_compiler::{
    R3ClassMetadata, compile_class_metadata,
};
use ngrs_compiler::render3::r3_factory::{
    FactoryTarget, R3DependencyMetadata, R3FactoryDeps, R3FactoryMetadata,
};
use ngrs_compiler::render3::util::{
    ForwardRefHandling, MaybeForwardRefExpression, R3CompiledExpression,
    create_may_be_forward_ref_expression,
};
use tsrs_ast::{
    Node, is_array_literal_expression, is_identifier, is_new_expression,
    is_object_literal_expression,
};
use tsrs_core::P;

use crate::diagnostics::{ErrorCode, FatalDiagnosticError};
use crate::imports::CORE_MODULE;
use crate::perf::{PerfEvent, PerfRecorder};
use crate::reflection::{ClassDeclaration, Decorator, ReflectionHost, reflect_object_literal};

use super::directive::initializer_functions::try_unwrap_forward_ref_with_core;
use super::directive::shared::{
    AnalysisOutput, CompilationMode, CompileResult, DetectResult, HandlerPrecedence,
    InjectableMeta, InjectableRegistry, ResolveResult, check_inheritance_of_injectable,
    compile_declare_factory, compile_ng_factory_def_field, extract_class_metadata,
    find_angular_decorator, get_constructor_dependencies, get_valid_constructor_dependencies,
    is_abstract_class_declaration, is_angular_core, to_factory_metadata,
    unwrap_constructor_dependencies, validate_constructor_dependencies, wrap_type_reference,
};

/// Analyzed metadata produced by [`InjectableDecoratorHandler::analyze`].
///
/// Mirrors `InjectableHandlerData` in `@angular/compiler-cli/src/ngtsc/annotations/src/injectable.ts`.
#[derive(Debug, Clone, PartialEq)]
pub struct InjectableHandlerData {
    pub meta: R3InjectableMetadata,
    pub class_metadata: Option<R3ClassMetadata>,
    pub ctor_deps: R3FactoryDeps,
    pub needs_factory: bool,
}

/// Configuration options for [`InjectableDecoratorHandler`].
#[derive(Debug, Clone)]
pub struct InjectableHandlerOptions {
    pub is_core: bool,
    pub strict_ctor_deps: bool,
    pub include_class_metadata: bool,
    pub compilation_mode: CompilationMode,
    /// When `true` (default), throws `ErrorCode::InjectableDuplicateProv` if the class already
    /// declares a `ɵprov` member; when `false`, skips emitting a duplicate `ɵprov`.
    pub error_on_duplicate_prov: bool,
}

impl Default for InjectableHandlerOptions {
    fn default() -> Self {
        Self {
            is_core: false,
            strict_ctor_deps: false,
            include_class_metadata: true,
            compilation_mode: CompilationMode::Full,
            error_on_duplicate_prov: true,
        }
    }
}

/// Decorator handler compiling `@Injectable` declarations to `ɵfac` + `ɵprov` (full/local) or
/// `ɵfac` + `ɵɵngDeclareInjectable` (partial).
///
/// Mirrors `InjectableDecoratorHandler` in
/// `@angular/compiler-cli/src/ngtsc/annotations/src/injectable.ts`.
pub struct InjectableDecoratorHandler<'a> {
    reflector: &'a dyn ReflectionHost,
    injectable_registry: &'a dyn InjectableRegistry,
    perf: &'a dyn PerfRecorder,
    options: InjectableHandlerOptions,
}

impl<'a> InjectableDecoratorHandler<'a> {
    /// Creates a new [`InjectableDecoratorHandler`].
    pub fn new(
        reflector: &'a dyn ReflectionHost,
        injectable_registry: &'a dyn InjectableRegistry,
        perf: &'a dyn PerfRecorder,
        options: InjectableHandlerOptions,
    ) -> Self {
        Self {
            reflector,
            injectable_registry,
            perf,
            options,
        }
    }

    /// Handler precedence (`HandlerPrecedence::Shared`).
    #[inline]
    pub const fn precedence(&self) -> HandlerPrecedence {
        HandlerPrecedence::Shared
    }

    /// Handler diagnostic/registration name (`"InjectableDecoratorHandler"`).
    #[inline]
    pub const fn name(&self) -> &'static str {
        "InjectableDecoratorHandler"
    }

    /// Returns the handler configuration options.
    #[inline]
    pub const fn options(&self) -> &InjectableHandlerOptions {
        &self.options
    }

    /// Detects `@Injectable` on `node`.
    pub fn detect(
        &self,
        _node: &ClassDeclaration,
        decorators: Option<&[Decorator]>,
    ) -> Option<DetectResult<Decorator>> {
        let decs = decorators?;
        let decorator = find_angular_decorator(decs, "Injectable", self.options.is_core)?.clone();
        Some(DetectResult {
            trigger: Some(decorator.node),
            decorator: Some(decorator.clone()),
            metadata: decorator,
        })
    }

    /// Analyzes `@Injectable` metadata (`providedIn`, `useClass`, `useFactory`, `useExisting`,
    /// `useValue`, `deps`) and constructor DI dependencies.
    pub fn analyze(
        &self,
        node: &ClassDeclaration,
        decorator: &Decorator,
    ) -> Result<AnalysisOutput<InjectableHandlerData>, FatalDiagnosticError> {
        self.perf.event_count(PerfEvent::AnalyzeInjectable);

        let meta = extract_injectable_metadata(node, decorator, self.reflector, self.options.is_core)?;
        let ctor_deps = extract_injectable_ctor_deps(
            node,
            &meta,
            decorator,
            self.reflector,
            self.options.is_core,
            self.options.strict_ctor_deps,
        )?;
        let class_metadata = if self.options.include_class_metadata {
            extract_class_metadata(node, self.reflector, self.options.is_core, false, None)?
        } else {
            None
        };

        let decorators = self.reflector.get_decorators_of_declaration(node.node);
        let needs_factory = decorators.as_ref().is_none_or(|decs| {
            decs.iter().all(|current| {
                let is_core_dec = if self.options.is_core {
                    true
                } else {
                    is_angular_core(current)
                };
                if !is_core_dec {
                    return true;
                }
                let exported_name = current
                    .import
                    .as_ref()
                    .map_or(current.name.as_str(), |i| i.name.as_str());
                exported_name == "Injectable"
            })
        });

        Ok(AnalysisOutput::of(InjectableHandlerData {
            meta,
            class_metadata,
            ctor_deps,
            needs_factory,
        }))
    }

    /// `@Injectable` has `HandlerPrecedence::Shared` and produces no semantic symbol (`None`).
    #[inline]
    pub const fn symbol(&self) -> Option<()> {
        None
    }

    /// Registers [`InjectableMeta`] in [`InjectableRegistry`] (skipped in `CompilationMode::Local`).
    pub fn register(&self, node: &ClassDeclaration, analysis: &InjectableHandlerData) {
        if self.options.compilation_mode == CompilationMode::Local {
            return;
        }
        self.injectable_registry.register_injectable(
            node.clone(),
            InjectableMeta {
                ctor_deps: analysis.ctor_deps.clone(),
            },
        );
    }

    /// Validates inherited constructor DI compatibility in non-local mode when no `use*` provider
    /// override is configured.
    pub fn resolve(
        &self,
        node: &ClassDeclaration,
        analysis: &InjectableHandlerData,
    ) -> ResolveResult<()> {
        if self.options.compilation_mode == CompilationMode::Local {
            return ResolveResult::default();
        }

        if requires_valid_ctor(&analysis.meta)
            && let Some(diag) = check_inheritance_of_injectable(
                node,
                self.injectable_registry,
                self.reflector,
                self.options.strict_ctor_deps,
                "Injectable",
            )
        {
            return ResolveResult::from_diagnostics(vec![diag]);
        }

        ResolveResult::default()
    }

    /// Compiles full Ivy definitions (`ɵfac` + `ɵprov` + `setClassMetadata`).
    pub fn compile_full(
        &self,
        node: &ClassDeclaration,
        analysis: &InjectableHandlerData,
    ) -> Result<Vec<CompileResult>, FatalDiagnosticError> {
        self.compile_inner(
            compile_ng_factory_def_field,
            |meta| compile_injectable(meta, false),
            compile_class_metadata,
            node,
            analysis,
        )
    }

    /// Compiles partial linker declarations (`ɵfac` via `ɵɵngDeclareFactory` + `ɵprov` via
    /// `ɵɵngDeclareInjectable` + `ɵɵngDeclareClassMetadata`).
    pub fn compile_partial(
        &self,
        node: &ClassDeclaration,
        analysis: &InjectableHandlerData,
    ) -> Result<Vec<CompileResult>, FatalDiagnosticError> {
        self.compile_inner(
            compile_declare_factory,
            compile_declare_injectable_from_metadata,
            compile_declare_class_metadata,
            node,
            analysis,
        )
    }

    /// Compiles local-mode Ivy definitions (`ɵfac` + `ɵprov` + `setClassMetadata`).
    pub fn compile_local(
        &self,
        node: &ClassDeclaration,
        analysis: &InjectableHandlerData,
    ) -> Result<Vec<CompileResult>, FatalDiagnosticError> {
        self.compile_full(node, analysis)
    }

    fn compile_inner<FFac, FInj, FMeta>(
        &self,
        compile_factory_fn: FFac,
        compile_injectable_fn: FInj,
        compile_class_metadata_fn: FMeta,
        node: &ClassDeclaration,
        analysis: &InjectableHandlerData,
    ) -> Result<Vec<CompileResult>, FatalDiagnosticError>
    where
        FFac: Fn(&R3FactoryMetadata) -> CompileResult,
        FInj: Fn(&R3InjectableMetadata) -> R3CompiledExpression,
        FMeta: Fn(&R3ClassMetadata) -> Expression,
    {
        let mut results = Vec::new();

        if analysis.needs_factory {
            let fac_meta = to_factory_metadata(
                analysis.meta.name.clone(),
                analysis.meta.r#type.clone(),
                analysis.meta.type_argument_count,
                analysis.ctor_deps.clone(),
                FactoryTarget::Injectable,
            );
            let mut factory_res = compile_factory_fn(&fac_meta);
            if let Some(cm) = &analysis.class_metadata {
                factory_res
                    .statements
                    .push(compile_class_metadata_fn(cm).to_stmt());
            }
            results.push(factory_res);
        }

        let existing_prov = self
            .reflector
            .get_members_of_class(node)
            .into_iter()
            .find(|member| member.name == "ɵprov");

        if let Some(prov_member) = &existing_prov
            && self.options.error_on_duplicate_prov
        {
            return Err(FatalDiagnosticError::new(
                ErrorCode::InjectableDuplicateProv,
                prov_member
                    .name_node
                    .or(prov_member.node)
                    .unwrap_or(node.node),
                "Injectables cannot contain a static ɵprov property, because the compiler is going to generate one.",
            ));
        }

        if existing_prov.is_none() {
            let res = compile_injectable_fn(&analysis.meta);
            results.push(CompileResult::new(
                "ɵprov",
                Some(res.expression),
                res.statements,
                res.r#type,
            ));
        }

        Ok(results)
    }
}

impl crate::transform::DecoratorHandler for InjectableDecoratorHandler<'_> {
    type Metadata = Decorator;
    type Analysis = InjectableHandlerData;
    type Resolution = ();

    fn name(&self) -> &str {
        InjectableDecoratorHandler::name(self)
    }

    fn precedence(&self) -> HandlerPrecedence {
        InjectableDecoratorHandler::precedence(self)
    }

    fn detect(
        &self,
        node: &ClassDeclaration,
        decorators: Option<&[Decorator]>,
    ) -> Option<DetectResult<Self::Metadata>> {
        InjectableDecoratorHandler::detect(self, node, decorators)
    }

    fn analyze(
        &self,
        node: &ClassDeclaration,
        metadata: &Self::Metadata,
    ) -> Result<AnalysisOutput<Self::Analysis>, FatalDiagnosticError> {
        InjectableDecoratorHandler::analyze(self, node, metadata)
    }

    fn symbol(
        &self,
        _node: &ClassDeclaration,
        _analysis: &Self::Analysis,
    ) -> Option<crate::incremental::semantic_graph::SemanticSymbolRef> {
        None
    }

    fn register(&self, node: &ClassDeclaration, analysis: &Self::Analysis) {
        InjectableDecoratorHandler::register(self, node, analysis);
    }

    fn resolve(
        &self,
        node: &ClassDeclaration,
        analysis: &Self::Analysis,
        _symbol: Option<&crate::incremental::semantic_graph::SemanticSymbolRef>,
    ) -> Result<ResolveResult<Self::Resolution>, FatalDiagnosticError> {
        Ok(InjectableDecoratorHandler::resolve(self, node, analysis))
    }

    fn compile_full(
        &self,
        node: &ClassDeclaration,
        analysis: &Self::Analysis,
        _resolution: Option<&Self::Resolution>,
        _constant_pool: &mut ngrs_compiler::ConstantPool,
    ) -> Vec<CompileResult> {
        match InjectableDecoratorHandler::compile_full(self, node, analysis) {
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
            match InjectableDecoratorHandler::compile_partial(self, node, analysis) {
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
        match InjectableDecoratorHandler::compile_local(self, node, analysis) {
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

/// Extracts [`R3InjectableMetadata`] from an `@Injectable(...)` decorator.
///
/// Mirrors `extractInjectableMetadata` in `injectable.ts`.
pub fn extract_injectable_metadata(
    clazz: &ClassDeclaration,
    decorator: &Decorator,
    reflector: &dyn ReflectionHost,
    is_core: bool,
) -> Result<R3InjectableMetadata, FatalDiagnosticError> {
    let name = clazz.name.clone();
    let r#type = wrap_type_reference(clazz);
    let type_argument_count = reflector.get_generic_arity_of_class(clazz).unwrap_or(0);

    let Some(args) = &decorator.args else {
        return Err(FatalDiagnosticError::new(
            ErrorCode::DecoratorNotCalled,
            decorator.node,
            "@Injectable must be called",
        ));
    };

    if args.is_empty() {
        return Ok(R3InjectableMetadata {
            name,
            r#type,
            type_argument_count,
            provided_in: create_may_be_forward_ref_expression(NULL_EXPR, ForwardRefHandling::None),
            use_class: None,
            use_factory: None,
            use_existing: None,
            use_value: None,
            deps: None,
        });
    }

    if args.len() > 1 {
        let err_anchor = args.get(2).copied().unwrap_or(args[1]);
        return Err(FatalDiagnosticError::new(
            ErrorCode::DecoratorArityWrong,
            err_anchor,
            "Too many arguments to @Injectable",
        ));
    }

    let meta_node = args[0];
    if !is_object_literal_expression(meta_node) {
        return Err(FatalDiagnosticError::new(
            ErrorCode::DecoratorArgNotLiteral,
            meta_node,
            "@Injectable argument must be an object literal",
        ));
    }

    let meta = reflect_object_literal(meta_node);

    let provided_in = match meta.get("providedIn") {
        Some(&expr) => get_provider_expression(expr, reflector, is_core),
        None => create_may_be_forward_ref_expression(NULL_EXPR, ForwardRefHandling::None),
    };

    let mut deps: Option<Vec<R3DependencyMetadata>> = None;
    if (meta.contains_key("useClass") || meta.contains_key("useFactory"))
        && let Some(&deps_expr) = meta.get("deps")
    {
        if !is_array_literal_expression(deps_expr) {
            return Err(FatalDiagnosticError::new(
                ErrorCode::ValueNotLiteral,
                deps_expr,
                "@Injectable deps metadata must be an inline array",
            ));
        }
        deps = Some(
            deps_expr
                .as_array_literal_expression()
                .elements()
                .nodes()
                .iter()
                .map(|&dep| get_dep(dep, reflector, is_core))
                .collect(),
        );
    }

    let mut result = R3InjectableMetadata {
        name,
        r#type,
        type_argument_count,
        provided_in,
        use_class: None,
        use_factory: None,
        use_existing: None,
        use_value: None,
        deps: None,
    };

    if let Some(&use_value) = meta.get("useValue") {
        result.use_value = Some(get_provider_expression(use_value, reflector, is_core));
    } else if let Some(&use_existing) = meta.get("useExisting") {
        result.use_existing = Some(get_provider_expression(use_existing, reflector, is_core));
    } else if let Some(&use_class) = meta.get("useClass") {
        result.use_class = Some(get_provider_expression(use_class, reflector, is_core));
        result.deps = deps;
    } else if let Some(&use_factory) = meta.get("useFactory") {
        result.use_factory = Some(Expression::WrappedNode(WrappedNodeExpr::new(use_factory)));
        result.deps = deps;
    }

    Ok(result)
}

fn get_provider_expression(
    expression: P<Node>,
    reflector: &dyn ReflectionHost,
    is_core: bool,
) -> MaybeForwardRefExpression {
    let unwrapped = try_unwrap_forward_ref_with_core(expression, reflector, is_core);
    let target = unwrapped.unwrap_or(expression);
    let handling = if unwrapped.is_some() {
        ForwardRefHandling::Unwrapped
    } else {
        ForwardRefHandling::None
    };
    create_may_be_forward_ref_expression(
        Expression::WrappedNode(WrappedNodeExpr::new(target)),
        handling,
    )
}

fn extract_injectable_ctor_deps(
    clazz: &ClassDeclaration,
    meta: &R3InjectableMetadata,
    decorator: &Decorator,
    reflector: &dyn ReflectionHost,
    is_core: bool,
    strict_ctor_deps: bool,
) -> Result<R3FactoryDeps, FatalDiagnosticError> {
    let Some(args) = &decorator.args else {
        return Err(FatalDiagnosticError::new(
            ErrorCode::DecoratorNotCalled,
            decorator.node,
            "@Injectable must be called",
        ));
    };

    if args.is_empty() {
        if strict_ctor_deps && !is_abstract_class_declaration(clazz) {
            return Ok(
                match get_valid_constructor_dependencies(clazz, reflector, is_core)? {
                    Some(list) => R3FactoryDeps::Valid(list),
                    None => R3FactoryDeps::None,
                },
            );
        }
        return Ok(unwrap_constructor_dependencies(
            get_constructor_dependencies(clazz, reflector, is_core)?,
        ));
    }

    if args.len() == 1 {
        let raw_ctor_deps = get_constructor_dependencies(clazz, reflector, is_core)?;
        if strict_ctor_deps && !is_abstract_class_declaration(clazz) && requires_valid_ctor(meta) {
            return Ok(match validate_constructor_dependencies(clazz, raw_ctor_deps)? {
                Some(list) => R3FactoryDeps::Valid(list),
                None => R3FactoryDeps::None,
            });
        }
        return Ok(unwrap_constructor_dependencies(raw_ctor_deps));
    }

    Ok(R3FactoryDeps::None)
}

/// Returns `true` when `meta` does not configure `useValue`, `useExisting`, `useClass`, or
/// `useFactory`, and therefore instantiates the class via its constructor.
#[inline]
pub fn requires_valid_ctor(meta: &R3InjectableMetadata) -> bool {
    meta.use_value.is_none()
        && meta.use_existing.is_none()
        && meta.use_class.is_none()
        && meta.use_factory.is_none()
}

fn get_dep(dep: P<Node>, reflector: &dyn ReflectionHost, is_core: bool) -> R3DependencyMetadata {
    let mut meta = R3DependencyMetadata {
        token: Some(Expression::WrappedNode(WrappedNodeExpr::new(dep))),
        attribute_name_type: None,
        host: false,
        optional: false,
        self_: false,
        skip_self: false,
    };

    if is_array_literal_expression(dep) {
        for &el in dep.as_array_literal_expression().elements().nodes() {
            let mut is_decorator_entry = false;
            if is_identifier(el) {
                is_decorator_entry =
                    maybe_update_dep_decorator(&mut meta, el, None, reflector, is_core);
            } else if is_new_expression(el) {
                let new_expr = el.as_new_expression();
                if is_identifier(new_expr.expression()) {
                    let token_arg = new_expr
                        .arguments()
                        .and_then(|list| list.nodes().first().copied());
                    is_decorator_entry = maybe_update_dep_decorator(
                        &mut meta,
                        new_expr.expression(),
                        token_arg,
                        reflector,
                        is_core,
                    );
                }
            }

            if !is_decorator_entry {
                meta.token = Some(Expression::WrappedNode(WrappedNodeExpr::new(el)));
            }
        }
    }

    meta
}

fn maybe_update_dep_decorator(
    meta: &mut R3DependencyMetadata,
    dec_id: P<Node>,
    token_arg: Option<P<Node>>,
    reflector: &dyn ReflectionHost,
    is_core: bool,
) -> bool {
    let resolved_name = if is_core && reflector.get_import_of_identifier(dec_id).is_none() {
        dec_id.text().to_owned()
    } else {
        let Some(source) = reflector.get_import_of_identifier(dec_id) else {
            return false;
        };
        if source.from != CORE_MODULE {
            return false;
        }
        source.name
    };

    match resolved_name.as_str() {
        "Inject" => {
            if let Some(tok) = token_arg {
                meta.token = Some(Expression::WrappedNode(WrappedNodeExpr::new(tok)));
            }
            true
        }
        "Optional" => {
            meta.optional = true;
            true
        }
        "SkipSelf" => {
            meta.skip_self = true;
            true
        }
        "Self" => {
            meta.self_ = true;
            true
        }
        "Host" => {
            meta.host = true;
            true
        }
        _ => false,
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
    use crate::annotations::directive::InjectableClassRegistry;
    use crate::diagnostics::{ErrorCode, ng_error_code};
    use crate::imports::ImportManager;
    use crate::perf::NOOP_PERF_RECORDER;
    use crate::reflection::{ClassDeclaration, ReflectionHost, TypeScriptReflectionHost};
    use crate::translator::{TranslatorOptions, print_node, translate_expression};

    const CORE_DTS: &str = r"
        export declare function Injectable(meta?: any): ClassDecorator;
        export declare function Pipe(meta?: any): ClassDecorator;
        export declare function Inject(token: any): any;
        export declare const Optional: any;
        export declare const SkipSelf: any;
        export declare function forwardRef(fn: () => any): any;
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
    fn compiles_injectable_variants_and_validates_inheritance_and_duplicate_prov() {
        let program = make_program(&[(
            "/inj.ts",
            r"
            import { Injectable, Pipe, Inject, Optional, SkipSelf, forwardRef } from '@angular/core';

            export class DepSvc {}

            @Injectable({
                providedIn: 'root',
                useFactory: (dep: DepSvc) => new RootService(),
                deps: [[new Inject(DepSvc), Optional, SkipSelf]],
            })
            export class RootService {}

            @Injectable({
                providedIn: forwardRef(() => LazyMod),
                useExisting: forwardRef(() => AltService),
            })
            export class AliasService {}

            export class LazyMod {}
            export class AltService {}

            export class UndecoratedBase {
                constructor(x: string) {}
            }

            @Injectable()
            export class BrokenChildService extends UndecoratedBase {}

            @Injectable()
            @Pipe({ name: 'combo' })
            export class ComboPipeService {}

            @Injectable()
            export class DupProvService {
                static ɵprov = null;
            }
            ",
        )]);

        let host = TypeScriptReflectionHost::from_program(program);
        let reflector: &dyn ReflectionHost = &host;
        let inj_reg = InjectableClassRegistry::new(reflector, false);

        let handler = InjectableDecoratorHandler::new(
            reflector,
            &inj_reg,
            &NOOP_PERF_RECORDER,
            InjectableHandlerOptions {
                strict_ctor_deps: true,
                ..InjectableHandlerOptions::default()
            },
        );

        let sf = program.get_source_file("/inj.ts").unwrap();
        let mut import_mgr = ImportManager::default();

        // 1. RootService with providedIn: 'root', useFactory, deps
        let root_cls = get_class(program, "/inj.ts", "RootService");
        let root_det = handler
            .detect(
                &root_cls,
                reflector.get_decorators_of_declaration(root_cls.node).as_deref(),
            )
            .unwrap();
        let root_analysis = handler
            .analyze(&root_cls, &root_det.metadata)
            .unwrap()
            .analysis
            .unwrap();
        assert!(root_analysis.needs_factory);
        handler.register(&root_cls, &root_analysis);

        let full = handler.compile_full(&root_cls, &root_analysis).unwrap();
        assert_eq!(full.len(), 2);
        assert_eq!(full[0].name, "ɵfac");
        assert_eq!(full[1].name, "ɵprov");
        let prov_js = print_node(translate_expression(
            sf,
            full[1].initializer.as_ref().unwrap(),
            &mut import_mgr,
            TranslatorOptions::default(),
        ));
        assert!(prov_js.contains("ɵɵdefineInjectable"));
        assert!(prov_js.contains("providedIn:") && prov_js.contains("root"));

        let partial = handler.compile_partial(&root_cls, &root_analysis).unwrap();
        let partial_prov_js = print_node(translate_expression(
            sf,
            partial[1].initializer.as_ref().unwrap(),
            &mut import_mgr,
            TranslatorOptions::default(),
        ));
        assert!(partial_prov_js.contains("ɵɵngDeclareInjectable"));

        // 2. AliasService with forwardRef providedIn + useExisting
        let alias_cls = get_class(program, "/inj.ts", "AliasService");
        let alias_det = handler
            .detect(
                &alias_cls,
                reflector
                    .get_decorators_of_declaration(alias_cls.node)
                    .as_deref(),
            )
            .unwrap();
        let alias_analysis = handler
            .analyze(&alias_cls, &alias_det.metadata)
            .unwrap()
            .analysis
            .unwrap();
        let alias_full = handler.compile_full(&alias_cls, &alias_analysis).unwrap();
        let alias_prov_js = print_node(translate_expression(
            sf,
            alias_full[1].initializer.as_ref().unwrap(),
            &mut import_mgr,
            TranslatorOptions::default(),
        ));
        assert!(
            alias_prov_js.contains("forwardRef") && alias_prov_js.contains("LazyMod"),
            "unexpected alias_prov_js: {alias_prov_js}"
        );
        assert!(
            alias_prov_js.contains("ɵɵinject(AltService)"),
            "unexpected alias_prov_js: {alias_prov_js}"
        );

        // 3. BrokenChildService inheriting undecorated constructor
        let broken_cls = get_class(program, "/inj.ts", "BrokenChildService");
        let broken_det = handler
            .detect(
                &broken_cls,
                reflector
                    .get_decorators_of_declaration(broken_cls.node)
                    .as_deref(),
            )
            .unwrap();
        let broken_analysis = handler
            .analyze(&broken_cls, &broken_det.metadata)
            .unwrap()
            .analysis
            .unwrap();
        let res = handler.resolve(&broken_cls, &broken_analysis);
        let diags = res.diagnostics.expect("inherited undecorated ctor diagnostic");
        assert_eq!(
            diags[0].code,
            ng_error_code(ErrorCode::DirectiveInheritsUndecoratedCtor)
        );

        // 4. ComboPipeService (@Injectable + @Pipe) -> needs_factory = false!
        let combo_cls = get_class(program, "/inj.ts", "ComboPipeService");
        let combo_det = handler
            .detect(
                &combo_cls,
                reflector
                    .get_decorators_of_declaration(combo_cls.node)
                    .as_deref(),
            )
            .unwrap();
        let combo_analysis = handler
            .analyze(&combo_cls, &combo_det.metadata)
            .unwrap()
            .analysis
            .unwrap();
        assert!(!combo_analysis.needs_factory);
        let combo_compiled = handler.compile_full(&combo_cls, &combo_analysis).unwrap();
        assert_eq!(combo_compiled.len(), 1);
        assert_eq!(combo_compiled[0].name, "ɵprov");

        // 5. Duplicate ɵprov throws InjectableDuplicateProv
        let dup_cls = get_class(program, "/inj.ts", "DupProvService");
        let dup_det = handler
            .detect(
                &dup_cls,
                reflector.get_decorators_of_declaration(dup_cls.node).as_deref(),
            )
            .unwrap();
        let dup_analysis = handler
            .analyze(&dup_cls, &dup_det.metadata)
            .unwrap()
            .analysis
            .unwrap();
        let err = handler.compile_full(&dup_cls, &dup_analysis).unwrap_err();
        assert_eq!(err.code, ErrorCode::InjectableDuplicateProv);
    }
}
