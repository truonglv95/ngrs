//! `@NgModule` decorator handler (`NgModuleDecoratorHandler`), analysis/resolution metadata, and
//! full/partial/local Ivy compilation (`ɵfac`, `ɵmod`, `ɵinj`, `ɵsetClassMetadata`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/annotations/ng_module/src/handler.ts`.

use std::cell::RefCell;

use indexmap::{IndexMap, IndexSet};
use ngrs_compiler::core::SchemaMetadata;
use ngrs_compiler::output::output_ast::{
    self as o, DYNAMIC_TYPE, Expression, LiteralArrayExpr, LiteralExpr, ReturnStmt,
    Statement, TypeofExpr, WrappedNodeExpr, fn_expr_full, import_expr,
};
use ngrs_compiler::render3::partial::{
    compile_declare_class_metadata, compile_declare_injector_from_metadata,
    compile_declare_ng_module_from_metadata,
};
use ngrs_compiler::render3::r3_class_metadata_compiler::{
    R3ClassMetadata, R3ClassMetadataCtorParameter, R3CtorParameters, compile_class_metadata,
};
use ngrs_compiler::render3::r3_factory::{
    FactoryTarget, R3ConstructorFactoryMetadata, R3DependencyMetadata as R3FactoryDepMeta,
    R3FactoryDeps, R3FactoryMetadata,
};
use ngrs_compiler::render3::r3_identifiers::Identifiers as R3;
use ngrs_compiler::render3::r3_injector_compiler::{R3InjectorMetadata, compile_injector};
use ngrs_compiler::render3::r3_module_compiler::{
    R3NgModuleMetadata, R3NgModuleMetadataCommon, R3NgModuleMetadataGlobal,
    R3NgModuleMetadataIsolated, R3NgModuleMetadataLocal, R3SelectorScopeMode, compile_ng_module,
};
use ngrs_compiler::render3::util::{R3CompiledExpression, R3Reference};
use ngrs_compiler::render3::view::api::{R3DependencyMetadata, R3DirectiveDeps};
use tsrs_ast::{
    Kind, Node, NodeFactory, NodeVisitor, NodeVisitorHooks, SourceFile,
    is_array_literal_expression, is_call_expression, is_identifier, is_object_literal_expression,
    is_property_access_expression, is_spread_element, is_string_literal_like, new_node_visitor,
};
use tsrs_core::{P, TextRange};

use super::module_with_providers::{
    as_resolved_module_with_providers, create_module_with_providers_resolver,
    promote_to_class_reference,
};
use crate::cycles::CycleAnalyzer;
use crate::diagnostics::{
    ErrorCode, FatalDiagnosticError, NgDiagnostic, NgDiagnosticCategory, NgRelatedInformation,
    add_diagnostic_chain, make_diagnostic, make_diagnostic_chain, make_diagnostic_with_category,
    make_related_information,
};
use crate::imports::{
    CORE_MODULE, ImportFlags, LocalCompilationExtraImportsTracker, Reference,
    ReferenceEmitResult, ReferenceEmitter, assert_successful_reference_emit,
};
use crate::incremental::semantic_graph::{SemanticDepGraphUpdater, SemanticSymbolRef};
use crate::incremental::semantic_graph::symbols::NgModuleSymbol;
use crate::metadata::{
    ExportedProviderStatusResolver, MetaKind, MetadataReader, MetadataRegistry, NgModuleMeta,
};
use crate::partial_evaluator::{
    DynamicValue, PartialEvaluator, ResolvedValue, combine_resolvers,
    create_forward_ref_resolver, try_unwrap_forward_ref, unwrap_expression,
};
use crate::perf::{NOOP_PERF_RECORDER, PerfEvent, PerfRecorder};
use crate::reflection::{
    ClassDeclaration, ClassMember, ClassMemberAccessLevel, CtorParameter,
    Decorator, ReflectionHost, TypeValueReference, UnavailableValue, reflect_object_literal,
};
use crate::scope::util::get_diagnostic_node;
use crate::scope::{ComponentScopeReader, LocalModuleScopeRegistry, LocalNgModuleData, ScopeData};
use crate::util::typescript::{get_source_file, is_from_dts_file};

pub use crate::annotations::common::{
    InjectableClassRegistry, InjectableMeta, InjectableRegistry, JitDeclarationRegistry,
    NoopReferencesRegistry, ReferencesRegistry, compile_declare_factory,
    compile_ng_factory_def_field, create_value_has_wrong_type_error, extract_schemas,
    find_angular_decorator, get_provider_diagnostics,
    is_angular_core_reference_with_potential_aliasing, is_angular_decorator,
    is_expression_forward_reference, to_r3_reference, value_reference_to_expression,
    wrap_function_expressions_in_parens, wrap_type_reference,
};
pub use crate::incremental::semantic_graph::symbols::{
    NgModuleSymbol as SemanticNgModuleSymbol, RemotelyScopedComponent as ModuleRemotelyScopedComponent,
};
pub use crate::transform::{
    AnalysisOutput, CompilationMode, CompileResult, DecoratorHandler, DetectResult,
    HandlerPrecedence, ResolveResult,
};

/// Returns `true` if `sf` imports from a relative barrel (`./index`, `.`, `..`, `../`), which
/// commonly forms an ESM cycle where `NgModule.imports` entries are still `undefined` at the
/// time the decorator definition is evaluated.
fn source_imports_barrel(sf: P<SourceFile>) -> bool {
    sf.text().lines().any(|line| {
        let line = line.trim_start();
        if !(line.starts_with("import ") || line.starts_with("export ")) {
            return false;
        }
        let Some(idx) = line.rfind(" from ") else {
            return false;
        };
        let spec = line[idx + 6..]
            .trim()
            .trim_end_matches(';')
            .trim_matches(|c| c == '\'' || c == '"');
        matches!(spec, "." | ".." | "./" | "../")
            || spec.ends_with("/index")
            || (spec.starts_with('.') && spec.ends_with('/'))
    })
}

/// Wraps `expr` as `i0.forwardRef(() => expr)` so it is resolved lazily.
fn wrap_in_forward_ref(expr: Expression) -> Expression {
    import_expr(R3::forward_ref()).call_fn(vec![o::arrow_fn(Vec::new(), expr)])
}

/// A top-level expression inside `@NgModule.imports` paired with its resolved class references.
///
/// Mirrors `TopLevelImportedExpression` in `ng_module/src/handler.ts`.
#[derive(Debug, Clone, PartialEq)]
pub struct TopLevelImportedExpression {
    pub expression: P<Node>,
    pub resolved_references: Vec<Reference<ClassDeclaration>>,
    pub has_module_with_providers: bool,
}

/// Analysis output produced by [`NgModuleDecoratorHandler::analyze`].
///
/// Mirrors `NgModuleAnalysis` in `ng_module/src/handler.ts`.
#[derive(Debug, Clone, PartialEq)]
pub struct NgModuleAnalysis {
    pub r#mod: R3NgModuleMetadata,
    pub inj: R3InjectorMetadata,
    pub fac: R3FactoryMetadata,
    pub class_metadata: Option<R3ClassMetadata>,
    pub declarations: Vec<Reference<ClassDeclaration>>,
    pub raw_declarations: Option<P<Node>>,
    pub schemas: Vec<SchemaMetadata>,
    pub imports: Vec<TopLevelImportedExpression>,
    pub import_refs: Vec<Reference<ClassDeclaration>>,
    pub raw_imports: Option<P<Node>>,
    pub exports: Vec<Reference<ClassDeclaration>>,
    pub raw_exports: Option<P<Node>>,
    pub id: Option<Expression>,
    pub factory_symbol_name: String,
    pub providers_requiring_factory: Option<Vec<Reference<ClassDeclaration>>>,
    pub providers: Option<P<Node>>,
    pub remote_scopes_may_require_cycle_protection: bool,
    pub imports_may_be_cyclic: bool,
    pub decorator: Option<P<Node>>,
}

impl NgModuleAnalysis {
    /// Projects `declarations`, `import_refs`, and `exports` into [`LocalNgModuleData`].
    pub fn to_local_ng_module_data(&self) -> LocalNgModuleData {
        LocalNgModuleData {
            declarations: self.declarations.clone(),
            imports: self.import_refs.clone(),
            exports: self.exports.clone(),
        }
    }
}

/// Resolution output produced by [`NgModuleDecoratorHandler::resolve`].
///
/// Mirrors `NgModuleResolution` in `ng_module/src/handler.ts`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NgModuleResolution {
    pub injector_imports: Vec<Expression>,
}

/// Configuration flags for [`NgModuleDecoratorHandler`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NgModuleHandlerOptions {
    pub is_core: bool,
    pub annotate_for_closure_compiler: bool,
    pub only_publish_public_typings: bool,
    pub include_class_metadata: bool,
    pub include_selector_scope: bool,
    pub compilation_mode: CompilationMode,
    pub emit_declaration_only: bool,
}

impl Default for NgModuleHandlerOptions {
    fn default() -> Self {
        Self {
            is_core: false,
            annotate_for_closure_compiler: false,
            only_publish_public_typings: false,
            include_class_metadata: true,
            include_selector_scope: true,
            compilation_mode: CompilationMode::Full,
            emit_declaration_only: false,
        }
    }
}

/// Compiles `@NgModule` annotations into `ɵfac`, `ɵmod`, and `ɵinj` Ivy definitions.
///
/// Mirrors `NgModuleDecoratorHandler` in
/// `@angular/compiler-cli/src/ngtsc/annotations/ng_module/src/handler.ts`.
pub struct NgModuleDecoratorHandler<'a, H: ReflectionHost + ?Sized = dyn ReflectionHost> {
    reflector: &'a H,
    evaluator: &'a PartialEvaluator<'a, H>,
    meta_reader: &'a dyn MetadataReader,
    meta_registry: &'a dyn MetadataRegistry,
    scope_registry: &'a LocalModuleScopeRegistry<'a>,
    references_registry: &'a dyn ReferencesRegistry,
    exported_provider_status_resolver: &'a ExportedProviderStatusResolver<&'a dyn MetadataReader>,
    semantic_dep_graph_updater: Option<&'a RefCell<SemanticDepGraphUpdater>>,
    ref_emitter: &'a ReferenceEmitter<'a>,
    injectable_registry: &'a InjectableClassRegistry<'a, H>,
    perf: &'a dyn PerfRecorder,
    local_compilation_extra_imports_tracker:
        Option<&'a RefCell<LocalCompilationExtraImportsTracker<'a>>>,
    jit_declaration_registry: &'a JitDeclarationRegistry,
    cycle_analyzer: Option<&'a CycleAnalyzer<'a>>,
    options: NgModuleHandlerOptions,
}

impl<'a, H: ReflectionHost + ?Sized> NgModuleDecoratorHandler<'a, H> {
    pub const NAME: &'static str = "NgModuleDecoratorHandler";
    pub const PRECEDENCE: HandlerPrecedence = HandlerPrecedence::Primary;

    /// Creates a new [`NgModuleDecoratorHandler`].
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        reflector: &'a H,
        evaluator: &'a PartialEvaluator<'a, H>,
        meta_reader: &'a dyn MetadataReader,
        meta_registry: &'a dyn MetadataRegistry,
        scope_registry: &'a LocalModuleScopeRegistry<'a>,
        references_registry: &'a dyn ReferencesRegistry,
        exported_provider_status_resolver: &'a ExportedProviderStatusResolver<&'a dyn MetadataReader>,
        semantic_dep_graph_updater: Option<&'a RefCell<SemanticDepGraphUpdater>>,
        ref_emitter: &'a ReferenceEmitter<'a>,
        injectable_registry: &'a InjectableClassRegistry<'a, H>,
        perf: Option<&'a dyn PerfRecorder>,
        local_compilation_extra_imports_tracker: Option<
            &'a RefCell<LocalCompilationExtraImportsTracker<'a>>,
        >,
        jit_declaration_registry: &'a JitDeclarationRegistry,
        options: NgModuleHandlerOptions,
    ) -> Self {
        Self {
            reflector,
            evaluator,
            meta_reader,
            meta_registry,
            scope_registry,
            references_registry,
            exported_provider_status_resolver,
            semantic_dep_graph_updater,
            ref_emitter,
            injectable_registry,
            perf: perf.unwrap_or(&NOOP_PERF_RECORDER),
            local_compilation_extra_imports_tracker,
            jit_declaration_registry,
            cycle_analyzer: None,
            options,
        }
    }

    /// Attaches a [`CycleAnalyzer`] so circular ESM `NgModule` imports (direct, transitive, or
    /// barrel-mediated) are detected and lazily wrapped with `forwardRef`.
    #[must_use]
    pub const fn with_cycle_analyzer(mut self, cycle_analyzer: &'a CycleAnalyzer<'a>) -> Self {
        self.cycle_analyzer = Some(cycle_analyzer);
        self
    }

    fn is_ng_module_in_import_cycle(
        &self,
        from_sf: P<SourceFile>,
        import_refs: &[Reference<ClassDeclaration>],
    ) -> bool {
        if let Some(ca) = self.cycle_analyzer {
            if import_refs.iter().any(|r| {
                get_source_file(r.node.node)
                    .is_some_and(|to_sf| to_sf != from_sf && ca.would_create_cycle(from_sf, to_sf).is_some())
            }) {
                return true;
            }
            if ca
                .import_graph()
                .imports_of(from_sf)
                .into_iter()
                .any(|direct_sf| direct_sf != from_sf && ca.would_create_cycle(from_sf, direct_sf).is_some())
            {
                return true;
            }
            return false;
        }
        source_imports_barrel(from_sf)
    }

    #[inline]
    pub const fn name(&self) -> &'static str {
        Self::NAME
    }

    #[inline]
    pub const fn precedence(&self) -> HandlerPrecedence {
        Self::PRECEDENCE
    }

    /// Scans `decorators` on `node` for an `@NgModule` decorator from `@angular/core`.
    pub fn detect(
        &self,
        _node: &ClassDeclaration,
        decorators: Option<&[Decorator]>,
    ) -> Option<DetectResult<Decorator>> {
        let decorators = decorators?;
        let decorator = find_angular_decorator(decorators, "NgModule", self.options.is_core)?;
        Some(DetectResult {
            trigger: Some(decorator.node),
            decorator: Some(decorator.clone()),
            metadata: decorator.clone(),
        })
    }

    /// Analyzes an `@NgModule` class and its decorator metadata.
    pub fn analyze(
        &self,
        node: &ClassDeclaration,
        decorator: &Decorator,
    ) -> Result<AnalysisOutput<NgModuleAnalysis>, FatalDiagnosticError> {
        self.perf.event_count(PerfEvent::AnalyzeNgModule);

        let name = node.name.clone();
        let Some(args) = decorator.args.as_deref() else {
            return Err(FatalDiagnosticError::new(
                ErrorCode::DecoratorArityWrong,
                decorator.node,
                "Incorrect number of arguments to @NgModule decorator",
            ));
        };
        if args.len() > 1 {
            return Err(FatalDiagnosticError::new(
                ErrorCode::DecoratorArityWrong,
                decorator.node,
                "Incorrect number of arguments to @NgModule decorator",
            ));
        }

        let (meta_node, ng_module) = if args.len() == 1 {
            let unwrapped = unwrap_expression(args[0]);
            if !is_object_literal_expression(unwrapped) {
                return Err(FatalDiagnosticError::new(
                    ErrorCode::DecoratorArgNotLiteral,
                    unwrapped,
                    "@NgModule argument must be an object literal",
                ));
            }
            (unwrapped, reflect_object_literal(unwrapped))
        } else {
            (decorator.node, IndexMap::new())
        };

        if ng_module.contains_key("jit") {
            self.jit_declaration_registry.add(node.clone());
            return Ok(AnalysisOutput::default());
        }

        if self.options.emit_declaration_only {
            return self.analyze_for_declaration_only(node, &name, &ng_module, decorator);
        }

        let forward_ref_resolver = create_forward_ref_resolver(self.options.is_core);
        let mwp_resolver =
            create_module_with_providers_resolver(self.reflector, self.options.is_core);
        let module_resolvers = combine_resolvers(vec![&mwp_resolver, &forward_ref_resolver]);

        let allow_unresolved = self.options.compilation_mode == CompilationMode::Local;
        let mut diagnostics: Vec<NgDiagnostic> = Vec::new();

        // 1. Resolve `declarations`
        let mut declaration_refs: Vec<Reference<ClassDeclaration>> = Vec::new();
        let raw_declarations = ng_module.get("declarations").copied();
        if let Some(raw_decls) = raw_declarations {
            let declaration_meta = self
                .evaluator
                .evaluate_with_resolver(raw_decls, Some(&forward_ref_resolver));
            declaration_refs = self
                .resolve_type_list(
                    raw_decls,
                    &declaration_meta,
                    &name,
                    "declarations",
                    0,
                    allow_unresolved,
                )?
                .references;

            for ref_ in &declaration_refs {
                if is_from_dts_file(ref_.node.node) {
                    let error_node = ref_.get_origin_for_diagnostics(raw_decls, None);
                    diagnostics.push(make_diagnostic(
                        ErrorCode::NgModuleInvalidDeclaration,
                        error_node,
                        format!(
                            "Cannot declare '{}' in an NgModule as it's not a part of the current compilation.",
                            ref_.node.name
                        ),
                        Some(vec![make_related_information(
                            ref_.node.name_node,
                            format!("'{}' is declared here.", ref_.node.name),
                        )]),
                    ));
                }
            }
        }

        if !diagnostics.is_empty() {
            return Ok(AnalysisOutput::errors(diagnostics));
        }

        // 2. Resolve `imports`
        let mut import_refs: Vec<Reference<ClassDeclaration>> = Vec::new();
        let raw_imports = ng_module.get("imports").copied();
        if let Some(raw_imps) = raw_imports {
            let imports_meta = self
                .evaluator
                .evaluate_with_resolver(raw_imps, Some(&module_resolvers));
            if let Some(fatal) = mwp_resolver.take_fatal_error() {
                return Err(fatal);
            }
            let result = self.resolve_type_list(
                raw_imps,
                &imports_meta,
                &name,
                "imports",
                0,
                allow_unresolved,
            )?;

            if self.options.compilation_mode == CompilationMode::Local
                && let Some(tracker) = self.local_compilation_extra_imports_tracker
            {
                let mut tracker_mut = tracker.borrow_mut();
                for d in &result.dynamic_values {
                    tracker_mut.add_global_import_from_identifier(d.node);
                }
            }

            import_refs = result.references;
        }

        // 3. Resolve `exports`
        let mut export_refs: Vec<Reference<ClassDeclaration>> = Vec::new();
        let raw_exports = ng_module.get("exports").copied();
        if let Some(raw_exps) = raw_exports {
            let exports_meta = self
                .evaluator
                .evaluate_with_resolver(raw_exps, Some(&module_resolvers));
            if let Some(fatal) = mwp_resolver.take_fatal_error() {
                return Err(fatal);
            }
            export_refs = self
                .resolve_type_list(
                    raw_exps,
                    &exports_meta,
                    &name,
                    "exports",
                    0,
                    allow_unresolved,
                )?
                .references;
            self.references_registry
                .add_class_references(node.node, &export_refs);
        }

        // 4. Resolve `bootstrap`
        let mut bootstrap_refs: Vec<Reference<ClassDeclaration>> = Vec::new();
        let raw_bootstrap = ng_module.get("bootstrap").copied();
        if !allow_unresolved
            && let Some(raw_boot) = raw_bootstrap
        {
            let bootstrap_meta = self
                .evaluator
                .evaluate_with_resolver(raw_boot, Some(&forward_ref_resolver));
            bootstrap_refs = self
                .resolve_type_list(
                    raw_boot,
                    &bootstrap_meta,
                    &name,
                    "bootstrap",
                    0,
                    false,
                )?
                .references;

            for ref_ in &bootstrap_refs {
                if let Some(dir_meta) = self.meta_reader.get_directive_metadata(ref_)
                    && dir_meta.is_standalone
                {
                    diagnostics.push(make_standalone_bootstrap_diagnostic(
                        node,
                        ref_,
                        Some(raw_boot),
                    ));
                }
            }
        }

        // 5. Extract `schemas`
        let schemas = if self.options.compilation_mode != CompilationMode::Local
            && let Some(&schemas_expr) = ng_module.get("schemas")
        {
            match extract_schemas(schemas_expr, self.evaluator, "NgModule") {
                Ok(s) => s,
                Err(fatal) => {
                    diagnostics.push(fatal.to_diagnostic());
                    Vec::new()
                }
            }
        } else {
            Vec::new()
        };

        // 6. Extract `id`
        let mut id: Option<Expression> = None;
        if let Some(&id_expr) = ng_module.get("id") {
            if !is_module_id_expression(id_expr) {
                id = Some(Expression::WrappedNode(WrappedNodeExpr::new(id_expr)));
            } else {
                diagnostics.push(make_diagnostic_with_category(
                    ErrorCode::WarnNgModuleIdUnnecessary,
                    id_expr,
                    "Using 'module.id' for NgModule.id is a common anti-pattern that is ignored by the Angular compiler.",
                    None,
                    NgDiagnosticCategory::Warning,
                ));
            }
        }

        let value_context = get_source_file(node.node)
            .expect("ClassDeclaration must belong to a SourceFile");

        let exported_nodes: IndexSet<ClassDeclaration> =
            export_refs.iter().map(|r| r.node.clone()).collect();
        let mut declarations: Vec<R3Reference> = Vec::with_capacity(declaration_refs.len());
        let mut exported_declarations: Vec<Expression> = Vec::new();

        let mut bootstrap: Vec<R3Reference> = Vec::with_capacity(bootstrap_refs.len());
        for boot_ref in &bootstrap_refs {
            let origin = boot_ref.get_origin_for_diagnostics(meta_node, Some(node.name_node));
            bootstrap.push(to_r3_reference(
                origin,
                boot_ref,
                value_context,
                self.ref_emitter,
            )?);
        }

        for decl_ref in &declaration_refs {
            let origin = decl_ref.get_origin_for_diagnostics(meta_node, Some(node.name_node));
            let decl = to_r3_reference(origin, decl_ref, value_context, self.ref_emitter)?;
            if exported_nodes.contains(&decl_ref.node) {
                exported_declarations.push(decl.r#type.clone());
            }
            declarations.push(decl);
        }

        let mut imports: Vec<R3Reference> = Vec::with_capacity(import_refs.len());
        for imp_ref in &import_refs {
            let origin = imp_ref.get_origin_for_diagnostics(meta_node, Some(node.name_node));
            imports.push(to_r3_reference(
                origin,
                imp_ref,
                value_context,
                self.ref_emitter,
            )?);
        }

        let mut exports: Vec<R3Reference> = Vec::with_capacity(export_refs.len());
        for exp_ref in &export_refs {
            let origin = exp_ref.get_origin_for_diagnostics(meta_node, Some(node.name_node));
            exports.push(to_r3_reference(
                origin,
                exp_ref,
                value_context,
                self.ref_emitter,
            )?);
        }

        let imports_may_be_cyclic = !imports.is_empty()
            && get_source_file(node.node)
                .is_some_and(|sf| self.is_ng_module_in_import_cycle(sf, &import_refs));
        let is_forward_ref =
            |r: &R3Reference| is_expression_forward_reference(&r.value, node.name_node, value_context);
        let contains_forward_decls = bootstrap.iter().any(is_forward_ref)
            || declarations.iter().any(is_forward_ref)
            || imports.iter().any(is_forward_ref)
            || exports.iter().any(is_forward_ref)
            || imports_may_be_cyclic;

        let r#type = wrap_type_reference(node);

        let ng_module_metadata = if allow_unresolved {
            R3NgModuleMetadata::Local(R3NgModuleMetadataLocal {
                common: R3NgModuleMetadataCommon {
                    r#type: r#type.clone(),
                    selector_scope_mode: R3SelectorScopeMode::SideEffect,
                    schemas: Some(Vec::new()),
                    id: id.clone(),
                },
                bootstrap_expression: raw_bootstrap
                    .map(|n| Expression::WrappedNode(WrappedNodeExpr::new(n))),
                declarations_expression: raw_declarations
                    .map(|n| Expression::WrappedNode(WrappedNodeExpr::new(n))),
                imports_expression: raw_imports
                    .map(|n| Expression::WrappedNode(WrappedNodeExpr::new(n))),
                exports_expression: raw_exports
                    .map(|n| Expression::WrappedNode(WrappedNodeExpr::new(n))),
            })
        } else {
            R3NgModuleMetadata::Global(R3NgModuleMetadataGlobal {
                common: R3NgModuleMetadataCommon {
                    r#type: r#type.clone(),
                    selector_scope_mode: if self.options.include_selector_scope {
                        R3SelectorScopeMode::SideEffect
                    } else {
                        R3SelectorScopeMode::Omit
                    },
                    schemas: Some(Vec::new()),
                    id: id.clone(),
                },
                bootstrap,
                declarations,
                public_declaration_types: self
                    .options
                    .only_publish_public_typings
                    .then_some(exported_declarations),
                imports,
                include_import_types: !self.options.only_publish_public_typings,
                exports,
                contains_forward_decls,
            })
        };

        let raw_providers = ng_module.get("providers").copied();
        let wrapped_providers = raw_providers.and_then(|rp| {
            let is_empty_array = is_array_literal_expression(rp)
                && rp.as_array_literal_expression().elements().nodes().is_empty();
            if is_empty_array {
                None
            } else {
                let expr_node = if self.options.annotate_for_closure_compiler {
                    wrap_function_expressions_in_parens(rp, &NodeFactory::default())
                } else {
                    rp
                };
                Some(Expression::WrappedNode(WrappedNodeExpr::new(expr_node)))
            }
        });

        let mut top_level_imports: Vec<TopLevelImportedExpression> = Vec::new();
        if !allow_unresolved
            && let Some(raw_imps) = raw_imports
        {
            let unwrapped_imps = unwrap_expression(raw_imps);
            let mut top_level_expressions: Vec<P<Node>> = Vec::new();
            if is_array_literal_expression(unwrapped_imps) {
                for &elem in unwrapped_imps
                    .as_array_literal_expression()
                    .elements()
                    .nodes()
                {
                    if is_spread_element(elem) {
                        top_level_expressions.push(elem.expression().unwrap_or(elem));
                    } else {
                        top_level_expressions.push(elem);
                    }
                }
            } else {
                top_level_expressions.push(unwrapped_imps);
            }

            let mut absolute_index = 0usize;
            for import_expr_node in top_level_expressions {
                let resolved = self
                    .evaluator
                    .evaluate_with_resolver(import_expr_node, Some(&module_resolvers));
                if let Some(fatal) = mwp_resolver.take_fatal_error() {
                    return Err(fatal);
                }
                let single_list = ResolvedValue::Array(vec![resolved]);
                let resolved_list = self.resolve_type_list(
                    import_expr_node,
                    &single_list,
                    &name,
                    "imports",
                    absolute_index,
                    false,
                )?;
                absolute_index += resolved_list.references.len();
                top_level_imports.push(TopLevelImportedExpression {
                    expression: import_expr_node,
                    resolved_references: resolved_list.references,
                    has_module_with_providers: resolved_list.has_module_with_providers,
                });
            }
        }

        let mut injector_imports: Vec<Expression> = Vec::new();
        if allow_unresolved {
            for exp in [raw_imports, raw_exports].into_iter().flatten() {
                if is_array_literal_expression(exp) {
                    for &elem in exp.as_array_literal_expression().elements().nodes() {
                        injector_imports.push(Expression::WrappedNode(WrappedNodeExpr::new(elem)));
                    }
                } else {
                    injector_imports.push(Expression::WrappedNode(WrappedNodeExpr::new(exp)));
                }
            }
        }

        let injector_metadata = R3InjectorMetadata {
            name: name.clone(),
            r#type: r#type.clone(),
            providers: wrapped_providers,
            imports: injector_imports,
        };

        let ctor_deps = get_valid_constructor_dependencies(node, self.reflector, self.options.is_core)?;
        let factory_deps = match ctor_deps {
            Some(deps) => R3FactoryDeps::Valid(deps.into_iter().map(R3FactoryDepMeta::from).collect()),
            None => R3FactoryDeps::None,
        };
        let factory_metadata = R3FactoryMetadata::Constructor(R3ConstructorFactoryMetadata {
            name: name.clone(),
            r#type,
            type_argument_count: 0,
            deps: factory_deps,
            target: FactoryTarget::NgModule,
        });

        let remote_scopes_may_require_cycle_protection = declaration_refs
            .iter()
            .any(|r| r.synthetic)
            || import_refs.iter().any(|r| r.synthetic);

        let class_metadata = if self.options.include_class_metadata {
            extract_class_metadata(
                node,
                self.reflector,
                self.options.is_core,
                self.options.annotate_for_closure_compiler,
                std::clone::Clone::clone,
                |_| None,
            )?
        } else {
            None
        };

        let providers_requiring_factory = raw_providers
            .map(|rp| resolve_providers_requiring_factory(rp, self.reflector, self.evaluator));

        Ok(AnalysisOutput {
            diagnostics: (!diagnostics.is_empty()).then_some(diagnostics),
            is_standalone: false,
            analysis: Some(NgModuleAnalysis {
                id,
                schemas,
                r#mod: ng_module_metadata,
                inj: injector_metadata,
                fac: factory_metadata,
                declarations: declaration_refs,
                raw_declarations,
                imports: top_level_imports,
                raw_imports,
                import_refs,
                exports: export_refs,
                raw_exports,
                providers: raw_providers,
                providers_requiring_factory,
                class_metadata,
                factory_symbol_name: name,
                remote_scopes_may_require_cycle_protection,
                imports_may_be_cyclic,
                decorator: Some(decorator.node),
            }),
        })
    }

    /// Creates the [`NgModuleSymbol`] for incremental semantic dependency tracking.
    pub fn symbol(&self, node: &ClassDeclaration, analysis: &NgModuleAnalysis) -> NgModuleSymbol {
        NgModuleSymbol::new(node.clone(), analysis.providers.is_some())
    }

    /// Registers `NgModuleMeta` in [`MetadataRegistry`] (and [`LocalModuleScopeRegistry`]) and
    /// constructor dependencies in [`InjectableClassRegistry`].
    pub fn register(&self, node: &ClassDeclaration, analysis: &NgModuleAnalysis) {
        let meta = NgModuleMeta {
            kind: MetaKind::NgModule,
            r#ref: Reference::new(node.clone()),
            schemas: analysis.schemas.clone(),
            declarations: analysis.declarations.clone(),
            imports: analysis.import_refs.clone(),
            exports: analysis.exports.clone(),
            raw_declarations: analysis.raw_declarations,
            raw_imports: analysis.raw_imports,
            raw_exports: analysis.raw_exports,
            decorator: analysis.decorator,
            may_declare_providers: analysis.providers.is_some(),
            is_poisoned: false,
        };
        self.meta_registry.register_ng_module_metadata(meta);

        self.injectable_registry.register_injectable(
            node.clone(),
            InjectableMeta {
                ctor_deps: analysis.fac.base().deps.clone(),
            },
        );
    }

    /// Validates `NgModule` scope, declarations, exports, and providers, and computes
    /// [`NgModuleResolution::injector_imports`].
    pub fn resolve(
        &self,
        node: &ClassDeclaration,
        analysis: &NgModuleAnalysis,
    ) -> Result<ResolveResult<NgModuleResolution>, FatalDiagnosticError> {
        if self.options.compilation_mode == CompilationMode::Local {
            return Ok(ResolveResult::default());
        }

        let scope = self.scope_registry.get_scope_of_module(node);
        let mut diagnostics: Vec<NgDiagnostic> = Vec::new();

        if let Some(scope_diags) = self.scope_registry.get_diagnostics_of_module(node) {
            diagnostics.extend(scope_diags);
        }

        if let (Some(providers_req), Some(raw_providers)) =
            (&analysis.providers_requiring_factory, analysis.providers)
        {
            diagnostics.extend(get_provider_diagnostics(
                providers_req,
                raw_providers,
                self.injectable_registry,
            ));
        }

        let mut injector_imports: Vec<Expression> = Vec::new();
        let context = get_source_file(node.node)
            .expect("ClassDeclaration must belong to a SourceFile");

        for top_level_import in &analysis.imports {
            if top_level_import.has_module_with_providers {
                injector_imports.push(Expression::WrappedNode(WrappedNodeExpr::new(
                    top_level_import.expression,
                )));
                continue;
            }

            let mut refs_to_emit: Vec<Reference<ClassDeclaration>> = Vec::new();
            let module_symbol = self.semantic_dep_graph_updater.and_then(|updater| {
                let sym = updater.borrow_mut().get_symbol(node.clone());
                sym.downcast_ref::<NgModuleSymbol>().is_some().then_some(sym)
            });

            for ref_ in &top_level_import.resolved_references {
                let dir_meta = self.meta_reader.get_directive_metadata(ref_);
                if let Some(dir) = &dir_meta {
                    if !dir.is_component {
                        continue;
                    }

                    let may_export = self
                        .exported_provider_status_resolver
                        .may_export_providers_with_callback(&dir.r#ref, |import_ref| {
                            if let (Some(mod_sym_ref), Some(updater)) =
                                (&module_symbol, self.semantic_dep_graph_updater)
                                && let Some(ng_mod_sym) =
                                    mod_sym_ref.downcast_ref::<NgModuleSymbol>()
                            {
                                let imported_sym =
                                    updater.borrow_mut().get_symbol(import_ref.node.clone());
                                ng_mod_sym
                                    .add_transitive_import_from_standalone_component(imported_sym);
                            }
                        });
                    if !may_export {
                        continue;
                    }
                }

                if dir_meta.is_none() && self.meta_reader.get_pipe_metadata(ref_).is_some() {
                    continue;
                }

                refs_to_emit.push(ref_.clone());
            }

            if refs_to_emit.len() == top_level_import.resolved_references.len() {
                injector_imports.push(Expression::WrappedNode(WrappedNodeExpr::new(
                    top_level_import.expression,
                )));
            } else {
                for ref_ in &refs_to_emit {
                    let emitted = self
                        .ref_emitter
                        .emit(&ref_.to_erased(), context, ImportFlags::None);
                    let emitted =
                        assert_successful_reference_emit(emitted, top_level_import.expression, "class")?;
                    injector_imports.push(emitted.expression);
                }
            }
        }

        if let Some(scope_val) = &scope
            && !scope_val.compilation.is_poisoned
        {
            for export_ref in &analysis.exports {
                if is_ng_module(&export_ref.node, &scope_val.compilation) {
                    let emitted = self
                        .ref_emitter
                        .emit(&export_ref.to_erased(), context, ImportFlags::None);
                    let emitted = assert_successful_reference_emit(emitted, node.node, "NgModule")?;
                    injector_imports.push(emitted.expression);
                }
            }

            for decl in &analysis.declarations {
                if let Some(dir_meta) = self.meta_reader.get_directive_metadata(decl)
                    && dir_meta.selector.is_none()
                {
                    let ref_type = if dir_meta.is_component {
                        "Component"
                    } else {
                        "Directive"
                    };
                    return Err(FatalDiagnosticError::new(
                        ErrorCode::DirectiveMissingSelector,
                        decl.node.node,
                        format!(
                            "{ref_type} {} has no selector, please add it!",
                            decl.node.name
                        ),
                    ));
                }
            }
        }

        if !diagnostics.is_empty() {
            return Ok(ResolveResult {
                reexports: None,
                diagnostics: Some(diagnostics),
                data: None,
            });
        }

        let data = NgModuleResolution { injector_imports };
        let reexports = scope.and_then(|s| {
            if s.compilation.is_poisoned || s.exported.is_poisoned {
                None
            } else {
                s.reexports.clone()
            }
        });

        Ok(ResolveResult {
            reexports,
            diagnostics: None,
            data: Some(data),
        })
    }

    /// Compiles full Ivy definitions (`ɵfac`, `ɵmod`, `ɵinj`) + `ɵsetClassMetadata` + remote scoping.
    pub fn compile_full(
        &self,
        node: &ClassDeclaration,
        analysis: &NgModuleAnalysis,
        resolution: &NgModuleResolution,
    ) -> Result<Vec<CompileResult>, FatalDiagnosticError> {
        let factory_fn = compile_ng_factory_def_field(&analysis.fac);
        let mut inj_meta = analysis.inj.clone();
        inj_meta.imports.clone_from(&resolution.injector_imports);
        if analysis.imports_may_be_cyclic {
            inj_meta.imports = inj_meta
                .imports
                .into_iter()
                .map(wrap_in_forward_ref)
                .collect();
        }
        let ng_injector_def = compile_injector(&inj_meta);
        let mut ng_module_def = compile_ng_module(&analysis.r#mod);

        let metadata_expr = analysis.class_metadata.as_ref().map(compile_class_metadata);
        insert_metadata_statement(&mut ng_module_def.statements, metadata_expr);
        self.append_remote_scoping_statements(
            &mut ng_module_def.statements,
            node,
            &analysis.declarations,
            analysis.remote_scopes_may_require_cycle_protection,
        )?;

        Ok(assemble_ng_module_results(
            factory_fn,
            ng_injector_def,
            ng_module_def,
        ))
    }

    /// Compiles linker partial declarations (`ɵɵngDeclareFactory`, `ɵɵngDeclareNgModule`,
    /// `ɵɵngDeclareInjector`, and `ɵɵngDeclareClassMetadata`).
    pub fn compile_partial(
        &self,
        _node: &ClassDeclaration,
        analysis: &NgModuleAnalysis,
        resolution: &NgModuleResolution,
    ) -> Vec<CompileResult> {
        let factory_fn = compile_declare_factory(&analysis.fac);
        let mut inj_meta = analysis.inj.clone();
        inj_meta.imports.clone_from(&resolution.injector_imports);
        let injector_def = compile_declare_injector_from_metadata(&inj_meta);
        let mut ng_module_def = compile_declare_ng_module_from_metadata(&analysis.r#mod);

        let metadata_expr = analysis
            .class_metadata
            .as_ref()
            .map(compile_declare_class_metadata);
        insert_metadata_statement(&mut ng_module_def.statements, metadata_expr);

        assemble_ng_module_results(factory_fn, injector_def, ng_module_def)
    }

    /// Compiles local-mode Ivy definitions (`ɵfac`, `ɵmod`, `ɵinj`) without cross-file resolution.
    pub fn compile_local(
        &self,
        node: &ClassDeclaration,
        analysis: &NgModuleAnalysis,
    ) -> Result<Vec<CompileResult>, FatalDiagnosticError> {
        let factory_fn = compile_ng_factory_def_field(&analysis.fac);
        let ng_injector_def = compile_injector(&analysis.inj);
        let mut ng_module_def = compile_ng_module(&analysis.r#mod);

        let metadata_expr = analysis.class_metadata.as_ref().map(compile_class_metadata);
        insert_metadata_statement(&mut ng_module_def.statements, metadata_expr);
        self.append_remote_scoping_statements(
            &mut ng_module_def.statements,
            node,
            &analysis.declarations,
            analysis.remote_scopes_may_require_cycle_protection,
        )?;

        Ok(assemble_ng_module_results(
            factory_fn,
            ng_injector_def,
            ng_module_def,
        ))
    }

    fn append_remote_scoping_statements(
        &self,
        ng_module_statements: &mut Vec<Statement>,
        node: &ClassDeclaration,
        declarations: &[Reference<ClassDeclaration>],
        remote_scopes_may_require_cycle_protection: bool,
    ) -> Result<(), FatalDiagnosticError> {
        if self.options.compilation_mode == CompilationMode::Local {
            return Ok(());
        }

        let context = get_source_file(node.node)
            .expect("ClassDeclaration must belong to a SourceFile");

        for decl in declarations {
            let Some(remote_scope) = self.scope_registry.get_remote_scope(&decl.node) else {
                continue;
            };

            let mut directives = Vec::with_capacity(remote_scope.directives.len());
            for directive in &remote_scope.directives {
                let emitted = self
                    .ref_emitter
                    .emit(directive, context, ImportFlags::None);
                let emitted = assert_successful_reference_emit(emitted, node.node, "directive")?;
                directives.push(emitted.expression);
            }

            let mut pipes = Vec::with_capacity(remote_scope.pipes.len());
            for pipe in &remote_scope.pipes {
                let emitted = self.ref_emitter.emit(pipe, context, ImportFlags::None);
                let emitted = assert_successful_reference_emit(emitted, node.node, "pipe")?;
                pipes.push(emitted.expression);
            }

            let directive_array = Expression::LiteralArray(LiteralArrayExpr::new(
                directives.clone(),
                None,
                None,
            ));
            let pipes_array =
                Expression::LiteralArray(LiteralArrayExpr::new(pipes.clone(), None, None));

            let directive_expr =
                if remote_scopes_may_require_cycle_protection && !directives.is_empty() {
                    fn_expr_full(
                        Vec::new(),
                        vec![Statement::Return(ReturnStmt::new(
                            directive_array,
                            None,
                            Vec::new(),
                        ))],
                        Some(DYNAMIC_TYPE),
                        None,
                        None,
                    )
                } else {
                    directive_array
                };

            let pipes_expr = if remote_scopes_may_require_cycle_protection && !pipes.is_empty() {
                fn_expr_full(
                    Vec::new(),
                    vec![Statement::Return(ReturnStmt::new(
                        pipes_array,
                        None,
                        Vec::new(),
                    ))],
                    Some(DYNAMIC_TYPE),
                    None,
                    None,
                )
            } else {
                pipes_array
            };

            let component_emitted =
                self.ref_emitter
                    .emit(&decl.to_erased(), context, ImportFlags::None);
            let component_emitted =
                assert_successful_reference_emit(component_emitted, node.node, "component")?;
            let call_expr = import_expr(R3::set_component_scope()).call_fn(vec![
                component_emitted.expression,
                directive_expr,
                pipes_expr,
            ]);
            ng_module_statements.push(call_expr.to_stmt());
        }

        Ok(())
    }

    fn analyze_for_declaration_only(
        &self,
        node: &ClassDeclaration,
        name: &str,
        ng_module: &IndexMap<String, P<Node>>,
        decorator: &Decorator,
    ) -> Result<AnalysisOutput<NgModuleAnalysis>, FatalDiagnosticError> {
        let mut diagnostics: Vec<NgDiagnostic> = Vec::new();
        let raw_declarations = ng_module.get("declarations").copied();
        let raw_imports = ng_module.get("imports").copied();
        let raw_exports = ng_module.get("exports").copied();
        let raw_providers = ng_module.get("providers").copied();

        let mut id: Option<Expression> = None;
        if let Some(&id_expr) = ng_module.get("id")
            && !is_module_id_expression(id_expr)
        {
            id = Some(Expression::WrappedNode(WrappedNodeExpr::new(id_expr)));
        }

        let source_file = get_source_file(node.node)
            .expect("ClassDeclaration must belong to a SourceFile");
        let r#type = wrap_type_reference(node);

        let imports_expression = raw_imports.and_then(|expr| {
            transform_to_type_tuple_expression(
                expr,
                self.evaluator,
                self.ref_emitter,
                source_file,
                self.reflector,
                &mut diagnostics,
            )
        });
        let exports_expression = raw_exports.and_then(|expr| {
            transform_to_type_tuple_expression(
                expr,
                self.evaluator,
                self.ref_emitter,
                source_file,
                self.reflector,
                &mut diagnostics,
            )
        });

        let ng_module_metadata = R3NgModuleMetadata::Isolated(R3NgModuleMetadataIsolated {
            common: R3NgModuleMetadataCommon {
                r#type: r#type.clone(),
                selector_scope_mode: R3SelectorScopeMode::Omit,
                schemas: Some(Vec::new()),
                id: id.clone(),
            },
            imports_expression,
            exports_expression,
        });

        let wrapped_providers = raw_providers.and_then(|rp| {
            let is_empty = is_array_literal_expression(rp)
                && rp.as_array_literal_expression().elements().nodes().is_empty();
            if is_empty {
                None
            } else {
                let expr_node = if self.options.annotate_for_closure_compiler {
                    wrap_function_expressions_in_parens(rp, &NodeFactory::default())
                } else {
                    rp
                };
                Some(Expression::WrappedNode(WrappedNodeExpr::new(expr_node)))
            }
        });

        let injector_metadata = R3InjectorMetadata {
            name: name.to_owned(),
            r#type: r#type.clone(),
            providers: wrapped_providers,
            imports: Vec::new(),
        };

        let ctor_deps =
            get_valid_constructor_dependencies(node, self.reflector, self.options.is_core)?;
        let factory_deps = match ctor_deps {
            Some(deps) => R3FactoryDeps::Valid(deps.into_iter().map(R3FactoryDepMeta::from).collect()),
            None => R3FactoryDeps::None,
        };
        let factory_metadata = R3FactoryMetadata::Constructor(R3ConstructorFactoryMetadata {
            name: name.to_owned(),
            r#type,
            type_argument_count: 0,
            deps: factory_deps,
            target: FactoryTarget::NgModule,
        });

        Ok(AnalysisOutput {
            diagnostics: (!diagnostics.is_empty()).then_some(diagnostics),
            is_standalone: false,
            analysis: Some(NgModuleAnalysis {
                id,
                schemas: Vec::new(),
                r#mod: ng_module_metadata,
                inj: injector_metadata,
                fac: factory_metadata,
                declarations: Vec::new(),
                raw_declarations,
                imports: Vec::new(),
                raw_imports,
                import_refs: Vec::new(),
                exports: Vec::new(),
                raw_exports,
                providers: raw_providers,
                providers_requiring_factory: None,
                class_metadata: None,
                factory_symbol_name: name.to_owned(),
                remote_scopes_may_require_cycle_protection: false,
                imports_may_be_cyclic: false,
                decorator: Some(decorator.node),
            }),
        })
    }

    fn resolve_type_list(
        &self,
        expr: P<Node>,
        resolved_list: &ResolvedValue,
        class_name: &str,
        array_name: &str,
        mut absolute_index: usize,
        allow_unresolved_references: bool,
    ) -> Result<ResolvedTypeList, FatalDiagnosticError> {
        let mut has_module_with_providers = false;
        let mut ref_list: Vec<Reference<ClassDeclaration>> = Vec::new();
        let mut dynamic_values: Vec<DynamicValue> = Vec::new();

        let ResolvedValue::Array(items) = resolved_list else {
            if allow_unresolved_references {
                return Ok(ResolvedTypeList {
                    references: Vec::new(),
                    has_module_with_providers: false,
                    dynamic_values: Vec::new(),
                });
            }
            return Err(create_value_has_wrong_type_error(
                expr,
                resolved_list,
                format!("Expected array when reading the NgModule.{array_name} of {class_name}"),
            ));
        };

        for raw_entry in items {
            let mut unwrapped_mwp_ref: Option<Reference<ClassDeclaration>> = None;
            let mut mwp_map_entry: Option<&ResolvedValue> = None;

            if let ResolvedValue::Synthetic(sv) = raw_entry
                && let Some(mwp) = as_resolved_module_with_providers(sv)
            {
                unwrapped_mwp_ref = Some(mwp.ng_module.clone());
                has_module_with_providers = true;
            } else if let ResolvedValue::Map(map) = raw_entry
                && let Some(ng_mod) = map.get("ngModule")
            {
                mwp_map_entry = Some(ng_mod);
                has_module_with_providers = true;
            }

            if let Some(cls_ref) = unwrapped_mwp_ref {
                ref_list.push(cls_ref);
                absolute_index += 1;
                continue;
            }

            let entry = mwp_map_entry.unwrap_or(raw_entry);

            match entry {
                ResolvedValue::Array(_) => {
                    let rec = self.resolve_type_list(
                        expr,
                        entry,
                        class_name,
                        array_name,
                        absolute_index,
                        allow_unresolved_references,
                    )?;
                    absolute_index += rec.references.len();
                    has_module_with_providers |= rec.has_module_with_providers;
                    ref_list.extend(rec.references);
                    for d in rec.dynamic_values {
                        if !dynamic_values.contains(&d) {
                            dynamic_values.push(d);
                        }
                    }
                }
                ResolvedValue::Reference(raw_ref) => {
                    let Some(cls) = self.reflector.as_class_declaration(raw_ref.node) else {
                        let err_node = raw_ref.get_origin_for_diagnostics(expr, None);
                        return Err(create_value_has_wrong_type_error(
                            err_node,
                            entry,
                            format!(
                                "Value at position {absolute_index} in the NgModule.{array_name} of {class_name} is not a class"
                            ),
                        ));
                    };
                    ref_list.push(promote_to_class_reference(raw_ref, cls, false));
                    absolute_index += 1;
                }
                ResolvedValue::Dynamic(dyn_val) if allow_unresolved_references => {
                    if !dynamic_values.contains(dyn_val) {
                        dynamic_values.push((**dyn_val).clone());
                    }
                }
                _ => {
                    return Err(create_value_has_wrong_type_error(
                        expr,
                        entry,
                        format!(
                            "Value at position {absolute_index} in the NgModule.{array_name} of {class_name} is not a reference"
                        ),
                    ));
                }
            }
        }

        Ok(ResolvedTypeList {
            references: ref_list,
            has_module_with_providers,
            dynamic_values,
        })
    }
}

struct ResolvedTypeList {
    references: Vec<Reference<ClassDeclaration>>,
    has_module_with_providers: bool,
    dynamic_values: Vec<DynamicValue>,
}

fn insert_metadata_statement(ng_module_statements: &mut Vec<Statement>, metadata: Option<Expression>) {
    if let Some(meta) = metadata {
        ng_module_statements.insert(0, meta.to_stmt());
    }
}

fn assemble_ng_module_results(
    factory_fn: CompileResult,
    injector_def: R3CompiledExpression,
    ng_module_def: R3CompiledExpression,
) -> Vec<CompileResult> {
    vec![
        factory_fn,
        CompileResult::new(
            "ɵmod",
            Some(ng_module_def.expression),
            ng_module_def.statements,
            ng_module_def.r#type,
        ),
        CompileResult::new(
            "ɵinj",
            Some(injector_def.expression),
            injector_def.statements,
            injector_def.r#type,
        ),
    ]
}

fn is_ng_module(node: &ClassDeclaration, compilation: &ScopeData) -> bool {
    !compilation
        .dependencies
        .iter()
        .any(|dep| dep.ref_().node == *node)
}

fn is_module_id_expression(expr: P<Node>) -> bool {
    if !is_property_access_expression(expr) {
        return false;
    }
    let pa = expr.as_property_access_expression();
    is_identifier(pa.expression())
        && pa.expression().text() == "module"
        && is_identifier(pa.name())
        && pa.name().text() == "id"
}

fn make_standalone_bootstrap_diagnostic(
    ng_module_class: &ClassDeclaration,
    bootstrapped_class_ref: &Reference<ClassDeclaration>,
    raw_bootstrap_expr: Option<P<Node>>,
) -> NgDiagnostic {
    let component_class_name = &bootstrapped_class_ref.node.name;
    let message = format!(
        "The `{component_class_name}` class is a standalone component, which can \
         not be used in the `@NgModule.bootstrap` array. Use the `bootstrapApplication` \
         function for bootstrap instead."
    );
    let related = vec![make_related_information(
        ng_module_class.node,
        "The 'bootstrap' array is present on this NgModule.",
    )];

    make_diagnostic(
        ErrorCode::NgModuleBootstrapIsStandalone,
        get_diagnostic_node(bootstrapped_class_ref, raw_bootstrap_expr),
        message,
        Some(related),
    )
}

fn expression_to_entity_name(factory: &NodeFactory, expr: P<Node>) -> Option<P<Node>> {
    if is_identifier(expr) {
        return Some(expr);
    }
    if is_property_access_expression(expr) {
        let pa = expr.as_property_access_expression();
        if is_identifier(pa.name()) {
            let left = expression_to_entity_name(factory, pa.expression())?;
            return Some(factory.new_qualified_name(left, pa.name()));
        }
    }
    None
}

fn transform_to_type_tuple_element<H: ReflectionHost + ?Sized>(
    mut el: P<Node>,
    reflector: &H,
    diagnostics: &mut Vec<NgDiagnostic>,
) -> Expression {
    let factory = NodeFactory::default();
    let mut current = unwrap_expression(el);
    while let Some(unwrapped) = try_unwrap_forward_ref(current, reflector.as_reflection_host()) {
        current = unwrap_expression(unwrapped);
    }
    el = current;

    if is_call_expression(el) {
        let call = el.as_call_expression();
        if let Some(callee) = expression_to_entity_name(&factory, call.expression()) {
            let tq = factory.new_type_query_node(callee, None);
            let ret_type = factory.new_type_reference_node(
                factory.new_identifier("ReturnType"),
                Some(factory.new_node_list(vec![tq])),
            );
            return Expression::WrappedNode(WrappedNodeExpr::new(ret_type));
        }
    }

    if expression_to_entity_name(&factory, el).is_none() {
        diagnostics.push(make_diagnostic(
            ErrorCode::LocalCompilationUnsupportedExpression,
            el,
            "In experimental declaration-only emission mode, this expression is not supported in NgModule imports/exports as it cannot be referenced with 'typeof'. Use a direct reference or a supported call.",
            None,
        ));
        let never_node = factory.new_keyword_type_node(Kind::NeverKeyword);
        return Expression::WrappedNode(WrappedNodeExpr::new(never_node));
    }

    Expression::Typeof(TypeofExpr::new(Expression::WrappedNode(WrappedNodeExpr::new(
        el,
    ))))
}

fn resolved_to_type_tuple_element<H: ReflectionHost + ?Sized>(
    original_el: P<Node>,
    resolved: &ResolvedValue,
    ref_emitter: &ReferenceEmitter<'_>,
    source_file: P<SourceFile>,
    reflector: &H,
    diagnostics: &mut Vec<NgDiagnostic>,
) -> Expression {
    if let ResolvedValue::Reference(r) = resolved
        && let ReferenceEmitResult::Emitted(emitted) =
            ref_emitter.emit(r, source_file, ImportFlags::None)
    {
        return Expression::Typeof(TypeofExpr::new(emitted.expression));
    }

    if let ResolvedValue::Array(items) = resolved {
        let mut elements: Vec<Expression> = Vec::with_capacity(items.len());
        let mut all_valid = true;
        for item in items {
            if let ResolvedValue::Reference(r) = item
                && let ReferenceEmitResult::Emitted(emitted) =
                    ref_emitter.emit(r, source_file, ImportFlags::None)
            {
                elements.push(Expression::Typeof(TypeofExpr::new(emitted.expression)));
            } else {
                all_valid = false;
                break;
            }
        }
        if all_valid && !elements.is_empty() {
            return Expression::LiteralArray(LiteralArrayExpr::new(elements, None, None));
        }
    }

    transform_to_type_tuple_element(original_el, reflector, diagnostics)
}

fn transform_to_type_tuple_expression<H: ReflectionHost + ?Sized>(
    expr: P<Node>,
    evaluator: &PartialEvaluator<'_, H>,
    ref_emitter: &ReferenceEmitter<'_>,
    source_file: P<SourceFile>,
    reflector: &H,
    diagnostics: &mut Vec<NgDiagnostic>,
) -> Option<Expression> {
    if is_array_literal_expression(expr) {
        let elems = expr.as_array_literal_expression().elements().nodes();
        if elems.is_empty() {
            return None;
        }
        let mapped: Vec<Expression> = elems
            .iter()
            .map(|&el| {
                let resolved = evaluator.evaluate(el);
                resolved_to_type_tuple_element(
                    el,
                    &resolved,
                    ref_emitter,
                    source_file,
                    reflector,
                    diagnostics,
                )
            })
            .collect();
        return Some(Expression::LiteralArray(LiteralArrayExpr::new(
            mapped, None, None,
        )));
    }

    let resolved = evaluator.evaluate(expr);
    Some(resolved_to_type_tuple_element(
        expr,
        &resolved,
        ref_emitter,
        source_file,
        reflector,
        diagnostics,
    ))
}

// ============================================================================
// Shared annotation helpers (also used by `annotations::component`)
// ============================================================================

/// Trait helper allowing generic `H: ReflectionHost + ?Sized` to be passed as `&dyn ReflectionHost`.
pub(crate) trait AsReflectionHost {
    fn as_reflection_host(&self) -> &dyn ReflectionHost;
}

impl<H: ReflectionHost> AsReflectionHost for H {
    #[inline]
    fn as_reflection_host(&self) -> &dyn ReflectionHost {
        self
    }
}

impl AsReflectionHost for dyn ReflectionHost + '_ {
    #[inline]
    fn as_reflection_host(&self) -> &dyn ReflectionHost {
        self
    }
}

/// Constructor dependency resolution result (`deps` or parameter errors).
#[derive(Debug, Clone)]
pub enum ConstructorDeps {
    Valid(Vec<R3DependencyMetadata>),
    Invalid(Vec<ConstructorDepError>),
}

/// Error describing an unresolvable constructor parameter token.
#[derive(Debug, Clone)]
pub struct ConstructorDepError {
    pub index: usize,
    pub param: CtorParameter,
    pub reason: UnavailableValue,
}

/// Extracts constructor DI dependencies for `clazz`.
pub fn get_constructor_dependencies<H: ReflectionHost + ?Sized>(
    clazz: &ClassDeclaration,
    reflector: &H,
    is_core: bool,
) -> Result<Option<ConstructorDeps>, FatalDiagnosticError> {
    let ctor_params = if let Some(params) = reflector.get_constructor_parameters(clazz) {
        params
    } else if reflector.has_base_class(clazz) {
        return Ok(None);
    } else {
        Vec::new()
    };

    let mut deps: Vec<R3DependencyMetadata> = Vec::with_capacity(ctor_params.len());
    let mut errors: Vec<ConstructorDepError> = Vec::new();
    let factory = NodeFactory::default();

    for (idx, param) in ctor_params.into_iter().enumerate() {
        let mut token = value_reference_to_expression(&param.type_value_reference);
        let mut attribute_name_type: Option<Expression> = None;
        let mut optional = false;
        let mut self_ = false;
        let mut skip_self = false;
        let mut host = false;

        if let Some(decorators) = &param.decorators {
            for dec in decorators {
                let is_ng = is_core
                    || dec
                        .import
                        .as_ref()
                        .is_some_and(|imp| imp.from == CORE_MODULE);
                if !is_ng {
                    continue;
                }
                let name = match &dec.import {
                    Some(imp) if !is_core => imp.name.as_str(),
                    _ => dec.name.as_str(),
                };

                match name {
                    "Inject" => {
                        let Some(args) = dec.args.as_deref().filter(|a| a.len() == 1) else {
                            return Err(FatalDiagnosticError::new(
                                ErrorCode::DecoratorArityWrong,
                                dec.node,
                                "Unexpected number of arguments to @Inject().",
                            ));
                        };
                        token = Some(Expression::WrappedNode(WrappedNodeExpr::new(args[0])));
                    }
                    "Optional" => optional = true,
                    "SkipSelf" => skip_self = true,
                    "Self" => self_ = true,
                    "Host" => host = true,
                    "Attribute" => {
                        let Some(args) = dec.args.as_deref().filter(|a| a.len() == 1) else {
                            return Err(FatalDiagnosticError::new(
                                ErrorCode::DecoratorArityWrong,
                                dec.node,
                                "Unexpected number of arguments to @Attribute().",
                            ));
                        };
                        let attr_name = args[0];
                        token = Some(Expression::WrappedNode(WrappedNodeExpr::new(attr_name)));
                        attribute_name_type = if is_string_literal_like(attr_name) {
                            Some(Expression::Literal(LiteralExpr::new(
                                attr_name.text(),
                                None,
                                None,
                            )))
                        } else {
                            let unknown_kw = factory.new_keyword_type_node(Kind::UnknownKeyword);
                            Some(Expression::WrappedNode(WrappedNodeExpr::new(unknown_kw)))
                        };
                    }
                    other => {
                        return Err(FatalDiagnosticError::new(
                            ErrorCode::DecoratorUnexpected,
                            dec.node,
                            format!("Unexpected decorator {other} on parameter."),
                        ));
                    }
                }
            }
        }

        if let Some(tok) = token {
            deps.push(R3DependencyMetadata {
                token: Some(tok),
                attribute_name_type,
                host,
                optional,
                self_,
                skip_self,
            });
        } else {
            let reason = param
                .type_value_reference
                .unavailable_reason()
                .cloned()
                .unwrap_or(UnavailableValue::MissingType);
            errors.push(ConstructorDepError {
                index: idx,
                param,
                reason,
            });
        }
    }

    if errors.is_empty() {
        Ok(Some(ConstructorDeps::Valid(deps)))
    } else {
        Ok(Some(ConstructorDeps::Invalid(errors)))
    }
}

/// Converts [`ConstructorDeps`] into [`R3DirectiveDeps`], mapping parameter errors to
/// [`R3DirectiveDeps::Invalid`].
pub fn unwrap_constructor_dependencies(deps: Option<ConstructorDeps>) -> R3DirectiveDeps {
    match deps {
        None => R3DirectiveDeps::None,
        Some(ConstructorDeps::Valid(list)) => R3DirectiveDeps::Valid(list),
        Some(ConstructorDeps::Invalid(_)) => R3DirectiveDeps::Invalid,
    }
}

/// Validates [`ConstructorDeps`], raising [`ErrorCode::ParamMissingToken`] on the first invalid
/// parameter.
pub fn validate_constructor_dependencies(
    clazz: &ClassDeclaration,
    deps: Option<ConstructorDeps>,
) -> Result<Option<Vec<R3DependencyMetadata>>, FatalDiagnosticError> {
    match deps {
        None => Ok(None),
        Some(ConstructorDeps::Valid(list)) => Ok(Some(list)),
        Some(ConstructorDeps::Invalid(errors)) => {
            Err(create_unsuitable_injection_token_error(clazz, &errors[0]))
        }
    }
}

/// Extracts and validates constructor dependencies for `clazz`.
pub fn get_valid_constructor_dependencies<H: ReflectionHost + ?Sized>(
    clazz: &ClassDeclaration,
    reflector: &H,
    is_core: bool,
) -> Result<Option<Vec<R3DependencyMetadata>>, FatalDiagnosticError> {
    let raw = get_constructor_dependencies(clazz, reflector, is_core)?;
    validate_constructor_dependencies(clazz, raw)
}

fn create_unsuitable_injection_token_error(
    clazz: &ClassDeclaration,
    error: &ConstructorDepError,
) -> FatalDiagnosticError {
    let param_label = error
        .param
        .name
        .clone()
        .unwrap_or_else(|| error.index.to_string());
    let mut hints: Vec<NgRelatedInformation> = Vec::new();

    let chain_message = match &error.reason {
        UnavailableValue::UnsupportedTypeNode { type_node } => {
            hints.push(make_related_information(
                *type_node,
                "This type is not supported as injection token.",
            ));
            "Consider using the @Inject decorator to specify an injection token."
        }
        UnavailableValue::NoValueDeclaration { type_node, decl } => {
            hints.push(make_related_information(
                *type_node,
                "This type does not have a value, so it cannot be used as injection token.",
            ));
            if let Some(d) = decl {
                hints.push(make_related_information(*d, "The type is declared here."));
            }
            "Consider using the @Inject decorator to specify an injection token."
        }
        UnavailableValue::TypeOnlyImport { type_node, node } => {
            hints.push(make_related_information(
                *type_node,
                "This type is imported using a type-only import, which prevents it from being usable as an injection token.",
            ));
            hints.push(make_related_information(
                *node,
                "The type-only import occurs here.",
            ));
            "Consider changing the type-only import to a regular import, or use the @Inject decorator to specify an injection token."
        }
        UnavailableValue::NamespaceImport {
            type_node,
            import_clause,
        } => {
            hints.push(make_related_information(
                *type_node,
                "This type corresponds with a namespace, which cannot be used as injection token.",
            ));
            hints.push(make_related_information(
                *import_clause,
                "The namespace import occurs here.",
            ));
            "Consider using the @Inject decorator to specify an injection token."
        }
        UnavailableValue::UnknownReference { type_node } => {
            hints.push(make_related_information(
                *type_node,
                "This type could not be resolved.",
            ));
            "The type should reference a known declaration."
        }
        UnavailableValue::ValueNotExported { type_node, decl } => {
            hints.push(make_related_information(
                *type_node,
                "This type is not exported from its defining module.",
            ));
            if let Some(d) = decl {
                hints.push(make_related_information(*d, "The type is declared here."));
            }
            "Consider exporting the type or using the @Inject decorator."
        }
        UnavailableValue::MissingType => {
            "Consider adding a type to the parameter or use the @Inject decorator to specify an injection token."
        }
    };

    let chain = add_diagnostic_chain(
        format!(
            "No suitable injection token for parameter '{param_label}' of class '{}'.",
            clazz.name
        ),
        vec![make_diagnostic_chain(chain_message, None)],
    );

    FatalDiagnosticError::with_related_information(
        ErrorCode::ParamMissingToken,
        error.param.name_node,
        chain,
        hints,
    )
}

/// Resolves classes inside `raw_providers` that have non-empty constructors and therefore require
/// an `@Injectable()` / Angular factory definition at runtime.
pub fn resolve_providers_requiring_factory<H: ReflectionHost + ?Sized>(
    raw_providers: P<Node>,
    reflector: &H,
    evaluator: &PartialEvaluator<'_, H>,
) -> Vec<Reference<ClassDeclaration>> {
    crate::annotations::common::resolve_providers_requiring_factory(
        raw_providers,
        reflector.as_reflection_host(),
        evaluator,
    )
}

/// Extracts [`R3ClassMetadata`] for `clazz` (`ɵsetClassMetadata` / `ɵɵngDeclareClassMetadata`).
pub fn extract_class_metadata<H, DT, UM>(
    clazz: &ClassDeclaration,
    reflection: &H,
    is_core: bool,
    annotate_for_closure_compiler: bool,
    mut angular_decorator_transform: DT,
    mut undecorated_metadata_extractor: UM,
) -> Result<Option<R3ClassMetadata>, FatalDiagnosticError>
where
    H: ReflectionHost + ?Sized,
    DT: FnMut(&Decorator) -> Decorator,
    UM: FnMut(&ClassMember) -> Option<LiteralArrayExpr>,
{
    let Some(class_decorators) = reflection.get_decorators_of_declaration(clazz.node) else {
        return Ok(None);
    };

    let factory = NodeFactory::default();
    let self_names = IndexSet::from([clazz.name.clone()]);
    let ng_class_decorators: Vec<P<Node>> = class_decorators
        .iter()
        .filter(|dec| is_any_angular_decorator(dec, is_core))
        .map(|dec| {
            let transformed = angular_decorator_transform(dec);
            let meta_obj =
                decorator_to_metadata(&factory, &transformed, annotate_for_closure_compiler);
            remove_identifier_references(meta_obj, &self_names)
        })
        .collect();

    if ng_class_decorators.is_empty() {
        return Ok(None);
    }

    let meta_decorators_node =
        factory.new_array_literal_expression(factory.new_node_list(ng_class_decorators), false);
    meta_decorators_node.set_loc(TextRange::synthetic());
    let meta_decorators = Expression::WrappedNode(WrappedNodeExpr::new(meta_decorators_node));

    let ctor_parameters = reflection.get_constructor_parameters(clazz).map(|params| {
        R3CtorParameters::Params(
            params
                .iter()
                .map(|p| ctor_parameter_to_metadata(&factory, p, is_core))
                .collect(),
        )
    });

    let class_members: Vec<ClassMember> = reflection
        .get_members_of_class(clazz)
        .into_iter()
        .filter(|m| !m.is_static && m.access_level != ClassMemberAccessLevel::EcmaScriptPrivate)
        .collect();

    let mut decorated_members: Vec<(String, Expression, bool)> = Vec::new();
    let mut seen_names: IndexSet<String> = IndexSet::new();
    let mut duplicate_members: Vec<ClassMember> = Vec::new();

    for member in class_members {
        let should_quote = member.name_node.is_some_and(is_string_literal_like);
        if let Some(decs) = member.decorators.as_deref().filter(|d| !d.is_empty()) {
            let ng_decs: Vec<Expression> = decs
                .iter()
                .filter(|d| is_any_angular_decorator(d, is_core))
                .map(|d| {
                    Expression::WrappedNode(WrappedNodeExpr::new(decorator_to_metadata(
                        &factory, d, false,
                    )))
                })
                .collect();
            decorated_members.push((
                member.name.clone(),
                Expression::LiteralArray(LiteralArrayExpr::new(ng_decs, None, None)),
                should_quote,
            ));
            if !seen_names.insert(member.name.clone()) {
                duplicate_members.push(member);
            }
        } else if let Some(undecorated) = undecorated_metadata_extractor(&member) {
            decorated_members.push((
                member.name.clone(),
                Expression::LiteralArray(undecorated),
                should_quote,
            ));
        }
    }

    if !duplicate_members.is_empty() {
        let dup_list = duplicate_members
            .iter()
            .map(|m| m.name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        return Err(FatalDiagnosticError::new(
            ErrorCode::DuplicateDecoratedProperties,
            duplicate_members[0].name_node.unwrap_or(clazz.node),
            format!(
                "Duplicate decorated properties found on class '{}': {dup_list}",
                clazz.name
            ),
        ));
    }

    let prop_decorators =
        (!decorated_members.is_empty()).then(|| o::literal_map(decorated_members));

    Ok(Some(R3ClassMetadata {
        r#type: Expression::WrappedNode(WrappedNodeExpr::new(clazz.name_node)),
        decorators: meta_decorators,
        ctor_parameters,
        prop_decorators,
    }))
}

fn is_any_angular_decorator(decorator: &Decorator, is_core: bool) -> bool {
    is_core
        || decorator
            .import
            .as_ref()
            .is_some_and(|imp| imp.from == CORE_MODULE)
}

fn ctor_parameter_to_metadata(
    factory: &NodeFactory,
    param: &CtorParameter,
    is_core: bool,
) -> R3ClassMetadataCtorParameter {
    let mut r#type: Option<Expression> = None;
    let mut suppress_type_errors = false;

    match &param.type_value_reference {
        TypeValueReference::Unresolved { .. } => {}
        TypeValueReference::Local {
            value_unverified, ..
        }
        | TypeValueReference::Imported {
            value_unverified, ..
        } => {
            r#type = value_reference_to_expression(&param.type_value_reference);
            suppress_type_errors = *value_unverified;
        }
    }

    let decorators = param.decorators.as_ref().map(|decs| {
        let ng_decs: Vec<P<Node>> = decs
            .iter()
            .filter(|d| is_any_angular_decorator(d, is_core))
            .map(|d| decorator_to_metadata(factory, d, false))
            .collect();
        let arr = factory.new_array_literal_expression(factory.new_node_list(ng_decs), false);
        arr.set_loc(TextRange::synthetic());
        Expression::WrappedNode(WrappedNodeExpr::new(arr))
    });

    R3ClassMetadataCtorParameter {
        r#type,
        decorators,
        suppress_type_errors,
    }
}

fn decorator_to_metadata(
    factory: &NodeFactory,
    decorator: &Decorator,
    wrap_functions_in_parens: bool,
) -> P<Node> {
    let type_prop_name = factory.new_identifier("type");
    type_prop_name.set_loc(TextRange::synthetic());
    let mut properties = vec![factory.new_property_assignment(
        None,
        type_prop_name,
        None,
        None,
        decorator.identifier,
    )];

    if let Some(args) = decorator.args.as_deref().filter(|a| !a.is_empty()) {
        let mapped_args: Vec<P<Node>> = args
            .iter()
            .map(|&arg| {
                if wrap_functions_in_parens {
                    wrap_function_expressions_in_parens(arg, factory)
                } else {
                    arg
                }
            })
            .collect();
        let args_arr =
            factory.new_array_literal_expression(factory.new_node_list(mapped_args), false);
        args_arr.set_loc(TextRange::synthetic());
        let args_prop_name = factory.new_identifier("args");
        args_prop_name.set_loc(TextRange::synthetic());
        properties.push(factory.new_property_assignment(
            None,
            args_prop_name,
            None,
            None,
            args_arr,
        ));
    }

    let obj = factory.new_object_literal_expression(factory.new_node_list(properties), true);
    obj.set_loc(TextRange::synthetic());
    obj
}

fn node_contains_any_identifier(node: P<Node>, names: &IndexSet<String>) -> bool {
    if is_identifier(node) {
        return names.contains(node.text());
    }
    if matches!(
        node.kind(),
        Kind::StringLiteral
            | Kind::NumericLiteral
            | Kind::BigIntLiteral
            | Kind::NoSubstitutionTemplateLiteral
            | Kind::RegularExpressionLiteral
            | Kind::TrueKeyword
            | Kind::FalseKeyword
            | Kind::NullKeyword
    ) {
        return false;
    }
    if let (Some(pos), Some(end)) = (node.pos().source_offset(), node.end().source_offset())
        && let Some(sf) = get_source_file(node)
        && let Some(slice) = sf.text().get(pos as usize..end as usize)
    {
        if !names.iter().any(|n| slice.contains(n.as_str())) {
            return false;
        }
    }
    let mut found = false;
    node.for_each_child(&mut |child| {
        if node_contains_any_identifier(child, names) {
            found = true;
            return true;
        }
        false
    });
    found
}

/// Recursively clones any `Identifier` descendant whose text is in `names` as a fresh synthetic
/// `Identifier` node, stripping original AST symbol bindings so TypeScript's emitter / import
/// elision does not retain stale references.
pub fn remove_identifier_references(node: P<Node>, names: &IndexSet<String>) -> P<Node> {
    if names.is_empty() || !node_contains_any_identifier(node, names) {
        return node;
    }
    let factory = NodeFactory::default();
    if is_identifier(node) && names.contains(node.text()) {
        let synth = factory.new_identifier(factory.alloc_text(node.text()));
        synth.set_loc(TextRange::synthetic());
        return synth;
    }

    let names_cloned = names.clone();
    let f_clone = factory.clone();
    let mut visitor = new_node_visitor(
        Some(std::rc::Rc::new(move |v: &mut NodeVisitor, curr: P<Node>| {
            if is_identifier(curr) && names_cloned.contains(curr.text()) {
                let synth = f_clone.new_identifier(f_clone.alloc_text(curr.text()));
                synth.set_loc(TextRange::synthetic());
                Some(synth)
            } else {
                v.visit_each_child(Some(curr))
            }
        })),
        Some(factory),
        NodeVisitorHooks::default(),
    );
    visitor.visit_each_child(Some(node)).unwrap_or(node)
}

/// Collates `ɵfac`, the primary definition (`ɵcmp` / `ɵdir`), `ɵsetClassMetadata`,
/// `ɵsetClassDebugInfo`, HMR initializer, and any `ngAcceptInputType_*` fields into [`CompileResult`]s.
#[allow(clippy::too_many_arguments)]
pub fn compile_results(
    fac: CompileResult,
    def: R3CompiledExpression,
    metadata_stmt: Option<Statement>,
    prop_name: &str,
    additional_fields: Option<Vec<CompileResult>>,
    deferrable_imports: Option<IndexSet<P<Node>>>,
    debug_info: Option<Statement>,
    hmr_initializer: Option<Statement>,
) -> Vec<CompileResult> {
    crate::annotations::common::compile_results(
        fac,
        def,
        metadata_stmt,
        prop_name,
        additional_fields,
        deferrable_imports.map(|set| set.into_iter().collect()),
        debug_info,
        hmr_initializer,
    )
}

impl<H: ReflectionHost + ?Sized> DecoratorHandler for NgModuleDecoratorHandler<'_, H> {
    type Metadata = Decorator;
    type Analysis = NgModuleAnalysis;
    type Resolution = NgModuleResolution;

    fn name(&self) -> &str {
        Self::NAME
    }

    fn precedence(&self) -> HandlerPrecedence {
        Self::PRECEDENCE
    }

    fn detect(
        &self,
        node: &ClassDeclaration,
        decorators: Option<&[Decorator]>,
    ) -> Option<DetectResult<Self::Metadata>> {
        NgModuleDecoratorHandler::detect(self, node, decorators)
    }

    fn analyze(
        &self,
        node: &ClassDeclaration,
        metadata: &Self::Metadata,
    ) -> Result<AnalysisOutput<Self::Analysis>, FatalDiagnosticError> {
        NgModuleDecoratorHandler::analyze(self, node, metadata)
    }

    fn symbol(
        &self,
        node: &ClassDeclaration,
        analysis: &Self::Analysis,
    ) -> Option<SemanticSymbolRef> {
        Some(SemanticSymbolRef::new(NgModuleDecoratorHandler::symbol(
            self, node, analysis,
        )))
    }

    fn register(&self, node: &ClassDeclaration, analysis: &Self::Analysis) {
        NgModuleDecoratorHandler::register(self, node, analysis);
    }

    fn resolve(
        &self,
        node: &ClassDeclaration,
        analysis: &Self::Analysis,
        _symbol: Option<&SemanticSymbolRef>,
    ) -> Result<ResolveResult<Self::Resolution>, FatalDiagnosticError> {
        NgModuleDecoratorHandler::resolve(self, node, analysis)
    }

    fn compile_full(
        &self,
        node: &ClassDeclaration,
        analysis: &Self::Analysis,
        resolution: Option<&Self::Resolution>,
        _constant_pool: &mut ngrs_compiler::ConstantPool,
    ) -> Vec<CompileResult> {
        let default_res = NgModuleResolution {
            injector_imports: Vec::new(),
        };
        match NgModuleDecoratorHandler::compile_full(
            self,
            node,
            analysis,
            resolution.unwrap_or(&default_res),
        ) {
            Ok(results) => results,
            Err(fatal) => vec![CompileResult::new(
                "ɵmod",
                None,
                Vec::new(),
                DYNAMIC_TYPE,
            )
            .with_diagnostics(vec![fatal.to_diagnostic()])],
        }
    }

    fn compile_partial(
        &self,
        node: &ClassDeclaration,
        analysis: &Self::Analysis,
        resolution: Option<&Self::Resolution>,
    ) -> Option<Vec<CompileResult>> {
        let default_res = NgModuleResolution {
            injector_imports: Vec::new(),
        };
        Some(NgModuleDecoratorHandler::compile_partial(
            self,
            node,
            analysis,
            resolution.unwrap_or(&default_res),
        ))
    }

    fn compile_local(
        &self,
        node: &ClassDeclaration,
        analysis: &Self::Analysis,
        _resolution: Option<&Self::Resolution>,
        _constant_pool: &mut ngrs_compiler::ConstantPool,
    ) -> Vec<CompileResult> {
        match NgModuleDecoratorHandler::compile_local(self, node, analysis) {
            Ok(results) => results,
            Err(fatal) => vec![CompileResult::new(
                "ɵmod",
                None,
                Vec::new(),
                DYNAMIC_TYPE,
            )
            .with_diagnostics(vec![fatal.to_diagnostic()])],
        }
    }
}
