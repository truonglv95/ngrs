//! `@Component` decorator handler (`ComponentDecoratorHandler`).
//!
//! Orchestrates `@Component` detection, resource preanalysis, directive + template/style analysis,
//! metadata/resource/injectable registration, standalone & `NgModule` compilation scope resolution,
//! `R3TargetBinder` template binding, `@defer` block dependency tracking, `CycleAnalyzer` import
//! cycle handling (with remote scoping fallback), full/partial/local Ivy compilation (`ɵcmp`,
//! `ɵfac`, `ɵsetClassMetadata`, `ɵsetClassDebugInfo`), and HMR update declaration emission.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/annotations/component/src/handler.ts`.

use std::cell::RefCell;
use std::collections::HashMap;

use indexmap::{IndexMap, IndexSet};
use ngrs_compiler::constant_pool::ConstantPool;
use ngrs_compiler::core::{SchemaMetadata, ViewEncapsulation};
use ngrs_compiler::directive_matching::{CssSelector, SelectorMatcher};
use ngrs_compiler::output::output_ast::{
    self as o, Expression, ExternalExpr, ExternalReference, WrappedNodeExpr,
};
use ngrs_compiler::render3::partial::{
    DeclareComponentTemplateInfo, compile_component_declare_class_metadata,
    compile_declare_component_from_metadata,
};
use ngrs_compiler::render3::r3_ast::DeferredBlock;
use ngrs_compiler::render3::r3_class_debug_info_compiler::compile_class_debug_info;
use ngrs_compiler::render3::r3_class_metadata_compiler::compile_component_class_metadata;
use ngrs_compiler::render3::r3_factory::FactoryTarget;
use ngrs_compiler::render3::r3_hmr_compiler::{R3HmrDefinition, compile_hmr_initializer};
use ngrs_compiler::render3::r3_hmr_dependencies::HmrFactoryOutput;
use ngrs_compiler::render3::view::api::{
    DeclarationListEmitMode, DeferBlockDepsEmitMode, R3ChangeDetectionMetadata,
    R3ComponentDeferMetadata, R3ComponentMetadata, R3DeferPerBlockDependency,
    R3DeferPerComponentDependency, R3DeferResolverFunctionMetadata, R3DirectiveDependencyMetadata,
    R3ForeignComponentMetadata, R3NgModuleDependencyMetadata, R3PipeDependencyMetadata,
    R3TemplateDependencyKind, R3TemplateDependencyMetadata,
};
use ngrs_compiler::render3::view::compiler::{
    compile_component_from_metadata, compile_defer_resolver_function,
};
use ngrs_compiler::render3::view::t2_api::{
    BoundTarget, MatchSource, Target, TargetBinder,
};
use ngrs_compiler::render3::view::t2_binder::R3TargetBinder;
use ngrs_compiler::render3::view::template::make_binding_parser;
use ngrs_compiler::schema::{DomElementSchemaRegistry, ElementSchemaRegistry};
use tsrs_ast::{
    Node, SourceFile, is_array_literal_expression, is_identifier, is_object_literal_expression,
    is_property_assignment, is_string_literal,
};
use tsrs_core::P;
use tsrs_core::tspath::get_canonical_file_name;

use super::super::directive::shared::{
    DirectiveMetadataResult, ExtractDirectiveConfig, extract_directive_metadata,
    get_directive_undecorated_metadata_extractor,
};
use super::super::ng_module::handler::{
    AnalysisOutput, AsReflectionHost, CompilationMode, CompileResult, DecoratorHandler,
    DetectResult, HandlerPrecedence, InjectableClassRegistry, InjectableMeta,
    JitDeclarationRegistry, ReferencesRegistry, ResolveResult, compile_declare_factory,
    compile_ng_factory_def_field, compile_results, extract_class_metadata, extract_schemas,
    find_angular_decorator, get_provider_diagnostics, is_expression_forward_reference,
    remove_identifier_references, resolve_providers_requiring_factory,
    wrap_function_expressions_in_parens,
};
use super::super::ng_module::module_with_providers::create_module_with_providers_resolver;
use super::animations::analyze_template_for_animations;
use super::diagnostics::{check_custom_element_selector_for_errors, make_cyclic_import_info};
use super::foreign_component::analyze_foreign_component_features;
use super::metadata::{
    ComponentAnalysisData, ComponentResolutionData, DeferredComponentDependency,
};
use super::resources::{
    ComponentResourceLoader, ExtractTemplateOptions, ParsedTemplateWithSource, SourceMapping,
    extract_component_resources, extract_component_style_urls, extract_template,
    parse_directive_styles, preload_and_parse_template, safe_abs_path,
    transform_decorator_resources,
};
use super::symbol::{
    ComponentSymbol, SemanticReference, SemanticSymbol, extract_semantic_type_parameters,
};
use super::util::{
    collect_legacy_animation_names, compile_input_transform_fields,
    extract_class_debug_info, extract_foreign_imports_from_ast,
    extract_host_binding_resources, get_directive_diagnostics, legacy_animation_trigger_resolver,
    num_to_change_detection_strategy, num_to_view_encapsulation,
    resolve_encapsulation_enum_value_locally, resolve_enum_value, resolve_imported_file,
    to_factory_metadata, validate_and_flatten_component_imports, validate_host_directives,
};
use crate::cycles::{Cycle, CycleAnalyzer, CycleHandlingStrategy};
use crate::diagnostics::{
    ErrorCode, FatalDiagnosticError, NgDiagnostic, make_diagnostic, make_related_information,
};
use crate::file_system::{is_file_system_configured, posix_relative, relative};
use crate::hmr::{
    HmrUpdateDeclaration, extract_dependencies::unwrap_ts_node_from_wrapped, extract_hmr_metadata,
    get_hmr_update_declaration,
};
use crate::imports::{
    DeferredSymbolTracker, ImportFlags, ImportedFile, ImportedSymbolsTracker,
    LocalCompilationExtraImportsTracker, ModuleResolver, Reference, ReferenceEmitter,
    assert_successful_reference_emit,
};
use crate::incremental::semantic_graph::symbols::{NgModuleSymbol, OpaqueSymbol};
use crate::incremental::semantic_graph::{SemanticDepGraphUpdater, SemanticSymbolRef};
use crate::metadata::{
    BaseClass, DirectiveMeta, MetaKind, MetadataReader, MetadataRegistry, NgModuleMeta, PipeMeta,
    ResourceRegistry, create_foreign_component_matcher, create_t2_foreign_component_matcher,
    extract_directive_type_check_meta, read_base_class,
};
use crate::partial_evaluator::{
    DependencyTracker, PartialEvaluator, combine_resolvers, create_forward_ref_resolver,
    try_unwrap_forward_ref, unwrap_expression,
};
use crate::perf::{NOOP_PERF_RECORDER, PerfEvent, PerfRecorder};
use crate::reflection::{
    ClassDeclaration, DeclarationNode, Decorator, ReflectionHost, reflect_object_literal,
};
use crate::resource::{ComponentResourceType, ResourceLoaderContext};
use crate::scope::{
    ComponentScope, ComponentScopeReader, LocalModuleScopeRegistry,
    NotStandaloneKind, StandaloneScopeDependency, TypeCheckScopeLookup, get_diagnostic_node,
    make_not_standalone_diagnostic, make_unknown_component_deferred_import_diagnostic,
    make_unknown_component_import_diagnostic,
};
use crate::util::path::get_project_relative_path;
use crate::util::typescript::{get_source_file, is_dts_path, is_from_dts_file};

/// Configuration options for [`ComponentDecoratorHandler`].
#[derive(Debug, Clone)]
pub struct ComponentHandlerOptions {
    pub is_core: bool,
    pub strict_ctor_deps: bool,
    pub root_dirs: Vec<String>,
    /// Extended root directories (including symlink `realpath`s and `workspace_root`) used to
    /// compute clean project-relative HMR IDs and `ɵsetClassDebugInfo` paths across monorepo
    /// libraries (`libs/*`), sub-tsconfigs (`.storybook`), and symlinked source directories.
    pub hmr_root_dirs: Vec<String>,
    pub use_case_sensitive_file_names: bool,
    pub default_preserve_whitespaces: bool,
    pub i18n_use_external_ids: bool,
    pub enable_i18n_legacy_message_id_format: bool,
    pub use_poisoned_data: bool,
    pub i18n_normalize_line_endings_in_icus: bool,
    pub cycle_handling_strategy: CycleHandlingStrategy,
    pub annotate_for_closure_compiler: bool,
    pub include_class_metadata: bool,
    pub compilation_mode: CompilationMode,
    pub forbid_orphan_rendering: bool,
    pub enable_block_syntax: bool,
    pub enable_let_syntax: bool,
    pub external_runtime_styles: bool,
    pub i18n_preserve_significant_whitespace: bool,
    pub strict_standalone: bool,
    pub enable_hmr: bool,
    pub implicit_standalone_value: bool,
    pub type_check_host_bindings: bool,
    pub emit_declaration_only: bool,
    pub legacy_optional_chaining: bool,
    pub enable_css_var_namespacing: bool,
    pub enable_dom_only: bool,
    pub enable_template_source_locations: bool,
}

impl Default for ComponentHandlerOptions {
    fn default() -> Self {
        Self {
            is_core: false,
            strict_ctor_deps: false,
            root_dirs: vec!["/".to_owned()],
            hmr_root_dirs: Vec::new(),
            use_case_sensitive_file_names: true,
            default_preserve_whitespaces: false,
            i18n_use_external_ids: true,
            enable_i18n_legacy_message_id_format: true,
            use_poisoned_data: false,
            i18n_normalize_line_endings_in_icus: false,
            cycle_handling_strategy: CycleHandlingStrategy::UseRemoteScoping,
            annotate_for_closure_compiler: false,
            include_class_metadata: true,
            compilation_mode: CompilationMode::Full,
            forbid_orphan_rendering: false,
            enable_block_syntax: true,
            enable_let_syntax: true,
            external_runtime_styles: false,
            i18n_preserve_significant_whitespace: true,
            strict_standalone: false,
            enable_hmr: false,
            implicit_standalone_value: true,
            type_check_host_bindings: true,
            emit_declaration_only: false,
            legacy_optional_chaining: false,
            enable_css_var_namespacing: false,
            enable_dom_only: true,
            enable_template_source_locations: false,
        }
    }
}

impl ComponentHandlerOptions {
    #[inline]
    fn effective_hmr_root_dirs(&self) -> &[String] {
        if self.hmr_root_dirs.is_empty() {
            &self.root_dirs
        } else {
            &self.hmr_root_dirs
        }
    }

    fn extract_template_options(&self) -> ExtractTemplateOptions {
        ExtractTemplateOptions {
            use_poisoned_data: self.use_poisoned_data,
            enable_i18n_legacy_message_id_format: self.enable_i18n_legacy_message_id_format,
            i18n_normalize_line_endings_in_icus: self.i18n_normalize_line_endings_in_icus,
            enable_block_syntax: self.enable_block_syntax,
            enable_let_syntax: self.enable_let_syntax,
            preserve_significant_whitespace: Some(self.i18n_preserve_significant_whitespace),
            enable_css_var_namespacing: self.enable_css_var_namespacing,
        }
    }
}

#[derive(Debug, Clone)]
enum AnyScopeDep {
    Directive(std::sync::Arc<DirectiveMeta>),
    Pipe(std::sync::Arc<PipeMeta>),
    NgModule(std::sync::Arc<NgModuleMeta>),
}

impl AnyScopeDep {
    fn kind(&self) -> MetaKind {
        match self {
            Self::Directive(_) => MetaKind::Directive,
            Self::Pipe(_) => MetaKind::Pipe,
            Self::NgModule(_) => MetaKind::NgModule,
        }
    }

    fn ref_(&self) -> &Reference<ClassDeclaration> {
        match self {
            Self::Directive(d) => &d.r#ref,
            Self::Pipe(p) => &p.r#ref,
            Self::NgModule(m) => &m.r#ref,
        }
    }
}

#[derive(Debug, Clone)]
struct UsedDirective {
    meta: R3DirectiveDependencyMetadata,
    r#ref: Reference<ClassDeclaration>,
    imported_file: ImportedFile,
}

#[derive(Debug, Clone)]
struct UsedPipe {
    meta: R3PipeDependencyMetadata,
    r#ref: Reference<ClassDeclaration>,
    imported_file: ImportedFile,
}

#[derive(Debug, Clone)]
struct UsedNgModule {
    meta: R3NgModuleDependencyMetadata,
    imported_file: ImportedFile,
}

#[derive(Debug, Clone)]
enum AnyUsedType {
    Directive(UsedDirective),
    Pipe(UsedPipe),
    NgModule(UsedNgModule),
}

impl AnyUsedType {
    fn kind(&self) -> R3TemplateDependencyKind {
        match self {
            Self::Directive(_) => R3TemplateDependencyKind::Directive,
            Self::Pipe(_) => R3TemplateDependencyKind::Pipe,
            Self::NgModule(_) => R3TemplateDependencyKind::NgModule,
        }
    }

    fn type_expr(&self) -> &Expression {
        match self {
            Self::Directive(d) => &d.meta.r#type,
            Self::Pipe(p) => &p.meta.r#type,
            Self::NgModule(m) => &m.meta.r#type,
        }
    }

    fn imported_file(&self) -> ImportedFile {
        match self {
            Self::Directive(d) => d.imported_file,
            Self::Pipe(p) => p.imported_file,
            Self::NgModule(m) => m.imported_file,
        }
    }

    fn class_ref(&self) -> Option<&Reference<ClassDeclaration>> {
        match self {
            Self::Directive(d) => Some(&d.r#ref),
            Self::Pipe(p) => Some(&p.r#ref),
            Self::NgModule(_) => None,
        }
    }

    fn into_r3_dependency(self) -> R3TemplateDependencyMetadata {
        match self {
            Self::Directive(d) => R3TemplateDependencyMetadata::Directive(d.meta),
            Self::Pipe(p) => R3TemplateDependencyMetadata::Pipe(p.meta),
            Self::NgModule(m) => R3TemplateDependencyMetadata::NgModule(m.meta),
        }
    }
}

type ComponentDeclarations = IndexMap<ClassDeclaration, AnyUsedType>;

struct PreboundTcbEntry {
    bound_target: std::sync::Arc<
        dyn ngrs_compiler::render3::view::t2_api::BoundTarget<DirectiveMeta> + Send + Sync,
    >,
    pipes: std::sync::Arc<IndexMap<String, PipeMeta>>,
    schemas: Vec<SchemaMetadata>,
    host_ctx: Option<crate::typecheck::api::HostBindingsContext>,
}

/// Decorator handler compiling Angular `@Component` classes into `ɵcmp` and `ɵfac` Ivy definitions.
///
/// Mirrors `ComponentDecoratorHandler` in
/// `@angular/compiler-cli/src/ngtsc/annotations/component/src/handler.ts`.
pub struct ComponentDecoratorHandler<'a, H: ReflectionHost + ?Sized = dyn ReflectionHost> {
    reflector: &'a H,
    evaluator: &'a PartialEvaluator<'a, H>,
    meta_registry: &'a dyn MetadataRegistry,
    meta_reader: &'a dyn MetadataReader,
    scope_reader: &'a dyn ComponentScopeReader,
    scope_registry: &'a LocalModuleScopeRegistry<'a>,
    type_check_scope_registry: Option<&'a dyn TypeCheckScopeLookup>,
    resource_registry: &'a ResourceRegistry,
    resource_loader: &'a dyn ComponentResourceLoader,
    module_resolver: &'a ModuleResolver,
    cycle_analyzer: &'a CycleAnalyzer<'a>,
    ref_emitter: &'a ReferenceEmitter<'a>,
    references_registry: &'a dyn ReferencesRegistry,
    dep_tracker: Option<&'a dyn DependencyTracker>,
    injectable_registry: &'a InjectableClassRegistry<'a, H>,
    semantic_dep_graph_updater: Option<&'a RefCell<SemanticDepGraphUpdater>>,
    perf: &'a dyn PerfRecorder,
    import_tracker: &'a ImportedSymbolsTracker,
    deferred_symbol_tracker: Option<&'a RefCell<DeferredSymbolTracker<'a>>>,
    local_compilation_extra_imports_tracker:
        Option<&'a RefCell<LocalCompilationExtraImportsTracker<'a>>>,
    jit_declaration_registry: &'a JitDeclarationRegistry,
    options: ComponentHandlerOptions,
    element_schema_registry: DomElementSchemaRegistry,
    preanalyze_template_cache: RefCell<HashMap<DeclarationNode, ParsedTemplateWithSource>>,
    preanalyze_styles_cache: RefCell<HashMap<DeclarationNode, Option<Vec<String>>>>,
    preanalyzed_full_cache: RefCell<
        HashMap<
            DeclarationNode,
            Box<Result<AnalysisOutput<ComponentAnalysisData>, FatalDiagnosticError>>,
        >,
    >,
    preresolved_deps_cache: RefCell<
        HashMap<
            ClassDeclaration,
            (
                Option<ComponentScope>,
                ResolvedComponentDeps,
                Option<NgDiagnostic>,
                Option<Result<ComponentDeclarations, FatalDiagnosticError>>,
                Option<bool>,
            ),
        >,
    >,
    prebound_tcb_cache: RefCell<HashMap<ClassDeclaration, PreboundTcbEntry>>,
    precompiled_cache:
        RefCell<HashMap<ClassDeclaration, crate::transform::api::PrecompiledComponentOutput>>,
}

impl<'a, H: ReflectionHost + ?Sized> ComponentDecoratorHandler<'a, H> {
    pub const NAME: &'static str = "ComponentDecoratorHandler";
    pub const PRECEDENCE: HandlerPrecedence = HandlerPrecedence::Primary;

    /// Creates a new [`ComponentDecoratorHandler`].
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        reflector: &'a H,
        evaluator: &'a PartialEvaluator<'a, H>,
        meta_registry: &'a dyn MetadataRegistry,
        meta_reader: &'a dyn MetadataReader,
        scope_reader: &'a dyn ComponentScopeReader,
        scope_registry: &'a LocalModuleScopeRegistry<'a>,
        resource_registry: &'a ResourceRegistry,
        resource_loader: &'a dyn ComponentResourceLoader,
        module_resolver: &'a ModuleResolver,
        cycle_analyzer: &'a CycleAnalyzer<'a>,
        ref_emitter: &'a ReferenceEmitter<'a>,
        references_registry: &'a dyn ReferencesRegistry,
        dep_tracker: Option<&'a dyn DependencyTracker>,
        injectable_registry: &'a InjectableClassRegistry<'a, H>,
        semantic_dep_graph_updater: Option<&'a RefCell<SemanticDepGraphUpdater>>,
        perf: Option<&'a dyn PerfRecorder>,
        import_tracker: &'a ImportedSymbolsTracker,
        deferred_symbol_tracker: Option<&'a RefCell<DeferredSymbolTracker<'a>>>,
        local_compilation_extra_imports_tracker: Option<
            &'a RefCell<LocalCompilationExtraImportsTracker<'a>>,
        >,
        jit_declaration_registry: &'a JitDeclarationRegistry,
        options: ComponentHandlerOptions,
    ) -> Self {
        Self {
            reflector,
            evaluator,
            meta_registry,
            meta_reader,
            scope_reader,
            scope_registry,
            type_check_scope_registry: None,
            resource_registry,
            resource_loader,
            module_resolver,
            cycle_analyzer,
            ref_emitter,
            references_registry,
            dep_tracker,
            injectable_registry,
            semantic_dep_graph_updater,
            perf: perf.unwrap_or(&NOOP_PERF_RECORDER),
            import_tracker,
            deferred_symbol_tracker,
            local_compilation_extra_imports_tracker,
            jit_declaration_registry,
            options,
            element_schema_registry: DomElementSchemaRegistry::new(),
            preanalyze_template_cache: RefCell::new(HashMap::new()),
            preanalyze_styles_cache: RefCell::new(HashMap::new()),
            preanalyzed_full_cache: RefCell::new(HashMap::new()),
            preresolved_deps_cache: RefCell::new(HashMap::new()),
            prebound_tcb_cache: RefCell::new(HashMap::new()),
            precompiled_cache: RefCell::new(HashMap::new()),
        }
    }

    /// Attaches a [`TypeCheckScopeLookup`] enabling `DecoratorHandler::type_check` and
    /// `DecoratorHandler::index` on this handler.
    #[must_use]
    pub fn with_type_check_scope_registry(
        mut self,
        type_check_scope_registry: &'a dyn TypeCheckScopeLookup,
    ) -> Self {
        self.type_check_scope_registry = Some(type_check_scope_registry);
        self
    }

    /// Constructs the [`ngrs_compiler::render3::r3_ast::HostElement`] AST for host-binding
    /// type-checking on `node`, if enabled and applicable.
    pub fn create_type_check_host_element(
        &self,
        node: &ClassDeclaration,
        analysis: &ComponentAnalysisData,
    ) -> Option<ngrs_compiler::render3::r3_ast::HostElement> {
        if !self.options.type_check_host_bindings {
            return None;
        }
        if !tsrs_ast::is_class_declaration(node.node)
            || (analysis.is_poisoned && !self.options.use_poisoned_data)
        {
            return None;
        }
        ngrs_compiler::typecheck::create_host_element(
            ngrs_compiler::typecheck::HostElementOwnerType::Component,
            analysis.meta.directive.selector.as_deref(),
            super::super::directive::shared::create_source_span(node.name_node),
            &analysis.host_binding_nodes.host_object_literal_bindings,
            &analysis.host_binding_nodes.host_binding_decorators,
            &analysis.host_binding_nodes.host_listener_decorators,
        )
    }

    #[inline]
    pub const fn name(&self) -> &'static str {
        Self::NAME
    }

    #[inline]
    pub const fn precedence(&self) -> HandlerPrecedence {
        Self::PRECEDENCE
    }

    #[inline]
    fn can_defer_deps(&self) -> bool {
        !self.options.enable_hmr
    }

    fn canonical_file_name(&self, file_name: &str) -> String {
        get_canonical_file_name(file_name, self.options.use_case_sensitive_file_names)
    }

    /// Detects an `@Component` decorator from `@angular/core`.
    pub fn detect(
        &self,
        _node: &ClassDeclaration,
        decorators: Option<&[Decorator]>,
    ) -> Option<DetectResult<Decorator>> {
        let decorators = decorators?;
        let decorator = find_angular_decorator(decorators, "Component", self.options.is_core)?;
        Some(DetectResult {
            trigger: Some(decorator.node),
            decorator: Some(decorator.clone()),
            metadata: decorator.clone(),
        })
    }

    /// Preloads external template and stylesheet resources and preprocesses inline stylesheets,
    /// caching results for [`Self::analyze`].
    pub fn preanalyze(
        &self,
        node: &ClassDeclaration,
        decorator: &Decorator,
    ) -> Result<bool, FatalDiagnosticError> {
        if !self.resource_loader.can_preload() {
            return Ok(false);
        }

        let Some(args) = decorator.args.as_deref().filter(|a| a.len() == 1) else {
            return Err(FatalDiagnosticError::new(
                ErrorCode::DecoratorArityWrong,
                decorator.node,
                format!("Incorrect number of arguments to @{} decorator", decorator.name),
            ));
        };
        let meta = unwrap_expression(args[0]);
        if !is_object_literal_expression(meta) {
            return Err(FatalDiagnosticError::new(
                ErrorCode::DecoratorArgNotLiteral,
                meta,
                "Decorator argument must be literal.",
            ));
        }

        let component = reflect_object_literal(meta);
        let containing_file = get_source_file(node.node)
            .map_or_else(|| node.source_file_path.clone(), |sf| sf.file_name().to_owned());

        let preloaded_tpl = preload_and_parse_template(
            self.evaluator,
            self.resource_loader,
            self.dep_tracker,
            &mut self.preanalyze_template_cache.borrow_mut(),
            node,
            decorator,
            &component,
            &containing_file,
            self.options.default_preserve_whitespaces,
            self.options.extract_template_options(),
            self.options.compilation_mode,
        )?;

        let (tpl_url, tpl_styles, tpl_style_urls) = match &preloaded_tpl {
            Some(tpl) => {
                let ext_url = match &tpl.source_mapping {
                    SourceMapping::External { template_url, .. } => Some(template_url.clone()),
                    _ => None,
                };
                (ext_url, tpl.parsed.styles.clone(), tpl.parsed.style_urls.clone())
            }
            None => (None, Vec::new(), Vec::new()),
        };

        let component_style_urls = extract_component_style_urls(self.evaluator, &component)?;

        let mut styles: Option<Vec<String>> = None;
        let mut order_offset = 0usize;
        if let Some(raw_styles) =
            parse_directive_styles(&component, self.evaluator, self.options.compilation_mode)?
            && !raw_styles.is_empty()
        {
            let mut processed = Vec::with_capacity(raw_styles.len());
            for style in raw_styles {
                let ctx = ResourceLoaderContext::new(
                    ComponentResourceType::Style,
                    &containing_file,
                    node.name.clone(),
                )
                .with_order(order_offset);
                order_offset += 1;
                let out = if self.resource_loader.can_preprocess() {
                    self.resource_loader
                        .preprocess_inline(&style, &ctx)
                        .expect("Inline resource preprocessing failed")
                } else {
                    style
                };
                processed.push(out);
            }
            styles = Some(processed);
        }

        if !tpl_styles.is_empty() {
            let list = styles.get_or_insert_with(Vec::new);
            let tpl_containing = tpl_url.as_deref().unwrap_or(&containing_file);
            for style in tpl_styles {
                let ctx = ResourceLoaderContext::new(
                    ComponentResourceType::Style,
                    tpl_containing,
                    node.name.clone(),
                )
                .with_order(order_offset);
                order_offset += 1;
                let out = if self.resource_loader.can_preprocess() {
                    self.resource_loader
                        .preprocess_inline(&style, &ctx)
                        .expect("Inline resource preprocessing failed")
                } else {
                    style
                };
                list.push(out);
            }
        }

        self.preanalyze_styles_cache
            .borrow_mut()
            .insert(node.node, styles);

        if !self.options.external_runtime_styles {
            let style_ctx = ResourceLoaderContext::new(
                ComponentResourceType::Style,
                &containing_file,
                node.name.clone(),
            );
            for s_url in component_style_urls
                .iter()
                .map(|s| s.url.as_str())
                .chain(tpl_style_urls.iter().map(String::as_str))
            {
                if let Ok(resolved) = self.resource_loader.resolve(s_url, &containing_file) {
                    let _ = self.resource_loader.preload(&resolved, &style_ctx);
                }
            }
        }

        Ok(true)
    }

    /// Analyzes `@Component` metadata, template, styles, imports, schemas, and DI providers.
    pub fn analyze(
        &self,
        node: &ClassDeclaration,
        decorator: &Decorator,
    ) -> Result<AnalysisOutput<ComponentAnalysisData>, FatalDiagnosticError> {
        self.perf.event_count(PerfEvent::AnalyzeComponent);

        {
            let mut full_cache = self.preanalyzed_full_cache.borrow_mut();
            if let Some(pre) = full_cache.remove(&node.node) {
                if full_cache.is_empty() {
                    *full_cache = HashMap::new();
                }
                return *pre;
            }
        }

        let containing_file = get_source_file(node.node)
            .map_or_else(|| node.source_file_path.clone(), |sf| sf.file_name().to_owned());

        let default_selector = self
            .element_schema_registry
            .get_default_component_element_name();
        let extract_cfg = ExtractDirectiveConfig {
            is_core: self.options.is_core,
            annotate_for_closure_compiler: self.options.annotate_for_closure_compiler,
            compilation_mode: self.options.compilation_mode,
            default_selector: Some(default_selector.to_owned()),
            strict_standalone: self.options.strict_standalone,
            implicit_standalone_value: self.options.implicit_standalone_value,
            emit_declaration_only: self.options.emit_declaration_only,
            legacy_optional_chaining: self.options.legacy_optional_chaining,
            enable_css_var_namespacing: self.options.enable_css_var_namespacing,
        };
        let directive_outcome = extract_directive_metadata(
            node,
            decorator,
            self.reflector.as_reflection_host(),
            self.import_tracker,
            self.evaluator,
            self.ref_emitter,
            self.references_registry,
            &extract_cfg,
        )?;

        let dir_data = match directive_outcome {
            DirectiveMetadataResult::JitForced => {
                self.jit_declaration_registry.add(node.clone());
                return Ok(AnalysisOutput::default());
            }
            DirectiveMetadataResult::Extracted(data) => *data,
        };

        let mut diagnostics: Vec<NgDiagnostic> = dir_data.diagnostics;
        let mut is_poisoned = false;
        let component = dir_data.decorator;
        let directive_meta = dir_data.metadata;

        // 1. Encapsulation & ChangeDetection
        let encapsulation = if self.options.compilation_mode != CompilationMode::Local {
            resolve_enum_value(
                self.evaluator,
                &component,
                "encapsulation",
                "ViewEncapsulation",
                self.options.is_core,
            )?
            .map_or(ViewEncapsulation::Emulated, num_to_view_encapsulation)
        } else {
            resolve_encapsulation_enum_value_locally(component.get("encapsulation").copied())
                .unwrap_or(ViewEncapsulation::Emulated)
        };

        let change_detection = if self.options.compilation_mode != CompilationMode::Local {
            resolve_enum_value(
                self.evaluator,
                &component,
                "changeDetection",
                "ChangeDetectionStrategy",
                self.options.is_core,
            )?
            .map(|n| R3ChangeDetectionMetadata::Strategy(num_to_change_detection_strategy(n)))
        } else {
            component
                .get("changeDetection")
                .map(|&e| R3ChangeDetectionMetadata::Expression(Expression::WrappedNode(WrappedNodeExpr::new(e))))
        };

        // 2. Legacy `animations`
        let mut animations: Option<Expression> = None;
        let mut legacy_animation_trigger_names = None;
        if let Some(&anim_expr) = component.get("animations") {
            animations = Some(Expression::WrappedNode(WrappedNodeExpr::new(anim_expr)));
            let anim_resolver = legacy_animation_trigger_resolver();
            let anim_val = self
                .evaluator
                .evaluate_with_resolver(anim_expr, Some(&anim_resolver));
            let mut names = ngrs_compiler::render3::view::t2_api::LegacyAnimationTriggerNames {
                includes_dynamic_animations: false,
                static_trigger_names: Vec::new(),
            };
            collect_legacy_animation_names(&anim_val, &mut names);
            legacy_animation_trigger_names = Some(names);
        }

        // 3. Relative context file path
        let containing_abs = safe_abs_path(&containing_file);
        let relative_context_file_path = self
            .options
            .root_dirs
            .iter()
            .fold(None::<String>, |prev, root_dir| {
                let candidate = if is_file_system_configured() {
                    relative(&safe_abs_path(root_dir), &containing_abs).into_string()
                } else {
                    posix_relative(root_dir, containing_abs.as_str()).into_string()
                };
                match prev {
                    None => Some(candidate),
                    Some(p) if candidate.len() < p.len() => Some(candidate),
                    Some(p) => Some(p),
                }
            })
            .unwrap_or_else(|| containing_file.clone());

        // 4. `providers` & `viewProviders`
        let mut view_providers_requiring_factory = None;
        let mut wrapped_view_providers = None;
        if let Some(&vp_expr) = component.get("viewProviders") {
            view_providers_requiring_factory = Some(resolve_providers_requiring_factory(
                vp_expr,
                self.reflector,
                self.evaluator,
            ));
            let wrapped = if self.options.annotate_for_closure_compiler {
                wrap_function_expressions_in_parens(vp_expr, &tsrs_ast::NodeFactory::default())
            } else {
                vp_expr
            };
            wrapped_view_providers = Some(Expression::WrappedNode(WrappedNodeExpr::new(wrapped)));
        }

        let providers_requiring_factory = component.get("providers").map(|&p_expr| {
            resolve_providers_requiring_factory(p_expr, self.reflector, self.evaluator)
        });

        // 5. `imports`, `deferredImports`, `foreignImports`
        let mut resolved_imports = None;
        let mut foreign_imports = None;
        let mut resolved_deferred_imports = None;
        let mut resolved_deferred_imports_by_block = None;

        let raw_imports = component.get("imports").copied();
        let raw_deferred_imports = component.get("deferredImports").copied();
        let raw_foreign_imports = component.get("foreignImports").copied();

        if (raw_imports.is_some()
            || raw_deferred_imports.is_some()
            || raw_foreign_imports.is_some())
            && !directive_meta.is_standalone
        {
            let (field_name, field_expr) = if let Some(e) = raw_imports {
                ("imports", e)
            } else if let Some(e) = raw_deferred_imports {
                ("deferredImports", e)
            } else {
                ("foreignImports", raw_foreign_imports.unwrap())
            };
            diagnostics.push(make_diagnostic(
                ErrorCode::ComponentNotStandalone,
                field_expr,
                format!("'{field_name}' is only valid on a component that is standalone."),
                Some(vec![make_related_information(
                    node.name_node,
                    "Did you forget to add 'standalone: true' to this @Component?",
                )]),
            ));
            is_poisoned = true;
        } else if raw_imports.is_some()
            || raw_deferred_imports.is_some()
            || raw_foreign_imports.is_some()
        {
            let mut import_diags: Vec<NgDiagnostic> = Vec::new();

            if let Some(raw_foreign) = raw_foreign_imports
                && !self.options.emit_declaration_only
            {
                let extracted = extract_foreign_imports_from_ast(raw_foreign);
                import_diags.extend(extracted.diagnostics);
                foreign_imports = Some(extracted.foreign_imports);
            }

            if self.options.compilation_mode != CompilationMode::Local
                && (raw_imports.is_some() || raw_deferred_imports.is_some())
            {
                let mwp_resolver =
                    create_module_with_providers_resolver(self.reflector, self.options.is_core);
                let ffr = create_forward_ref_resolver(self.options.is_core);
                let import_resolvers = combine_resolvers(vec![&mwp_resolver, &ffr]);

                if let Some(expr) = raw_imports {
                    let imported = self
                        .evaluator
                        .evaluate_with_resolver(expr, Some(&import_resolvers));
                    if let Some(fatal) = mwp_resolver.take_fatal_error() {
                        return Err(fatal);
                    }
                    let flat = validate_and_flatten_component_imports(&imported, expr, false);
                    import_diags.extend(flat.diagnostics);
                    resolved_imports = Some(flat.imports);
                }

                if let Some(expr) = raw_deferred_imports {
                    let imported = self
                        .evaluator
                        .evaluate_with_resolver(expr, Some(&import_resolvers));
                    if let Some(fatal) = mwp_resolver.take_fatal_error() {
                        return Err(fatal);
                    }
                    let flat = validate_and_flatten_component_imports(&imported, expr, true);
                    import_diags.extend(flat.diagnostics);
                    resolved_deferred_imports = Some(flat.imports);
                    resolved_deferred_imports_by_block = flat.imports_by_block;
                }
            }

            if !import_diags.is_empty() {
                is_poisoned = true;
                diagnostics.extend(import_diags);
            }
        }

        // 6. `schemas`
        let schemas: Option<Vec<SchemaMetadata>> =
            if let Some(&schemas_expr) = component.get("schemas") {
                if !directive_meta.is_standalone {
                    diagnostics.push(make_diagnostic(
                        ErrorCode::ComponentNotStandalone,
                        schemas_expr,
                        "'schemas' is only valid on a component that is standalone.",
                        None,
                    ));
                    None
                } else if self.options.compilation_mode != CompilationMode::Local {
                    Some(extract_schemas(schemas_expr, self.evaluator, "Component")?)
                } else {
                    Some(Vec::new())
                }
            } else if directive_meta.is_standalone {
                Some(Vec::new())
            } else {
                None
            };

        // 7. Extract template & stylesheets
        let preanalyzed_tpl = self
            .preanalyze_template_cache
            .borrow_mut()
            .remove(&node.node);
        let preanalyzed_styles = self
            .preanalyze_styles_cache
            .borrow_mut()
            .remove(&node.node);
        let host_binding_nodes = super::metadata::HostBindingNodes {
            host_object_literal_bindings: dir_data.host_binding_nodes.host_object_literal_bindings,
            host_binding_decorators: dir_data.host_binding_nodes.host_binding_decorators,
            host_listener_decorators: dir_data.host_binding_nodes.host_listener_decorators,
            raw_nodes: dir_data.host_binding_nodes.raw_nodes,
        };
        let host_binding_resources = extract_host_binding_resources(&host_binding_nodes);

        let extracted_res = extract_component_resources(
            node,
            decorator,
            &component,
            &containing_file,
            self.evaluator,
            self.dep_tracker,
            self.resource_loader,
            None, // Registration happens in `register()`!
            Some(host_binding_resources),
            self.options.default_preserve_whitespaces,
            self.options.extract_template_options(),
            self.options.compilation_mode,
            self.options.external_runtime_styles,
            preanalyzed_tpl,
            preanalyzed_styles,
        )?;

        diagnostics.extend(extracted_res.diagnostics);
        is_poisoned |= extracted_res.is_poisoned;

        let template = extracted_res.template;
        let styles = extracted_res.styles;
        let external_styles = extracted_res.external_styles;

        // 8. Check legacy `animations` vs `animate.enter` / `animate.leave` conflict
        if let Some(&anim_expr) = component.get("animations") {
            let anim_analysis = analyze_template_for_animations(template.nodes());
            if anim_analysis.has_animations {
                diagnostics.push(make_diagnostic(
                    ErrorCode::ComponentAnimationsConflict,
                    anim_expr,
                    "A component cannot have both the '@Component.animations' property (legacy animations) and use 'animate.enter' or 'animate.leave' in the template.",
                    None,
                ));
                is_poisoned = true;
            }
        }

        // 9. Foreign component feature validation
        let foreign_matcher = create_foreign_component_matcher(foreign_imports.as_deref());
        let foreign_diags =
            analyze_foreign_component_features(&template, foreign_matcher.as_ref());
        if !foreign_diags.is_empty() {
            is_poisoned = true;
            diagnostics.extend(foreign_diags);
        }

        // 10. ShadowDom custom element selector validation
        if (encapsulation == ViewEncapsulation::ShadowDom
            || encapsulation == ViewEncapsulation::ExperimentalIsolatedShadowDom)
            && let Some(sel) = directive_meta.selector.as_deref()
            && let Some(sel_error) = check_custom_element_selector_for_errors(sel)
        {
            diagnostics.push(make_diagnostic(
                ErrorCode::ComponentInvalidShadowDomSelector,
                component.get("selector").copied().unwrap_or(decorator.node),
                sel_error,
                None,
            ));
        }

        // 11. Relative template path
        let tpl_path_for_rel = extracted_res
            .resources
            .template
            .as_ref()
            .and_then(|r| r.path.as_ref().map(|p| p.as_str().to_owned()))
            .unwrap_or_else(|| containing_file.clone());
        let relative_template_path = get_project_relative_path(
            &tpl_path_for_rel,
            &self.options.root_dirs,
            |p| self.canonical_file_name(p),
        );

        // 12. Collect explicitly deferred symbols from `deferredImports`
        let mut explicitly_deferred_types: Option<Vec<R3DeferPerComponentDependency>> = None;
        let mut explicitly_deferred_types_by_block: Option<
            IndexMap<String, Vec<R3DeferPerComponentDependency>>,
        > = None;
        if directive_meta.is_standalone
            && let Some(raw_def_imps) = raw_deferred_imports
            && is_object_literal_expression(raw_def_imps)
        {
            let mut by_block = IndexMap::new();
            for &prop in raw_def_imps
                .as_object_literal_expression()
                .properties()
                .nodes()
            {
                if !is_property_assignment(prop) {
                    continue;
                }
                let pa = prop.as_property_assignment();
                let name_node = pa.name();
                if !is_identifier(name_node) && !is_string_literal(name_node) {
                    continue;
                }
                let block_name = name_node.text().to_owned();
                let init = pa.initializer();
                if is_array_literal_expression(init) {
                    let block_deps = self.collect_explicitly_deferred_symbols(node, init);
                    let flat_list = explicitly_deferred_types.get_or_insert_with(Vec::new);
                    for dep in &block_deps {
                        if !flat_list
                            .iter()
                            .any(|existing| existing.symbol_name == dep.symbol_name)
                        {
                            flat_list.push(dep.clone());
                        }
                    }
                    by_block.insert(block_name, block_deps);
                }
            }
            explicitly_deferred_types_by_block = Some(by_block);
        }

        // 13. Class metadata & debug info
        let class_metadata = if self.options.include_class_metadata {
            let undecorated_extractor = get_directive_undecorated_metadata_extractor(
                self.reflector.as_reflection_host(),
                self.import_tracker,
            );
            let undecorated_err: RefCell<Option<FatalDiagnosticError>> = RefCell::new(None);
            let res = extract_class_metadata(
                node,
                self.reflector,
                self.options.is_core,
                self.options.annotate_for_closure_compiler,
                |dec| transform_decorator_resources(dec, &component, &styles, &template),
                |member| match undecorated_extractor(member) {
                    Ok(v) => v,
                    Err(e) => {
                        if undecorated_err.borrow().is_none() {
                            *undecorated_err.borrow_mut() = Some(e);
                        }
                        None
                    }
                },
            )?;
            if let Some(err) = undecorated_err.into_inner() {
                return Err(err);
            }
            res
        } else {
            None
        };

        let class_debug_info = extract_class_debug_info(
            node,
            self.options.effective_hmr_root_dirs(),
            |p| self.canonical_file_name(p),
            self.options.forbid_orphan_rendering,
        );

        let type_check_meta =
            extract_directive_type_check_meta(node, &dir_data.inputs, self.reflector.as_reflection_host());
        let base_class = read_base_class(node, self.reflector.as_reflection_host());

        let meta = R3ComponentMetadata {
            directive: directive_meta,
            template: template.to_r3_template_metadata(),
            declarations: Vec::new(),
            defer: R3ComponentDeferMetadata::PerBlock { blocks: Vec::new() },
            declaration_list_emit_mode: DeclarationListEmitMode::Direct,
            styles,
            external_styles: Some(external_styles),
            encapsulation,
            animations,
            view_providers: wrapped_view_providers,
            relative_context_file_path,
            i18n_use_external_ids: self.options.i18n_use_external_ids,
            change_detection,
            relative_template_path,
            has_directive_dependencies: true,
            raw_imports: raw_imports.map(|e| Expression::WrappedNode(WrappedNodeExpr::new(e))),
            foreign_imports: None,
            enable_template_source_locations: Some(self.options.enable_template_source_locations),
        };

        let is_standalone = meta.directive.is_standalone;

        Ok(AnalysisOutput {
            analysis: Some(ComponentAnalysisData {
                meta,
                base_class,
                type_check_meta,
                template,
                class_metadata,
                class_debug_info,
                inputs: dir_data.inputs,
                input_field_names_from_metadata_array:
                    dir_data.input_field_names_from_metadata_array,
                outputs: dir_data.outputs,
                providers_requiring_factory,
                view_providers_requiring_factory,
                resources: extracted_res.resources,
                style_urls: Some(extracted_res.style_urls),
                inline_styles: extracted_res.inline_styles,
                is_poisoned,
                legacy_animation_trigger_names,
                raw_imports,
                resolved_imports,
                foreign_imports,
                raw_deferred_imports,
                resolved_deferred_imports,
                resolved_deferred_imports_by_block,
                explicitly_deferred_types,
                explicitly_deferred_types_by_block,
                schemas,
                decorator: Some(decorator.node),
                decorator_fields: component,
                host_directives: dir_data.host_directives,
                raw_host_directives: dir_data.raw_host_directives,
                host_binding_nodes,
            }),
            diagnostics: (!diagnostics.is_empty()).then_some(diagnostics),
            is_standalone,
        })
    }

    /// Creates the [`ComponentSymbol`] for incremental semantic dependency tracking.
    pub fn symbol(
        &self,
        node: &ClassDeclaration,
        analysis: &ComponentAnalysisData,
    ) -> ComponentSymbol {
        let type_params = extract_semantic_type_parameters(node.node);
        ComponentSymbol::new(
            node.clone(),
            analysis.meta.directive.selector.clone(),
            analysis.inputs.clone(),
            analysis.outputs.clone(),
            analysis.meta.directive.export_as.clone(),
            analysis.type_check_meta.clone(),
            type_params,
        )
    }

    /// Registers component [`DirectiveMeta`] in [`MetadataRegistry`], [`DirectiveResources`] in
    /// [`ResourceRegistry`], and constructor dependencies in [`InjectableClassRegistry`].
    pub fn register(&self, node: &ClassDeclaration, analysis: &ComponentAnalysisData) {
        let ref_ = Reference::new(node.clone());
        let mut dir_meta =
            DirectiveMeta::new(ref_).with_type_check_meta(analysis.type_check_meta.clone());
        dir_meta.match_source = MatchSource::Selector;
        dir_meta.name.clone_from(&node.name);
        dir_meta.selector.clone_from(&analysis.meta.directive.selector);
        dir_meta.export_as.clone_from(&analysis.meta.directive.export_as);
        dir_meta.inputs = analysis.inputs.clone();
        dir_meta.input_field_names_from_metadata_array =
            Some(analysis.input_field_names_from_metadata_array.clone());
        dir_meta.outputs = analysis.outputs.clone();
        dir_meta.queries = analysis
            .meta
            .directive
            .queries
            .iter()
            .map(|q| q.property_name.clone())
            .collect();
        dir_meta.is_component = true;
        dir_meta.base_class.clone_from(&analysis.base_class);
        dir_meta.host_directives.clone_from(&analysis.host_directives);
        dir_meta.is_poisoned = analysis.is_poisoned;
        dir_meta.is_structural = false;
        dir_meta.is_standalone = analysis.meta.directive.is_standalone;
        dir_meta.imports.clone_from(&analysis.resolved_imports);
        dir_meta.foreign_imports.clone_from(&analysis.foreign_imports);
        dir_meta.raw_imports = analysis.raw_imports;
        dir_meta
            .deferred_imports
            .clone_from(&analysis.resolved_deferred_imports);
        dir_meta
            .deferred_imports_by_block
            .clone_from(&analysis.resolved_deferred_imports_by_block);
        dir_meta
            .animation_trigger_names
            .clone_from(&analysis.legacy_animation_trigger_names);
        dir_meta.schemas.clone_from(&analysis.schemas);
        dir_meta.decorator = analysis.decorator;
        dir_meta.assumed_to_export_providers = false;
        dir_meta.ng_content_selectors =
            Some(analysis.template.ng_content_selectors().to_vec());
        dir_meta.preserve_whitespaces = analysis.template.preserve_whitespaces().unwrap_or(false);
        dir_meta.is_explicitly_deferred = false;
        dir_meta.deferred_blocks = None;

        self.meta_registry.register_directive_metadata(dir_meta);
        self.resource_registry
            .register_resources(analysis.resources.clone(), node.clone());
        self.injectable_registry.register_injectable(
            node.clone(),
            InjectableMeta::from_directive_deps(&analysis.meta.directive.deps),
        );
    }

    /// Resolves compilation scope (`StandaloneComponentScopeReader` & `LocalModuleScopeRegistry`),
    /// binds template via [`R3TargetBinder`], resolves `@defer` dependencies, checks import cycles
    /// via [`CycleAnalyzer`] (falling back to remote scoping when configured), and validates
    /// standalone imports, providers, and host directives.
    pub fn resolve(
        &self,
        node: &ClassDeclaration,
        analysis: &ComponentAnalysisData,
        symbol: &ComponentSymbol,
    ) -> Result<ResolveResult<ComponentResolutionData>, FatalDiagnosticError> {
        let mut diagnostics: Vec<NgDiagnostic> = Vec::new();
        let context = get_source_file(node.node)
            .expect("ClassDeclaration must belong to a SourceFile");

        // 1. Check non-removable deferred imports
        if let Some(tracker) = self.deferred_symbol_tracker {
            let non_removable = tracker
                .borrow()
                .get_non_removable_deferred_imports(context, node);
            if !non_removable.is_empty() {
                for import_decl in non_removable {
                    diagnostics.push(make_diagnostic(
                        ErrorCode::DeferredDependencyImportedEagerly,
                        import_decl,
                        "This import contains symbols that are used both inside and outside of the \
                         `@Component.deferredImports` fields in the file. This renders all these \
                         defer imports useless as this import remains and its module is eagerly loaded. \
                         To fix this, make sure that all symbols from the import are *only* used within \
                         `@Component.deferredImports` arrays and there are no other references to those \
                         symbols present in this file.",
                        None,
                    ));
                }
                if self.options.compilation_mode != CompilationMode::Local
                    && let Some(scope_val) = self.scope_reader.get_scope_for_component(node)
                {
                    let mut ignored_diags = Vec::new();
                    let resolved_deps = self.resolve_component_dependencies(
                        node,
                        context,
                        analysis,
                        &scope_val,
                        &mut ignored_diags,
                    );
                    if let Ok(declarations) = self.component_dependencies_to_declarations(
                        node,
                        context,
                        &resolved_deps.all_dependencies,
                        &resolved_deps.whole_template_used,
                        &resolved_deps.pipes,
                    ) && let Some(updater) = self.semantic_dep_graph_updater
                    {
                        let mut updater_mut = updater.borrow_mut();
                        let mut used_dirs: Vec<SemanticReference> = Vec::new();
                        let mut used_pipes: Vec<SemanticReference> = Vec::new();
                        for decl in declarations.values() {
                            match decl {
                                AnyUsedType::Directive(d) => {
                                    used_dirs.push(updater_mut.get_semantic_reference(
                                        d.r#ref.node.clone(),
                                        &d.meta.r#type,
                                    ));
                                }
                                AnyUsedType::Pipe(p) => {
                                    used_pipes.push(updater_mut.get_semantic_reference(
                                        p.r#ref.node.clone(),
                                        &p.meta.r#type,
                                    ));
                                }
                                AnyUsedType::NgModule(_) => {}
                            }
                        }
                        symbol.set_used_directives(used_dirs);
                        symbol.set_used_pipes(used_pipes);
                    }
                }
                return Ok(ResolveResult {
                    reexports: None,
                    diagnostics: Some(diagnostics),
                    data: None,
                });
            }
        }

        // 2. Initialize resolution data (Local vs Global mode)
        let mut data: ComponentResolutionData;
        if self.options.compilation_mode == CompilationMode::Local {
            let mut defer_per_block_dependencies = Vec::new();
            let mut defer_block_deps_emit_mode = DeferBlockDepsEmitMode::PerComponent;
            let defer_blocks = Self::locate_defer_blocks_without_scope(&analysis.meta.template.nodes);

            if let Some(by_block) = &analysis.explicitly_deferred_types_by_block {
                defer_block_deps_emit_mode = DeferBlockDepsEmitMode::PerBlock;
                let diag_target = analysis.raw_deferred_imports.unwrap_or(node.node);
                for (block, _) in defer_blocks {
                    let Some(block_name) = block.defined_name.as_deref() else {
                        diagnostics.push(make_diagnostic(
                            ErrorCode::DeferBlockMissingNameParameter,
                            diag_target,
                            "@defer block must specify a 'name' parameter (e.g. '@defer (name blockName)') when 'deferredImports' is defined.",
                            None,
                        ));
                        continue;
                    };

                    let Some(deps_for_block) = by_block.get(block_name) else {
                        diagnostics.push(make_diagnostic(
                            ErrorCode::DeferBlockUnknownNameParameter,
                            diag_target,
                            format!(
                                "The 'name' parameter references block '{block_name}' which is missing from '@Component.deferredImports'."
                            ),
                            None,
                        ));
                        continue;
                    };

                    let mapped_deps: Vec<DeferredComponentDependency> = deps_for_block
                        .iter()
                        .map(|dep| DeferredComponentDependency {
                            dep: R3DeferPerBlockDependency {
                                type_reference: o::import_expr(ExternalReference::new(
                                    Some(dep.import_path.clone()),
                                    Some(dep.symbol_name.clone()),
                                )),
                                symbol_name: dep.symbol_name.clone(),
                                is_deferrable: true,
                                import_path: Some(dep.import_path.clone()),
                                is_default_import: dep.is_default_import,
                            },
                            declaration: None,
                        })
                        .collect();
                    defer_per_block_dependencies.push((block, mapped_deps));
                }
            } else {
                let diag_target = analysis.raw_deferred_imports.unwrap_or(node.node);
                for (block, _) in &defer_blocks {
                    if block.defined_name.is_some() {
                        diagnostics.push(make_diagnostic(
                            ErrorCode::DeferBlockInvalidNameParameter,
                            diag_target,
                            "The 'name' parameter can only be used when '@Component.deferredImports' is defined.",
                            None,
                        ));
                    }
                }
                defer_per_block_dependencies = defer_blocks;
            }

            if !diagnostics.is_empty() {
                return Ok(ResolveResult {
                    reexports: None,
                    diagnostics: Some(diagnostics),
                    data: None,
                });
            }

            let emit_mode =
                if !analysis.meta.directive.is_standalone || analysis.raw_imports.is_some() {
                    DeclarationListEmitMode::RuntimeResolved
                } else {
                    DeclarationListEmitMode::Direct
                };

            data = ComponentResolutionData {
                declarations: Vec::new(),
                declaration_list_emit_mode: emit_mode,
                defer_per_block_dependencies,
                defer_block_deps_emit_mode,
                deferrable_decl_to_import_decl: IndexMap::new(),
                defer_per_component_dependencies: analysis
                    .explicitly_deferred_types
                    .clone()
                    .unwrap_or_default(),
                has_directive_dependencies: true,
                used_directive_decls: rustc_hash::FxHashSet::default(),
                used_pipe_names: Vec::new(),
            };

            if self.local_compilation_extra_imports_tracker.is_none() {
                return Ok(ResolveResult {
                    reexports: None,
                    diagnostics: None,
                    data: Some(data),
                });
            }
        } else {
            data = ComponentResolutionData::default();
        }

        if let (Some(updater), Some(BaseClass::Reference(base_ref))) =
            (self.semantic_dep_graph_updater, &analysis.base_class)
        {
            let base_sym = updater.borrow_mut().get_symbol(base_ref.node.clone());
            symbol.set_base_class(Some(base_sym));
        }

        if analysis.is_poisoned && !self.options.use_poisoned_data {
            return Ok(ResolveResult::default());
        }

        // 3. Resolve compilation scope & bind template
        let mut cached_preresolved = {
            let mut deps_cache = self.preresolved_deps_cache.borrow_mut();
            let entry = deps_cache.remove(node);
            if deps_cache.is_empty() {
                *deps_cache = HashMap::new();
            }
            entry
        };
        let scope = match cached_preresolved.as_mut().and_then(|c| c.0.take()) {
            Some(s) => Some(s),
            None => self.scope_reader.get_scope_for_component(node),
        };
        let mut scope_is_clean_standalone = false;
        if let Some(scope_val) = scope {
            scope_is_clean_standalone =
                matches!(&scope_val, ComponentScope::Standalone(st) if !st.is_poisoned);
            let (resolved_deps, precomputed_decls, pre_has_dir_deps) =
                if let Some((_, cached_deps, overlap_diag, pre_decls, pre_has_dirs)) =
                    cached_preresolved.take()
                {
                    if let ComponentScope::NgModule(mod_scope) = &scope_val
                        && let Some(mod_sf) = get_source_file(mod_scope.ng_module.node)
                        && context.file_name() != mod_sf.file_name()
                        && let Some(tracker) = self.local_compilation_extra_imports_tracker
                    {
                        tracker
                            .borrow_mut()
                            .mark_file_for_extra_import_generation(context);
                    }
                    if let Some(diag) = overlap_diag {
                        diagnostics.push(diag);
                    }
                    (cached_deps, pre_decls, pre_has_dirs)
                } else {
                    (
                        self.resolve_component_dependencies(
                            node,
                            context,
                            analysis,
                            &scope_val,
                            &mut diagnostics,
                        ),
                        None,
                        None,
                    )
                };

            let declarations = match precomputed_decls {
                Some(res) => res?,
                None => self.component_dependencies_to_declarations(
                    node,
                    context,
                    &resolved_deps.all_dependencies,
                    &resolved_deps.whole_template_used,
                    &resolved_deps.pipes,
                )?,
            };

            data.used_directive_decls = resolved_deps.template_used_directives;
            data.used_pipe_names = resolved_deps.template_used_pipes;

            if let Some(updater) = self.semantic_dep_graph_updater {
                let mut updater_mut = updater.borrow_mut();
                let mut used_dirs: Vec<SemanticReference> = Vec::new();
                let mut used_pipes: Vec<SemanticReference> = Vec::new();
                for decl in declarations.values() {
                    match decl {
                        AnyUsedType::Directive(d) => {
                            used_dirs.push(
                                updater_mut
                                    .get_semantic_reference(d.r#ref.node.clone(), &d.meta.r#type),
                            );
                        }
                        AnyUsedType::Pipe(p) => {
                            used_pipes.push(
                                updater_mut
                                    .get_semantic_reference(p.r#ref.node.clone(), &p.meta.r#type),
                            );
                        }
                        AnyUsedType::NgModule(_) => {}
                    }
                }
                symbol.set_used_directives(used_dirs);
                symbol.set_used_pipes(used_pipes);
            }

            let mut eagerly_used = resolved_deps.eagerly_used;

            if self.options.compilation_mode != CompilationMode::Local {
                self.resolve_defer_blocks(
                    node,
                    &resolved_deps.defer_blocks,
                    &declarations,
                    &mut data,
                    analysis,
                    &mut eagerly_used,
                    &mut diagnostics,
                );
                data.has_directive_dependencies = !self.options.enable_dom_only
                    || pre_has_dir_deps.unwrap_or_else(|| {
                        !analysis.meta.directive.is_standalone
                            || resolved_deps.all_dependencies.iter().any(|dep| {
                                matches!(dep.kind(), MetaKind::Directive | MetaKind::NgModule)
                                    && resolved_deps.whole_template_used.contains(&dep.ref_().node)
                            })
                    });
            } else {
                data.has_directive_dependencies = true;
            }

            self.handle_dependency_cycles(
                node,
                context,
                &scope_val,
                &mut data,
                analysis,
                &declarations,
                &eagerly_used,
                symbol,
            )?;
        } else {
            data.defer_per_block_dependencies =
                Self::locate_defer_blocks_without_scope(&analysis.meta.template.nodes);
        }

        // 4. Non-local diagnostics
        if self.options.compilation_mode != CompilationMode::Local
            && let Some(non_local) =
                self.get_non_local_diagnostics(node, analysis, scope_is_clean_standalone)
        {
            diagnostics.extend(non_local);
        }

        if !diagnostics.is_empty() {
            return Ok(ResolveResult {
                reexports: None,
                diagnostics: Some(diagnostics),
                data: None,
            });
        }

        Ok(ResolveResult {
            reexports: None,
            diagnostics: None,
            data: Some(data),
        })
    }

    /// Re-extracts external template and stylesheet resources during incremental resource-only
    /// rebuilds.
    pub fn update_resources(
        &self,
        node: &ClassDeclaration,
        analysis: &mut ComponentAnalysisData,
    ) -> Result<(), FatalDiagnosticError> {
        let containing_file = get_source_file(node.node)
            .map_or_else(|| node.source_file_path.clone(), |sf| sf.file_name().to_owned());

        if !analysis.template.declaration.is_inline() {
            let decl = analysis.template.declaration.clone();
            analysis.template = extract_template(
                node,
                decl,
                self.evaluator,
                self.dep_tracker,
                self.resource_loader,
                self.options.extract_template_options(),
                self.options.compilation_mode,
            )?;
            analysis.meta.template = analysis.template.to_r3_template_metadata();
        }

        let mut styles: Vec<String> = Vec::new();
        if let Some(style_urls) = &analysis.style_urls {
            for s_url in style_urls {
                if let Ok(resolved) = self.resource_loader.resolve(&s_url.url, &containing_file) {
                    if self.resource_loader.can_preprocess() {
                        let ctx = crate::resource::ResourceLoaderContext::new(
                            crate::resource::ComponentResourceType::Style,
                            containing_file.clone(),
                            node.name.clone(),
                        );
                        let _ = self.resource_loader.preload(&resolved, &ctx);
                    }
                    if let Ok(style_text) = self.resource_loader.load(&resolved) {
                        styles.push(style_text);
                    }
                }
            }
        }
        if let Some(inline_styles) = &analysis.inline_styles {
            styles.extend(inline_styles.iter().cloned());
        }
        styles.extend(analysis.template.styles().iter().cloned());
        analysis.meta.styles = styles.into_iter().filter(|s| !s.trim().is_empty()).collect();

        if self.options.include_class_metadata {
            let undecorated_extractor = get_directive_undecorated_metadata_extractor(
                self.reflector.as_reflection_host(),
                self.import_tracker,
            );
            let undecorated_err: RefCell<Option<FatalDiagnosticError>> = RefCell::new(None);
            let updated_cm = extract_class_metadata(
                node,
                self.reflector,
                self.options.is_core,
                self.options.annotate_for_closure_compiler,
                |dec| {
                    transform_decorator_resources(
                        dec,
                        &analysis.decorator_fields,
                        &analysis.meta.styles,
                        &analysis.template,
                    )
                },
                |member| match undecorated_extractor(member) {
                    Ok(v) => v,
                    Err(e) => {
                        if undecorated_err.borrow().is_none() {
                            *undecorated_err.borrow_mut() = Some(e);
                        }
                        None
                    }
                },
            )?;
            if let Some(err) = undecorated_err.into_inner() {
                return Err(err);
            }
            analysis.class_metadata = updated_cm;
        }

        Ok(())
    }

    /// Compiles full Ivy definitions (`ɵfac`, `ɵcmp`, `ɵsetClassMetadata`, `ɵsetClassDebugInfo`,
    /// `ngAcceptInputType_*`, and optional HMR initializer).
    pub fn compile_full(
        &self,
        node: &ClassDeclaration,
        analysis: &ComponentAnalysisData,
        resolution: &ComponentResolutionData,
        pool: &mut ConstantPool,
    ) -> Vec<CompileResult> {
        if analysis.template.errors().is_some_and(|e| !e.is_empty()) {
            return Vec::new();
        }

        let fac = compile_ng_factory_def_field(&to_factory_metadata(
            &analysis.meta.directive,
            FactoryTarget::Component,
        ));

        let (def, per_component_deferred_deps, defer) =
            if let Some(pre) = self.precompiled_cache.borrow_mut().remove(node) {
                (pre.def, pre.per_component_deferred_deps, pre.defer)
            } else {
                let mut resolution_mut = resolution.clone();
                let per_component_deferred_deps = self
                    .can_defer_deps()
                    .then(|| self.resolve_all_deferred_dependencies(&mut resolution_mut));

                let defer = Self::compile_defer_blocks(&resolution_mut);
                let foreign_imports = Self::resolve_foreign_component_imports(analysis);

                let mut meta = analysis.meta.clone();
                meta.declarations.clone_from(&resolution_mut.declarations);
                meta.declaration_list_emit_mode = resolution_mut.declaration_list_emit_mode;
                meta.has_directive_dependencies = resolution_mut.has_directive_dependencies;
                meta.defer = defer.clone();
                meta.foreign_imports = foreign_imports;

                let mut binding_parser = make_binding_parser();
                let def = compile_component_from_metadata(&meta, pool, &mut binding_parser);
                (def, per_component_deferred_deps, defer)
            };

        let mut class_meta_data = analysis.class_metadata.clone();
        if let (Some(cm), Some(def_deps)) = (&mut class_meta_data, &per_component_deferred_deps) {
            remove_deferrable_types_from_class_metadata(cm, def_deps);
        }

        let input_transform_fields = compile_input_transform_fields(&analysis.inputs);

        let class_metadata_stmt = class_meta_data.as_ref().map(|cm| {
            compile_component_class_metadata(cm, per_component_deferred_deps.as_deref()).to_stmt()
        });
        let debug_info_stmt = analysis
            .class_debug_info
            .as_ref()
            .map(|di| compile_class_debug_info(di).to_stmt());

        let hmr_initializer = if self.options.enable_hmr {
            let hmr_fac = HmrFactoryOutput {
                initializer: fac.initializer.clone(),
                statements: fac.statements.clone(),
            };
            extract_hmr_metadata(
                node.node,
                self.reflector,
                self.evaluator,
                |p| self.canonical_file_name(p),
                self.options.effective_hmr_root_dirs(),
                &def,
                &hmr_fac,
                &defer,
                class_metadata_stmt.as_ref(),
                debug_info_stmt.as_ref(),
                self.options.compilation_mode == CompilationMode::Local,
            )
            .map(|hmr_meta| compile_hmr_initializer(&hmr_meta).to_stmt())
        } else {
            None
        };

        let deferrable_imports = if self.can_defer_deps() {
            self.deferred_symbol_tracker
                .and_then(|t| t.borrow().get_deferrable_import_decls_for_node(node.node))
        } else {
            None
        };

        compile_results(
            fac,
            def,
            class_metadata_stmt,
            "ɵcmp",
            Some(input_transform_fields),
            deferrable_imports,
            debug_info_stmt,
            hmr_initializer,
        )
    }

    /// Compiles partial linker declarations (`ɵɵngDeclareFactory`, `ɵɵngDeclareComponent`,
    /// `ɵɵngDeclareClassMetadata` / `ɵɵngDeclareClassMetadataAsync`, and `ngAcceptInputType_*`).
    pub fn compile_partial(
        &self,
        node: &ClassDeclaration,
        analysis: &ComponentAnalysisData,
        resolution: &ComponentResolutionData,
    ) -> Vec<CompileResult> {
        if analysis.template.errors().is_some_and(|e| !e.is_empty()) {
            return Vec::new();
        }

        let inline_literal_expr = match &analysis.template.source_mapping {
            SourceMapping::Direct { node: lit_node } => {
                Some(Expression::WrappedNode(WrappedNodeExpr::new(*lit_node)))
            }
            _ => None,
        };

        let template_info = DeclareComponentTemplateInfo {
            content: analysis.template.content.to_string(),
            source_url: analysis.template.declaration.resolved_template_url().to_owned(),
            is_inline: analysis.template.declaration.is_inline(),
            inline_template_literal_expression: inline_literal_expr,
        };

        let mut resolution_mut = resolution.clone();
        let per_component_deferred_deps = self
            .can_defer_deps()
            .then(|| self.resolve_all_deferred_dependencies(&mut resolution_mut));

        let defer = Self::compile_defer_blocks(&resolution_mut);
        let mut meta = analysis.meta.clone();
        meta.declarations.clone_from(&resolution_mut.declarations);
        meta.declaration_list_emit_mode = resolution_mut.declaration_list_emit_mode;
        meta.has_directive_dependencies = resolution_mut.has_directive_dependencies;
        meta.defer = defer.clone();

        let fac = compile_declare_factory(&to_factory_metadata(
            &meta.directive,
            FactoryTarget::Component,
        ));
        let input_transform_fields = compile_input_transform_fields(&analysis.inputs);
        let def = compile_declare_component_from_metadata(
            &meta,
            &analysis.template.parsed,
            &template_info,
        );

        let class_metadata_stmt = analysis.class_metadata.as_ref().map(|cm| {
            compile_component_declare_class_metadata(cm, per_component_deferred_deps.as_deref())
                .to_stmt()
        });

        let hmr_initializer = if self.options.enable_hmr {
            let hmr_fac = HmrFactoryOutput {
                initializer: fac.initializer.clone(),
                statements: fac.statements.clone(),
            };
            extract_hmr_metadata(
                node.node,
                self.reflector,
                self.evaluator,
                |p| self.canonical_file_name(p),
                self.options.effective_hmr_root_dirs(),
                &def,
                &hmr_fac,
                &defer,
                class_metadata_stmt.as_ref(),
                None,
                false,
            )
            .map(|hmr_meta| compile_hmr_initializer(&hmr_meta).to_stmt())
        } else {
            None
        };

        let deferrable_imports = if self.can_defer_deps() {
            self.deferred_symbol_tracker
                .and_then(|t| t.borrow().get_deferrable_import_decls_for_node(node.node))
        } else {
            None
        };

        compile_results(
            fac,
            def,
            class_metadata_stmt,
            "ɵcmp",
            Some(input_transform_fields),
            deferrable_imports,
            None,
            hmr_initializer,
        )
    }

    /// Compiles local-mode Ivy definitions (`ɵfac`, `ɵcmp` with `ɵɵgetComponentDepsFactory`,
    /// `ɵsetClassMetadata`, and `ɵsetClassDebugInfo`).
    pub fn compile_local(
        &self,
        node: &ClassDeclaration,
        analysis: &ComponentAnalysisData,
        resolution: &ComponentResolutionData,
        pool: &mut ConstantPool,
    ) -> Vec<CompileResult> {
        let fac = compile_ng_factory_def_field(&to_factory_metadata(
            &analysis.meta.directive,
            FactoryTarget::Component,
        ));

        let (def, deferrable_types, defer) =
            if let Some(pre) = self.precompiled_cache.borrow_mut().remove(node) {
                (pre.def, pre.per_component_deferred_deps, pre.defer)
            } else {
                let deferrable_types = if self.can_defer_deps() {
                    analysis.explicitly_deferred_types.clone()
                } else {
                    None
                };

                let defer = Self::compile_defer_blocks(resolution);
                let foreign_imports = Self::resolve_foreign_component_imports(analysis);

                let mut meta = analysis.meta.clone();
                meta.declarations.clone_from(&resolution.declarations);
                meta.declaration_list_emit_mode = resolution.declaration_list_emit_mode;
                meta.has_directive_dependencies = resolution.has_directive_dependencies;
                meta.defer = defer.clone();
                meta.foreign_imports = foreign_imports;

                let mut binding_parser = make_binding_parser();
                let def = compile_component_from_metadata(&meta, pool, &mut binding_parser);
                (def, deferrable_types, defer)
            };

        let mut class_meta_data = analysis.class_metadata.clone();
        if let (Some(cm), Some(def_types)) = (&mut class_meta_data, &deferrable_types) {
            remove_deferrable_types_from_class_metadata(cm, def_types);
        }

        let input_transform_fields = compile_input_transform_fields(&analysis.inputs);

        let class_metadata_stmt = class_meta_data.as_ref().map(|cm| {
            compile_component_class_metadata(cm, deferrable_types.as_deref()).to_stmt()
        });
        let debug_info_stmt = analysis
            .class_debug_info
            .as_ref()
            .map(|di| compile_class_debug_info(di).to_stmt());

        let hmr_initializer = if self.options.enable_hmr {
            let hmr_fac = HmrFactoryOutput {
                initializer: fac.initializer.clone(),
                statements: fac.statements.clone(),
            };
            extract_hmr_metadata(
                node.node,
                self.reflector,
                self.evaluator,
                |p| self.canonical_file_name(p),
                self.options.effective_hmr_root_dirs(),
                &def,
                &hmr_fac,
                &defer,
                class_metadata_stmt.as_ref(),
                debug_info_stmt.as_ref(),
                true,
            )
            .map(|hmr_meta| compile_hmr_initializer(&hmr_meta).to_stmt())
        } else {
            None
        };

        let deferrable_imports = if self.can_defer_deps() {
            self.deferred_symbol_tracker
                .and_then(|t| t.borrow().get_deferrable_import_decls_for_node(node.node))
        } else {
            None
        };

        compile_results(
            fac,
            def,
            class_metadata_stmt,
            "ɵcmp",
            Some(input_transform_fields),
            deferrable_imports,
            debug_info_stmt,
            hmr_initializer,
        )
    }

    /// Generates `export default function <Cmp>_UpdateMetadata(...)` for HMR updates.
    pub fn compile_hmr_update_declaration(
        &self,
        node: &ClassDeclaration,
        analysis: &ComponentAnalysisData,
        resolution: &ComponentResolutionData,
    ) -> Option<HmrUpdateDeclaration> {
        if analysis.template.errors().is_some_and(|e| !e.is_empty()) {
            return None;
        }

        let mut pool = ConstantPool::default();
        let defer = Self::compile_defer_blocks(resolution);
        let foreign_imports = Self::resolve_foreign_component_imports(analysis);

        let mut meta = analysis.meta.clone();
        meta.declarations.clone_from(&resolution.declarations);
        meta.declaration_list_emit_mode = resolution.declaration_list_emit_mode;
        meta.has_directive_dependencies = resolution.has_directive_dependencies;
        meta.defer = defer.clone();
        meta.foreign_imports = foreign_imports;

        let fac = compile_ng_factory_def_field(&to_factory_metadata(
            &meta.directive,
            FactoryTarget::Component,
        ));
        let mut binding_parser = make_binding_parser();
        let def = compile_component_from_metadata(&meta, &mut pool, &mut binding_parser);
        let class_metadata_stmt = analysis
            .class_metadata
            .as_ref()
            .map(|cm| compile_component_class_metadata(cm, None).to_stmt());
        let debug_info_stmt = analysis
            .class_debug_info
            .as_ref()
            .map(|di| compile_class_debug_info(di).to_stmt());

        let hmr_meta = if self.options.enable_hmr {
            let hmr_fac = HmrFactoryOutput {
                initializer: fac.initializer.clone(),
                statements: fac.statements.clone(),
            };
            extract_hmr_metadata(
                node.node,
                self.reflector,
                self.evaluator,
                |p| self.canonical_file_name(p),
                self.options.effective_hmr_root_dirs(),
                &def,
                &hmr_fac,
                &defer,
                class_metadata_stmt.as_ref(),
                debug_info_stmt.as_ref(),
                self.options.compilation_mode == CompilationMode::Local,
            )
        } else {
            None
        }?;

        let compiled = compile_results(
            fac,
            def,
            class_metadata_stmt,
            "ɵcmp",
            None,
            None,
            debug_info_stmt,
            None,
        );
        if compiled.is_empty() {
            return None;
        }

        let hmr_defs: Vec<R3HmrDefinition> = compiled
            .into_iter()
            .map(|c| R3HmrDefinition {
                name: c.name,
                initializer: c.initializer,
                statements: c.statements,
            })
            .collect();

        Some(get_hmr_update_declaration(
            &hmr_defs,
            &pool.statements,
            &hmr_meta,
            node,
        ))
    }

    // ========================================================================
    // Internal scope, binder, defer, cycle, and validation helpers
    // ========================================================================

    fn resolve_component_dependencies(
        &self,
        node: &ClassDeclaration,
        context: P<SourceFile>,
        analysis: &ComponentAnalysisData,
        scope: &ComponentScope,
        diagnostics: &mut Vec<NgDiagnostic>,
    ) -> ResolvedComponentDeps {
        if let ComponentScope::NgModule(mod_scope) = scope
            && let Some(mod_sf) = get_source_file(mod_scope.ng_module.node)
            && context.file_name() != mod_sf.file_name()
            && let Some(tracker) = self.local_compilation_extra_imports_tracker
        {
            tracker
                .borrow_mut()
                .mark_file_for_extra_import_generation(context);
        }

        if let Some((_, cached_deps, overlap_diag, _, _)) =
            self.preresolved_deps_cache.borrow_mut().remove(node)
        {
            if let Some(diag) = overlap_diag {
                diagnostics.push(diag);
            }
            return cached_deps;
        }

        let (resolved_deps, overlap_diag) = compute_component_dependencies_pure(
            node,
            analysis.meta.directive.is_standalone,
            self.options.enable_hmr,
            analysis.raw_deferred_imports,
            analysis.foreign_imports.as_deref(),
            std::sync::Arc::clone(&analysis.meta.template.nodes),
            scope,
        );
        if let Some(diag) = overlap_diag {
            diagnostics.push(diag);
        }
        resolved_deps
    }

    fn component_dependencies_to_declarations(
        &self,
        node: &ClassDeclaration,
        context: P<SourceFile>,
        all_dependencies: &[AnyScopeDep],
        whole_template_used: &IndexSet<ClassDeclaration>,
        pipes: &IndexMap<String, PipeMeta>,
    ) -> Result<ComponentDeclarations, FatalDiagnosticError> {
        Self::compute_declarations_with_emitter(
            self.ref_emitter,
            node,
            context,
            all_dependencies,
            whole_template_used,
            pipes,
        )
    }

    fn compute_declarations_with_emitter(
        ref_emitter: &ReferenceEmitter<'_>,
        node: &ClassDeclaration,
        context: P<SourceFile>,
        all_dependencies: &[AnyScopeDep],
        whole_template_used: &IndexSet<ClassDeclaration>,
        pipes: &IndexMap<String, PipeMeta>,
    ) -> Result<ComponentDeclarations, FatalDiagnosticError> {
        let mut declarations: ComponentDeclarations = IndexMap::new();

        for dep in all_dependencies {
            if declarations.contains_key(&dep.ref_().node) {
                continue;
            }
            match dep {
                AnyScopeDep::Directive(d) => {
                    if !whole_template_used.contains(&d.r#ref.node)
                        || d.match_source != MatchSource::Selector
                    {
                        continue;
                    }
                    let Some(selector) = d.selector.clone() else {
                        continue;
                    };
                    let emitted =
                        ref_emitter.emit(&d.r#ref.to_erased(), context, ImportFlags::None);
                    let emitted = assert_successful_reference_emit(
                        emitted,
                        node.name_node,
                        if d.is_component {
                            "component"
                        } else {
                            "directive"
                        },
                    )?;
                    declarations.insert(
                        d.r#ref.node.clone(),
                        AnyUsedType::Directive(UsedDirective {
                            meta: R3DirectiveDependencyMetadata {
                                r#type: emitted.expression,
                                selector,
                                inputs: d.inputs.property_names(),
                                outputs: d.outputs.property_names(),
                                export_as: d.export_as.clone(),
                                is_component: d.is_component,
                            },
                            r#ref: d.r#ref.clone(),
                            imported_file: emitted.imported_file,
                        }),
                    );
                }
                AnyScopeDep::NgModule(m) => {
                    let emitted =
                        ref_emitter.emit(&m.r#ref.to_erased(), context, ImportFlags::None);
                    let emitted =
                        assert_successful_reference_emit(emitted, node.name_node, "NgModule")?;
                    declarations.insert(
                        m.r#ref.node.clone(),
                        AnyUsedType::NgModule(UsedNgModule {
                            meta: R3NgModuleDependencyMetadata {
                                r#type: emitted.expression,
                            },
                            imported_file: emitted.imported_file,
                        }),
                    );
                }
                AnyScopeDep::Pipe(_) => {}
            }
        }

        for (local_name, pipe_meta) in pipes {
            if !whole_template_used.contains(&pipe_meta.r#ref.node)
                || declarations.contains_key(&pipe_meta.r#ref.node)
            {
                continue;
            }
            let emitted = ref_emitter.emit(
                &pipe_meta.r#ref.to_erased(),
                context,
                ImportFlags::None,
            );
            let emitted = assert_successful_reference_emit(emitted, node.name_node, "pipe")?;
            declarations.insert(
                pipe_meta.r#ref.node.clone(),
                AnyUsedType::Pipe(UsedPipe {
                    meta: R3PipeDependencyMetadata {
                        r#type: emitted.expression,
                        name: local_name.clone(),
                    },
                    r#ref: pipe_meta.r#ref.clone(),
                    imported_file: emitted.imported_file,
                }),
            );
        }

        Ok(declarations)
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_dependency_cycles(
        &self,
        node: &ClassDeclaration,
        context: P<SourceFile>,
        scope: &ComponentScope,
        data: &mut ComponentResolutionData,
        analysis: &ComponentAnalysisData,
        declarations: &ComponentDeclarations,
        eagerly_used: &IndexSet<ClassDeclaration>,
        symbol: &ComponentSymbol,
    ) -> Result<(), FatalDiagnosticError> {
        let eager_declarations: Vec<AnyUsedType> = declarations
            .values()
            .filter(|decl| {
                decl.kind() == R3TemplateDependencyKind::NgModule
                    || decl
                        .class_ref()
                        .is_some_and(|r| eagerly_used.contains(&r.node))
            })
            .cloned()
            .collect();

        let mut cycles_from_directives: Vec<(UsedDirective, Cycle<'_>)> = Vec::new();
        let mut cycles_from_pipes: Vec<(UsedPipe, Cycle<'_>)> = Vec::new();

        if !analysis.meta.directive.is_standalone {
            for used_dep in &eager_declarations {
                if let Some(cycle) = self.check_for_cyclic_import(
                    used_dep.imported_file(),
                    used_dep.type_expr(),
                    context,
                ) {
                    match used_dep {
                        AnyUsedType::Directive(d) => {
                            cycles_from_directives.push((d.clone(), cycle));
                        }
                        AnyUsedType::Pipe(p) => {
                            cycles_from_pipes.push((p.clone(), cycle));
                        }
                        AnyUsedType::NgModule(_) => {}
                    }
                }
            }
        }

        let standalone_import_may_be_forward_declared = analysis
            .resolved_imports
            .as_ref()
            .is_some_and(|imps| imps.iter().any(|r| r.synthetic));

        let cycle_detected =
            !cycles_from_directives.is_empty() || !cycles_from_pipes.is_empty();

        if !cycle_detected {
            for decl in &eager_declarations {
                self.maybe_record_synthetic_import(
                    decl.imported_file(),
                    decl.type_expr(),
                    context,
                );
            }

            let declaration_is_forward_declared = eager_declarations
                .iter()
                .any(|decl| is_expression_forward_reference(decl.type_expr(), node.name_node, context));

            if self.options.compilation_mode != CompilationMode::Local
                && (declaration_is_forward_declared || standalone_import_may_be_forward_declared)
            {
                data.declaration_list_emit_mode = DeclarationListEmitMode::Closure;
            }

            if self.options.compilation_mode == CompilationMode::Local
                && let Some(tracker) = self.local_compilation_extra_imports_tracker
            {
                let mut tracker_mut = tracker.borrow_mut();
                for decl in &eager_declarations {
                    if let Expression::External(ExternalExpr { value, .. }) = decl.type_expr()
                        && let Some(mod_name) = &value.module_name
                    {
                        tracker_mut.add_import_for_file(context, mod_name.clone());
                    }
                }
            }

            data.declarations = eager_declarations
                .into_iter()
                .map(AnyUsedType::into_r3_dependency)
                .collect();
        } else if self.options.cycle_handling_strategy == CycleHandlingStrategy::UseRemoteScoping {
            let remote_dirs: Vec<Reference> = eager_declarations
                .iter()
                .filter_map(|d| match d {
                    AnyUsedType::Directive(dir) => Some(dir.r#ref.to_erased()),
                    _ => None,
                })
                .collect();
            let remote_pipes: Vec<Reference> = eager_declarations
                .iter()
                .filter_map(|d| match d {
                    AnyUsedType::Pipe(p) => Some(p.r#ref.to_erased()),
                    _ => None,
                })
                .collect();

            self.scope_registry.set_component_remote_scope(
                node.clone(),
                remote_dirs,
                remote_pipes,
            );
            symbol.set_remotely_scoped(true);

            if let (Some(updater), ComponentScope::NgModule(mod_scope)) =
                (self.semantic_dep_graph_updater, scope)
            {
                let mut updater_mut = updater.borrow_mut();
                let mod_sym = updater_mut.get_symbol(mod_scope.ng_module.clone());
                let cmp_sym = updater_mut.get_symbol(node.clone());
                if let Some(ng_mod_sym) = mod_sym.downcast_ref::<NgModuleSymbol>() {
                    ng_mod_sym.add_remotely_scoped_component(
                        cmp_sym,
                        symbol.used_directives(),
                        symbol.used_pipes(),
                    );
                }
            }
        } else {
            let mut related = Vec::new();
            for (dir, cycle) in &cycles_from_directives {
                related.push(make_cyclic_import_info(
                    &dir.r#ref,
                    if dir.meta.is_component {
                        "component"
                    } else {
                        "directive"
                    },
                    cycle,
                ));
            }
            for (pipe, cycle) in &cycles_from_pipes {
                related.push(make_cyclic_import_info(&pipe.r#ref, "pipe", cycle));
            }
            return Err(FatalDiagnosticError::with_related_information(
                ErrorCode::ImportCycleDetected,
                node.node,
                "One or more import cycles would need to be created to compile this component, \
                 which is not supported by the current compiler configuration.",
                related,
            ));
        }

        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn resolve_defer_blocks(
        &self,
        component_class_decl: &ClassDeclaration,
        defer_blocks: &[ResolvedDeferBlockDeps],
        deferrable_decls: &ComponentDeclarations,
        resolution_data: &mut ComponentResolutionData,
        analysis_data: &ComponentAnalysisData,
        eagerly_used_decls: &mut IndexSet<ClassDeclaration>,
        diagnostics: &mut Vec<NgDiagnostic>,
    ) {
        let mut all_deferred_decls: IndexSet<ClassDeclaration> = IndexSet::new();
        let has_block_specific = analysis_data.resolved_deferred_imports_by_block.is_some();

        for ResolvedDeferBlockDeps {
            block: defer_block,
            used_directives,
            used_pipes,
        } in defer_blocks
        {

            let mut deps: Vec<DeferredComponentDependency> = Vec::new();
            let block_name = defer_block.defined_name.as_deref();

            if has_block_specific {
                let diag_node = analysis_data
                    .raw_deferred_imports
                    .unwrap_or(component_class_decl.node);
                let Some(b_name) = block_name else {
                    diagnostics.push(make_diagnostic(
                        ErrorCode::DeferBlockMissingNameParameter,
                        diag_node,
                        "@defer block must specify a 'name' parameter (e.g. '@defer (name blockName)') when 'deferredImports' is defined.",
                        None,
                    ));
                    resolution_data
                        .defer_per_block_dependencies
                        .push((defer_block.clone(), deps));
                    continue;
                };

                let Some(block_imports) = analysis_data
                    .resolved_deferred_imports_by_block
                    .as_ref()
                    .and_then(|m| m.get(b_name))
                else {
                    diagnostics.push(make_diagnostic(
                        ErrorCode::DeferBlockUnknownNameParameter,
                        diag_node,
                        format!(
                            "The 'name' parameter references block '{b_name}' which is missing from '@Component.deferredImports'."
                        ),
                        None,
                    ));
                    resolution_data
                        .defer_per_block_dependencies
                        .push((defer_block.clone(), deps));
                    continue;
                };

                let block_imports_set: IndexSet<ClassDeclaration> =
                    block_imports.iter().map(|r| r.node.clone()).collect();

                for decl in deferrable_decls.values() {
                    match decl {
                        AnyUsedType::NgModule(_) => {}
                        AnyUsedType::Directive(d) => {
                            if !block_imports_set.contains(&d.r#ref.node)
                                || !used_directives.contains(&d.r#ref.node)
                            {
                                continue;
                            }
                            deps.push(DeferredComponentDependency {
                                dep: R3DeferPerBlockDependency {
                                    type_reference: d.meta.r#type.clone(),
                                    symbol_name: d.r#ref.node.name.clone(),
                                    is_deferrable: false,
                                    import_path: None,
                                    is_default_import: false,
                                },
                                declaration: Some(d.r#ref.clone()),
                            });
                            all_deferred_decls.insert(d.r#ref.node.clone());
                        }
                        AnyUsedType::Pipe(p) => {
                            if !block_imports_set.contains(&p.r#ref.node)
                                || !used_pipes.contains(&p.meta.name)
                            {
                                continue;
                            }
                            deps.push(DeferredComponentDependency {
                                dep: R3DeferPerBlockDependency {
                                    type_reference: p.meta.r#type.clone(),
                                    symbol_name: p.r#ref.node.name.clone(),
                                    is_deferrable: false,
                                    import_path: None,
                                    is_default_import: false,
                                },
                                declaration: Some(p.r#ref.clone()),
                            });
                            all_deferred_decls.insert(p.r#ref.node.clone());
                        }
                    }
                }
            } else {
                if block_name.is_some() {
                    diagnostics.push(make_diagnostic(
                        ErrorCode::DeferBlockInvalidNameParameter,
                        analysis_data
                            .raw_deferred_imports
                            .unwrap_or(component_class_decl.node),
                        "The 'name' parameter can only be used when '@Component.deferredImports' is defined.",
                        None,
                    ));
                    resolution_data
                        .defer_per_block_dependencies
                        .push((defer_block.clone(), deps));
                    continue;
                }

                for decl in deferrable_decls.values() {
                    match decl {
                        AnyUsedType::NgModule(_) => {}
                        AnyUsedType::Directive(d) => {
                            if !used_directives.contains(&d.r#ref.node) {
                                continue;
                            }
                            deps.push(DeferredComponentDependency {
                                dep: R3DeferPerBlockDependency {
                                    type_reference: d.meta.r#type.clone(),
                                    symbol_name: d.r#ref.node.name.clone(),
                                    is_deferrable: false,
                                    import_path: None,
                                    is_default_import: false,
                                },
                                declaration: Some(d.r#ref.clone()),
                            });
                            all_deferred_decls.insert(d.r#ref.node.clone());
                        }
                        AnyUsedType::Pipe(p) => {
                            if !used_pipes.contains(&p.meta.name) {
                                continue;
                            }
                            deps.push(DeferredComponentDependency {
                                dep: R3DeferPerBlockDependency {
                                    type_reference: p.meta.r#type.clone(),
                                    symbol_name: p.r#ref.node.name.clone(),
                                    is_deferrable: false,
                                    import_path: None,
                                    is_default_import: false,
                                },
                                declaration: Some(p.r#ref.clone()),
                            });
                            all_deferred_decls.insert(p.r#ref.node.clone());
                        }
                    }
                }
            }

            resolution_data
                .defer_per_block_dependencies
                .push((defer_block.clone(), deps));
        }

        if analysis_data.meta.directive.is_standalone {
            if let Some(raw_imps) = analysis_data.raw_imports
                && is_array_literal_expression(raw_imps)
            {
                for &elem in raw_imps.as_array_literal_expression().elements().nodes() {
                    self.register_deferrable_candidate(
                        component_class_decl,
                        elem,
                        false,
                        &all_deferred_decls,
                        eagerly_used_decls,
                        resolution_data,
                    );
                }
            }
            if let Some(raw_def_imps) = analysis_data.raw_deferred_imports {
                if is_array_literal_expression(raw_def_imps) {
                    for &elem in raw_def_imps
                        .as_array_literal_expression()
                        .elements()
                        .nodes()
                    {
                        self.register_deferrable_candidate(
                            component_class_decl,
                            elem,
                            true,
                            &all_deferred_decls,
                            eagerly_used_decls,
                            resolution_data,
                        );
                    }
                } else if is_object_literal_expression(raw_def_imps) {
                    for &prop in raw_def_imps
                        .as_object_literal_expression()
                        .properties()
                        .nodes()
                    {
                        if is_property_assignment(prop) {
                            let init = prop.as_property_assignment().initializer();
                            if is_array_literal_expression(init) {
                                for &elem in init.as_array_literal_expression().elements().nodes() {
                                    self.register_deferrable_candidate(
                                        component_class_decl,
                                        elem,
                                        true,
                                        &all_deferred_decls,
                                        eagerly_used_decls,
                                        resolution_data,
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }

        for decl in deferrable_decls.values() {
            if let Some(cls_ref) = decl.class_ref()
                && !all_deferred_decls.contains(&cls_ref.node)
            {
                eagerly_used_decls.insert(cls_ref.node.clone());
            }
        }
    }

    fn register_deferrable_candidate(
        &self,
        component_class_decl: &ClassDeclaration,
        element: P<Node>,
        is_deferred_import: bool,
        all_deferred_decls: &IndexSet<ClassDeclaration>,
        eagerly_used_decls: &IndexSet<ClassDeclaration>,
        resolution_data: &mut ComponentResolutionData,
    ) {
        let ident = try_unwrap_forward_ref(element, self.reflector.as_reflection_host())
            .unwrap_or(element);
        if !is_identifier(ident) {
            return;
        }
        let Some(imp) = self.reflector.get_import_of_identifier(ident) else {
            return;
        };
        let Some(decl) = self.reflector.get_declaration_of_identifier(ident) else {
            return;
        };
        let Some(cls) = ClassDeclaration::try_from_node(decl.node) else {
            return;
        };

        if !all_deferred_decls.contains(&cls) || eagerly_used_decls.contains(&cls) {
            return;
        }

        let ref_ = Reference::new(cls.clone());
        let dir_meta = self.meta_reader.get_directive_metadata(&ref_);
        if let Some(dm) = &dir_meta
            && !dm.is_standalone
        {
            return;
        }
        let pipe_meta = self.meta_reader.get_pipe_metadata(&ref_);
        if let Some(pm) = &pipe_meta
            && !pm.is_standalone
        {
            return;
        }
        if dir_meta.is_none() && pipe_meta.is_none() {
            return;
        }

        resolution_data
            .deferrable_decl_to_import_decl
            .insert(cls, imp.clone());

        if let Some(tracker) = self.deferred_symbol_tracker {
            tracker.borrow_mut().mark_as_deferrable_candidate(
                ident,
                imp.node,
                component_class_decl,
                is_deferred_import,
            );
        }
    }

    fn resolve_all_deferred_dependencies(
        &self,
        resolution: &mut ComponentResolutionData,
    ) -> Vec<R3DeferPerComponentDependency> {
        let mut seen_deps: IndexSet<ClassDeclaration> = IndexSet::new();
        let mut deferrable_types: Vec<R3DeferPerComponentDependency> = Vec::new();

        for (_, deps) in &mut resolution.defer_per_block_dependencies {
            for defer_block_dep in deps {
                let Some(decl_ref) = &defer_block_dep.declaration else {
                    continue;
                };
                let cls_node = &decl_ref.node;
                let Some(import_info) = resolution.deferrable_decl_to_import_decl.get(cls_node)
                else {
                    continue;
                };
                let can_defer = self
                    .deferred_symbol_tracker
                    .is_some_and(|t| t.borrow().can_defer(import_info.node));
                if can_defer {
                    defer_block_dep.dep.is_deferrable = true;
                    defer_block_dep.dep.symbol_name = import_info.name.clone();
                    defer_block_dep.dep.import_path = Some(import_info.from.clone());
                    defer_block_dep.dep.is_default_import = is_default_import(import_info.node);

                    if seen_deps.insert(cls_node.clone()) {
                        deferrable_types.push(R3DeferPerComponentDependency {
                            symbol_name: import_info.name.clone(),
                            import_path: import_info.from.clone(),
                            is_default_import: defer_block_dep.dep.is_default_import,
                        });
                    }
                }
            }
        }

        deferrable_types
    }

    fn collect_explicitly_deferred_symbols(
        &self,
        decl: &ClassDeclaration,
        raw_deferred_imports: P<Node>,
    ) -> Vec<R3DeferPerComponentDependency> {
        let mut out = Vec::new();
        for &element in raw_deferred_imports
            .as_array_literal_expression()
            .elements()
            .nodes()
        {
            let ident = try_unwrap_forward_ref(element, self.reflector.as_reflection_host())
                .unwrap_or(element);
            if !is_identifier(ident) {
                continue;
            }
            let Some(imp) = self.reflector.get_import_of_identifier(ident) else {
                continue;
            };
            out.push(R3DeferPerComponentDependency {
                symbol_name: imp.name,
                import_path: imp.from,
                is_default_import: is_default_import(imp.node),
            });
            if let Some(tracker) = self.deferred_symbol_tracker {
                tracker
                    .borrow_mut()
                    .mark_as_deferrable_candidate(ident, imp.node, decl, true);
            }
        }
        out
    }

    fn get_non_local_diagnostics(
        &self,
        node: &ClassDeclaration,
        analysis: &ComponentAnalysisData,
        scope_is_clean_standalone: bool,
    ) -> Option<Vec<NgDiagnostic>> {
        let mut diagnostics: Vec<NgDiagnostic> = Vec::new();

        if !scope_is_clean_standalone {
            if let (Some(resolved_imps), Some(raw_imps)) =
                (&analysis.resolved_imports, analysis.raw_imports)
            {
                diagnostics.extend(validate_standalone_imports(
                    resolved_imps,
                    Some(raw_imps),
                    self.meta_reader,
                    self.scope_reader,
                    false,
                ));
            }

            if let (Some(resolved_def_imps), Some(raw_def_imps)) = (
                &analysis.resolved_deferred_imports,
                analysis.raw_deferred_imports,
            ) {
                diagnostics.extend(validate_standalone_imports(
                    resolved_def_imps,
                    Some(raw_def_imps),
                    self.meta_reader,
                    self.scope_reader,
                    true,
                ));
            }
        }

        if let (Some(prov_req), Some(Expression::WrappedNode(wrapped))) = (
            &analysis.providers_requiring_factory,
            &analysis.meta.directive.providers,
        ) && let Some(ts_node) = unwrap_ts_node_from_wrapped(&wrapped.node)
        {
            diagnostics.extend(get_provider_diagnostics(
                prov_req,
                ts_node,
                self.injectable_registry,
            ));
        }

        if let (Some(vp_req), Some(Expression::WrappedNode(wrapped))) = (
            &analysis.view_providers_requiring_factory,
            &analysis.meta.view_providers,
        ) && let Some(ts_node) = unwrap_ts_node_from_wrapped(&wrapped.node)
        {
            diagnostics.extend(get_provider_diagnostics(
                vp_req,
                ts_node,
                self.injectable_registry,
            ));
        }

        if let Some(dir_diags) = get_directive_diagnostics(
            node,
            self.injectable_registry,
            self.evaluator,
            self.reflector,
            self.scope_registry,
            self.options.strict_ctor_deps,
            "Component",
        ) {
            diagnostics.extend(dir_diags);
        }

        if let (Some(hd), Some(raw_hd)) = (&analysis.host_directives, analysis.raw_host_directives)
        {
            diagnostics.extend(validate_host_directives(raw_hd, hd, self.meta_reader));
        }

        (!diagnostics.is_empty()).then_some(diagnostics)
    }

    fn locate_defer_blocks_without_scope(
        nodes: &[ngrs_compiler::render3::r3_ast::Node],
    ) -> Vec<(DeferredBlock, Vec<DeferredComponentDependency>)> {
        let binder = R3TargetBinder::<DirectiveMeta>::new(None, None);
        let bound = binder.bind(Target::from_template(nodes.to_vec()));
        bound
            .get_defer_blocks()
            .iter()
            .map(|b| (b.clone(), Vec::new()))
            .collect()
    }

    fn check_for_cyclic_import(
        &self,
        imported_file: ImportedFile,
        expr: &Expression,
        origin: P<SourceFile>,
    ) -> Option<Cycle<'a>> {
        let imported = resolve_imported_file(self.module_resolver, imported_file, expr, origin)?;
        self.cycle_analyzer.would_create_cycle(origin, imported)
    }

    fn maybe_record_synthetic_import(
        &self,
        imported_file: ImportedFile,
        expr: &Expression,
        origin: P<SourceFile>,
    ) {
        if let Some(imported) =
            resolve_imported_file(self.module_resolver, imported_file, expr, origin)
        {
            self.cycle_analyzer.record_synthetic_import(origin, imported);
        }
    }

    fn resolve_foreign_component_imports(
        analysis: &ComponentAnalysisData,
    ) -> Option<Vec<R3ForeignComponentMetadata>> {
        let foreign_imports = analysis
            .foreign_imports
            .as_deref()
            .filter(|f| !f.is_empty())?;
        Some(
            foreign_imports
                .iter()
                .map(|fm| R3ForeignComponentMetadata {
                    name: fm.name.clone(),
                    component: Expression::WrappedNode(WrappedNodeExpr::new(fm.raw_expression)),
                })
                .collect(),
        )
    }

    fn compile_defer_blocks(resolution: &ComponentResolutionData) -> R3ComponentDeferMetadata {
        match resolution.defer_block_deps_emit_mode {
            DeferBlockDepsEmitMode::PerBlock => {
                let blocks = resolution
                    .defer_per_block_dependencies
                    .iter()
                    .map(|(block, deps)| {
                        let fn_expr = if deps.is_empty() {
                            None
                        } else {
                            let r3_deps: Vec<R3DeferPerBlockDependency> =
                                deps.iter().map(|d| d.dep.clone()).collect();
                            Some(Expression::ArrowFunction(compile_defer_resolver_function(
                                &R3DeferResolverFunctionMetadata::PerBlock {
                                    dependencies: r3_deps,
                                },
                            )))
                        };
                        (block.clone(), fn_expr)
                    })
                    .collect();
                R3ComponentDeferMetadata::PerBlock { blocks }
            }
            DeferBlockDepsEmitMode::PerComponent => {
                let dependencies_fn = if resolution.defer_per_component_dependencies.is_empty() {
                    None
                } else {
                    Some(Expression::ArrowFunction(compile_defer_resolver_function(
                        &R3DeferResolverFunctionMetadata::PerComponent {
                            dependencies: resolution.defer_per_component_dependencies.clone(),
                        },
                    )))
                };
                R3ComponentDeferMetadata::PerComponent { dependencies_fn }
            }
        }
    }
}

struct ResolvedDeferBlockDeps {
    block: DeferredBlock,
    used_directives: IndexSet<ClassDeclaration>,
    used_pipes: IndexSet<String>,
}

struct ResolvedComponentDeps {
    all_dependencies: Vec<AnyScopeDep>,
    eagerly_used: IndexSet<ClassDeclaration>,
    whole_template_used: IndexSet<ClassDeclaration>,
    template_used_directives: rustc_hash::FxHashSet<ClassDeclaration>,
    template_used_pipes: Vec<String>,
    defer_blocks: Vec<ResolvedDeferBlockDeps>,
    pipes: IndexMap<String, PipeMeta>,
}

fn compute_component_dependencies_pure(
    node: &ClassDeclaration,
    is_standalone: bool,
    enable_hmr: bool,
    raw_deferred_imports: Option<P<Node>>,
    foreign_imports: Option<&[crate::metadata::ForeignComponentMeta]>,
    template_nodes: std::sync::Arc<[ngrs_compiler::render3::r3_ast::Node]>,
    scope: &ComponentScope,
) -> (ResolvedComponentDeps, Option<NgDiagnostic>) {
    let mut pipes: IndexMap<String, PipeMeta> = IndexMap::new();
    let mut dependencies: Vec<AnyScopeDep> = Vec::new();
    let mut explicitly_deferred: Vec<AnyScopeDep> = Vec::new();

    match scope {
        ComponentScope::NgModule(mod_scope) => {
            for dep in &mod_scope.compilation.dependencies {
                match dep {
                    crate::scope::ScopeDependency::Directive(d) => {
                        dependencies.push(AnyScopeDep::Directive(std::sync::Arc::clone(d)));
                    }
                    crate::scope::ScopeDependency::Pipe(p) => {
                        if let Some(name) = &p.name {
                            pipes.insert(name.clone(), (**p).clone());
                        }
                        dependencies.push(AnyScopeDep::Pipe(std::sync::Arc::clone(p)));
                    }
                }
            }
        }
        ComponentScope::Standalone(st_scope) => {
            for dep in &st_scope.dependencies {
                match dep {
                    StandaloneScopeDependency::Directive(d) => {
                        dependencies.push(AnyScopeDep::Directive(std::sync::Arc::clone(d)));
                    }
                    StandaloneScopeDependency::Pipe(p) => {
                        if let Some(name) = &p.name {
                            pipes.insert(name.clone(), (**p).clone());
                        }
                        dependencies.push(AnyScopeDep::Pipe(std::sync::Arc::clone(p)));
                    }
                    StandaloneScopeDependency::NgModule(m) => {
                        dependencies.push(AnyScopeDep::NgModule(std::sync::Arc::clone(m)));
                    }
                }
            }
            for dep in &st_scope.deferred_dependencies {
                match dep {
                    crate::scope::ScopeDependency::Directive(d) => {
                        explicitly_deferred.push(AnyScopeDep::Directive(std::sync::Arc::clone(d)));
                    }
                    crate::scope::ScopeDependency::Pipe(p) => {
                        explicitly_deferred.push(AnyScopeDep::Pipe(std::sync::Arc::clone(p)));
                    }
                }
            }
        }
    }

    let overlap_diag = if is_standalone
        && let Some(raw_def_imps) = raw_deferred_imports
        && !explicitly_deferred.is_empty()
    {
        validate_no_import_overlap(&dependencies, &explicitly_deferred, raw_def_imps)
    } else {
        None
    };

    let scope_matcher = create_matcher_from_scope(scope);
    let t2_foreign_matcher = create_t2_foreign_component_matcher(foreign_imports);
    let binder = R3TargetBinder::new(Some(&scope_matcher), t2_foreign_matcher.as_ref());

    let mut defer_matcher_opt: Option<SelectorMatcher<Vec<DirectiveMeta>>> = None;
    let mut deferred_combined: Option<Vec<AnyScopeDep>> = None;

    if !explicitly_deferred.is_empty() {
        let mut combined = explicitly_deferred;
        combined.extend(dependencies.iter().cloned());

        let mut defer_matcher: SelectorMatcher<Vec<DirectiveMeta>> = SelectorMatcher::new();
        for dep in &combined {
            match dep {
                AnyScopeDep::Pipe(p) => {
                    if let Some(name) = &p.name {
                        pipes.insert(name.clone(), (**p).clone());
                    }
                }
                AnyScopeDep::Directive(d) => {
                    if let Some(sel) = &d.selector
                        && let Ok(parsed) = CssSelector::parse(sel)
                    {
                        defer_matcher.add_selectables(&parsed, vec![(**d).clone()]);
                    }
                }
                AnyScopeDep::NgModule(_) => {}
            }
        }
        defer_matcher_opt = Some(defer_matcher);
        deferred_combined = Some(combined);
    }

    let bound = binder.bind(Target::from_template(template_nodes));

    let defer_block_binder = match &defer_matcher_opt {
        Some(dm) => R3TargetBinder::new(Some(dm), None),
        None => R3TargetBinder::new(Some(&scope_matcher), t2_foreign_matcher.as_ref()),
    };

    let mut eagerly_used: IndexSet<ClassDeclaration> = IndexSet::new();
    if enable_hmr {
        for dep in &dependencies {
            if dep.ref_().node != *node {
                eagerly_used.insert(dep.ref_().node.clone());
            } else if bound
                .get_eagerly_used_directives()
                .iter()
                .any(|curr| curr.r#ref.node == *node)
            {
                eagerly_used.insert(node.clone());
            }
        }
    } else {
        for dir in bound.get_eagerly_used_directives() {
            eagerly_used.insert(dir.r#ref.node.clone());
        }
        for pipe_name in bound.get_eagerly_used_pipes() {
            if let Some(pipe_meta) = pipes.get(&pipe_name) {
                eagerly_used.insert(pipe_meta.r#ref.node.clone());
            }
        }
    }

    let mut template_used_directives: rustc_hash::FxHashSet<ClassDeclaration> =
        rustc_hash::FxHashSet::default();
    let mut template_used_pipes_set: IndexSet<String> = IndexSet::new();
    for dir in bound.get_used_directives() {
        if dir.match_source == MatchSource::Selector {
            template_used_directives.insert(dir.r#ref.node.clone());
        }
    }
    for pipe_name in bound.get_used_pipes() {
        if pipes.contains_key(&pipe_name) {
            template_used_pipes_set.insert(pipe_name);
        }
    }

    let mut whole_template_used = eagerly_used.clone();
    let raw_defer_blocks = bound.get_defer_blocks();
    let mut defer_blocks: Vec<ResolvedDeferBlockDeps> = Vec::with_capacity(raw_defer_blocks.len());
    for defer_block in raw_defer_blocks {
        let block_bound =
            defer_block_binder.bind(Target::from_template(defer_block.children.clone()));
        for dir in block_bound.get_used_directives() {
            whole_template_used.insert(dir.r#ref.node.clone());
            if dir.match_source == MatchSource::Selector {
                template_used_directives.insert(dir.r#ref.node.clone());
            }
        }
        for pipe_name in block_bound.get_used_pipes() {
            if let Some(pipe_meta) = pipes.get(&pipe_name) {
                whole_template_used.insert(pipe_meta.r#ref.node.clone());
                template_used_pipes_set.insert(pipe_name);
            }
        }
        let used_directives: IndexSet<ClassDeclaration> = block_bound
            .get_eagerly_used_directives()
            .into_iter()
            .map(|d| d.r#ref.node)
            .collect();
        let used_pipes: IndexSet<String> =
            block_bound.get_eagerly_used_pipes().into_iter().collect();
        defer_blocks.push(ResolvedDeferBlockDeps {
            block: defer_block.clone(),
            used_directives,
            used_pipes,
        });
    }

    let all_dependencies = deferred_combined.unwrap_or(dependencies);

    (
        ResolvedComponentDeps {
            all_dependencies,
            eagerly_used,
            whole_template_used,
            template_used_directives,
            template_used_pipes: template_used_pipes_set.into_iter().collect(),
            defer_blocks,
            pipes,
        },
        overlap_diag,
    )
}

fn create_matcher_from_scope(scope: &ComponentScope) -> SelectorMatcher<Vec<DirectiveMeta>> {
    let mut matcher = SelectorMatcher::new();
    match scope {
        ComponentScope::NgModule(mod_scope) => {
            for dep in &mod_scope.compilation.dependencies {
                if let crate::scope::ScopeDependency::Directive(d) = dep
                    && let Some(sel) = &d.selector
                    && let Ok(parsed) = CssSelector::parse(sel)
                {
                    matcher.add_selectables(&parsed, vec![(**d).clone()]);
                }
            }
        }
        ComponentScope::Standalone(st_scope) => {
            for dep in &st_scope.dependencies {
                if let StandaloneScopeDependency::Directive(d) = dep
                    && let Some(sel) = &d.selector
                    && let Ok(parsed) = CssSelector::parse(sel)
                {
                    matcher.add_selectables(&parsed, vec![(**d).clone()]);
                }
            }
        }
    }
    matcher
}

pub(crate) fn remove_deferrable_types_from_class_metadata(
    class_metadata: &mut ngrs_compiler::render3::r3_class_metadata_compiler::R3ClassMetadata,
    deferrable_types: &[R3DeferPerComponentDependency],
) {
    if deferrable_types.is_empty() {
        return;
    }
    if let Expression::WrappedNode(wrapped) = &class_metadata.decorators
        && let Some(ts_node) = unwrap_ts_node_from_wrapped(&wrapped.node)
    {
        let deferrable_symbols: IndexSet<String> = deferrable_types
            .iter()
            .map(|t| t.symbol_name.clone())
            .collect();
        let rewritten = remove_identifier_references(ts_node, &deferrable_symbols);
        class_metadata.decorators = Expression::WrappedNode(WrappedNodeExpr::new(rewritten));
    }
}

fn validate_no_import_overlap(
    eager_deps: &[AnyScopeDep],
    deferred_deps: &[AnyScopeDep],
    raw_deferred_imports: P<Node>,
) -> Option<NgDiagnostic> {
    let eager_set: IndexSet<ClassDeclaration> =
        eager_deps.iter().map(|d| d.ref_().node.clone()).collect();
    for deferred_dep in deferred_deps {
        let def_ref = deferred_dep.ref_();
        if eager_set.contains(&def_ref.node) {
            let class_info = match def_ref.debug_name() {
                Some(name) => format!("The `{name}`"),
                None => "One of the dependencies".to_owned(),
            };
            return Some(make_diagnostic(
                ErrorCode::DeferredDependencyImportedEagerly,
                get_diagnostic_node(def_ref, Some(raw_deferred_imports)),
                format!(
                    "`{class_info}` is imported via both `@Component.imports` and \
                     `@Component.deferredImports`. To fix this, make sure that \
                     dependencies are imported only once."
                ),
                None,
            ));
        }
    }
    None
}

fn validate_standalone_imports(
    import_refs: &[Reference<ClassDeclaration>],
    import_expr: Option<P<Node>>,
    meta_reader: &dyn MetadataReader,
    scope_reader: &dyn ComponentScopeReader,
    is_deferred_import: bool,
) -> Vec<NgDiagnostic> {
    let mut diagnostics = Vec::new();
    for ref_ in import_refs {
        if let Some(dir_meta) = meta_reader.get_directive_metadata(ref_) {
            if !dir_meta.is_standalone {
                let kind = if dir_meta.is_component {
                    NotStandaloneKind::Component
                } else {
                    NotStandaloneKind::Directive
                };
                diagnostics.push(make_not_standalone_diagnostic(
                    scope_reader,
                    ref_,
                    import_expr,
                    kind,
                ));
            }
            continue;
        }

        if let Some(pipe_meta) = meta_reader.get_pipe_metadata(ref_) {
            if !pipe_meta.is_standalone {
                diagnostics.push(make_not_standalone_diagnostic(
                    scope_reader,
                    ref_,
                    import_expr,
                    NotStandaloneKind::Pipe,
                ));
            }
            continue;
        }

        if !is_deferred_import && meta_reader.get_ng_module_metadata(ref_).is_some() {
            continue;
        }

        let err = if is_deferred_import {
            make_unknown_component_deferred_import_diagnostic(ref_, import_expr)
        } else {
            make_unknown_component_import_diagnostic(ref_, import_expr)
        };
        diagnostics.push(err);
    }
    diagnostics
}

fn is_default_import(import_decl: P<Node>) -> bool {
    if !tsrs_ast::is_import_declaration(import_decl) {
        return false;
    }
    import_decl
        .as_import_declaration()
        .import_clause()
        .is_some_and(|ic| ic.as_import_clause().named_bindings().is_none())
}

impl<H: ReflectionHost + ?Sized> DecoratorHandler for ComponentDecoratorHandler<'_, H> {
    type Metadata = Decorator;
    type Analysis = ComponentAnalysisData;
    type Resolution = ComponentResolutionData;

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
        ComponentDecoratorHandler::detect(self, node, decorators)
    }

    fn preanalyze(
        &self,
        node: &ClassDeclaration,
        metadata: &Self::Metadata,
    ) -> Result<(), FatalDiagnosticError> {
        let _ = ComponentDecoratorHandler::preanalyze(self, node, metadata)?;
        Ok(())
    }

    fn analyze(
        &self,
        node: &ClassDeclaration,
        metadata: &Self::Metadata,
    ) -> Result<AnalysisOutput<Self::Analysis>, FatalDiagnosticError> {
        ComponentDecoratorHandler::analyze(self, node, metadata)
    }

    fn is_standalone(&self, analysis: &Self::Analysis) -> bool {
        analysis.meta.directive.is_standalone
    }

    fn symbol(
        &self,
        node: &ClassDeclaration,
        analysis: &Self::Analysis,
    ) -> Option<SemanticSymbolRef> {
        Some(SemanticSymbolRef::new(ComponentDecoratorHandler::symbol(
            self, node, analysis,
        )))
    }

    fn register(&self, node: &ClassDeclaration, analysis: &Self::Analysis) {
        ComponentDecoratorHandler::register(self, node, analysis);
    }

    fn update_resources_with_replacement(
        &self,
        node: &ClassDeclaration,
        analysis: &Self::Analysis,
        _resolution: Option<&Self::Resolution>,
    ) -> Option<Self::Analysis> {
        let mut updated = analysis.clone();
        let _ = ComponentDecoratorHandler::update_resources(self, node, &mut updated);
        Some(updated)
    }

    fn resolve(
        &self,
        node: &ClassDeclaration,
        analysis: &Self::Analysis,
        symbol: Option<&SemanticSymbolRef>,
    ) -> Result<ResolveResult<Self::Resolution>, FatalDiagnosticError> {
        if let Some(sym_ref) = symbol
            && let Some(cmp_sym) = sym_ref.downcast_ref::<ComponentSymbol>()
        {
            return ComponentDecoratorHandler::resolve(self, node, analysis, cmp_sym);
        }
        let fallback_sym = ComponentDecoratorHandler::symbol(self, node, analysis);
        ComponentDecoratorHandler::resolve(self, node, analysis, &fallback_sym)
    }

    fn index(
        &self,
        context: &mut dyn std::any::Any,
        node: &ClassDeclaration,
        analysis: &Self::Analysis,
        _resolution: Option<&Self::Resolution>,
    ) {
        let Some(tc_scope_reg) = self.type_check_scope_registry else {
            return;
        };
        if let Some(idx_ctx) = context.downcast_mut::<crate::indexer::NgtscIndexingContext>() {
            let _ = idx_ctx.index_analyzed_component_with_lookup(
                node,
                analysis,
                self.scope_reader,
                tc_scope_reg,
                self.options.use_poisoned_data,
            );
        }
    }

    fn xi18n(
        &self,
        bundle: &mut dyn std::any::Any,
        _node: &ClassDeclaration,
        analysis: &Self::Analysis,
    ) {
        if let Some(msg_bundle) = bundle.downcast_mut::<ngrs_compiler::i18n::MessageBundle>() {
            let _ = msg_bundle.update_from_template(
                &analysis.template.content,
                analysis.template.declaration.resolved_template_url(),
            );
        }
    }

    fn type_check(
        &self,
        ctx: &mut dyn std::any::Any,
        node: &ClassDeclaration,
        analysis: &Self::Analysis,
        _resolution: Option<&Self::Resolution>,
    ) {
        if !tsrs_ast::is_class_declaration(node.node)
            || (analysis.is_poisoned && !self.options.use_poisoned_data)
        {
            return;
        }
        let Some(tc_scope_reg) = self.type_check_scope_registry else {
            return;
        };
        let Some(erased_ctx) = ctx.downcast_mut::<crate::typecheck::api::ErasedTypeCheckContext>()
        else {
            return;
        };

        let prebound_opt = {
            let mut tcb_cache = self.prebound_tcb_cache.borrow_mut();
            let entry = tcb_cache.remove(node);
            if tcb_cache.is_empty() {
                *tcb_cache = HashMap::new();
            }
            entry
        };
        if let Some(prebound) = prebound_opt {
            let parse_errors = analysis.template.errors().map(<[_]>::to_vec);
            let tpl_ctx = crate::typecheck::api::TemplateContext {
                nodes: std::sync::Arc::clone(&analysis.template.diag_nodes),
                source_mapping: analysis.template.source_mapping.clone().into(),
                file: std::sync::Arc::clone(&analysis.template.file),
                parse_errors,
                pipes: prebound.pipes,
                preserve_whitespaces: analysis
                    .template
                    .preserve_whitespaces()
                    .unwrap_or(self.options.default_preserve_whitespaces),
            };
            erased_ctx.get_mut().add_directive_prebound(
                Reference::new(node.clone()),
                prebound.bound_target,
                prebound.schemas,
                Some(tpl_ctx),
                prebound.host_ctx,
                analysis.meta.directive.is_standalone,
            );
            return;
        }

        let scope = tc_scope_reg.get_type_check_scope(&Reference::new(node.clone()));
        if scope.is_poisoned && !self.options.use_poisoned_data {
            return;
        }

        let binder = scope.create_target_binder();
        let host_el = self.create_type_check_host_element(node, analysis);
        let parse_errors = analysis.template.errors().map(<[_]>::to_vec);
        let tpl_ctx = crate::typecheck::api::TemplateContext {
            nodes: std::sync::Arc::clone(&analysis.template.diag_nodes),
            source_mapping: analysis.template.source_mapping.clone().into(),
            file: std::sync::Arc::clone(&analysis.template.file),
            parse_errors,
            pipes: scope.pipes.clone(),
            preserve_whitespaces: analysis
                .template
                .preserve_whitespaces()
                .unwrap_or(self.options.default_preserve_whitespaces),
        };
        let host_ctx = host_el.map(|he| crate::typecheck::api::HostBindingsContext {
            node: he,
            directives: scope.directives_on_host.clone().unwrap_or_default(),
            source_mapping: crate::typecheck::api::TemplateSourceMapping::Direct {
                node: node.name_node,
            },
        });

        erased_ctx.get_mut().add_directive(
            Reference::new(node.clone()),
            &binder,
            scope.schemas.clone(),
            Some(tpl_ctx),
            host_ctx,
            analysis.meta.directive.is_standalone,
        );
    }

    fn extended_template_check(
        &self,
        component: &ClassDeclaration,
        extended_template_checker: &mut dyn std::any::Any,
    ) -> Vec<NgDiagnostic> {
        let Some(erased) = extended_template_checker
            .downcast_mut::<crate::typecheck::extended::ErasedExtendedTemplateChecker>()
        else {
            return Vec::new();
        };
        erased
            .get_mut()
            .get_diagnostics_for_component(component)
            .into_iter()
            .map(crate::typecheck::api::TemplateDiagnostic::into_ng_diagnostic)
            .collect()
    }

    fn compile_full(
        &self,
        node: &ClassDeclaration,
        analysis: &Self::Analysis,
        resolution: Option<&Self::Resolution>,
        constant_pool: &mut ConstantPool,
    ) -> Vec<CompileResult> {
        let default_res = ComponentResolutionData::default();
        ComponentDecoratorHandler::compile_full(
            self,
            node,
            analysis,
            resolution.unwrap_or(&default_res),
            constant_pool,
        )
    }

    fn compile_partial(
        &self,
        node: &ClassDeclaration,
        analysis: &Self::Analysis,
        resolution: Option<&Self::Resolution>,
    ) -> Option<Vec<CompileResult>> {
        let default_res = ComponentResolutionData::default();
        Some(ComponentDecoratorHandler::compile_partial(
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
        resolution: Option<&Self::Resolution>,
        constant_pool: &mut ConstantPool,
    ) -> Vec<CompileResult> {
        let default_res = ComponentResolutionData::default();
        ComponentDecoratorHandler::compile_local(
            self,
            node,
            analysis,
            resolution.unwrap_or(&default_res),
            constant_pool,
        )
    }

    fn compile_hmr_update_declaration(
        &self,
        node: &ClassDeclaration,
        analysis: &Self::Analysis,
        resolution: Option<&Self::Resolution>,
    ) -> Option<P<Node>> {
        let res = resolution?;
        ComponentDecoratorHandler::compile_hmr_update_declaration(self, node, analysis, res)
            .map(|decl| decl.ts_node)
    }

    fn prepare_component_precompile(
        &self,
        node: &ClassDeclaration,
        analysis: &Self::Analysis,
        resolution: Option<&Self::Resolution>,
        mode: CompilationMode,
    ) -> Option<crate::transform::api::PreparedComponentPrecompile> {
        let default_res = ComponentResolutionData::default();
        let res = resolution.unwrap_or(&default_res);

        match mode {
            CompilationMode::Partial => None,
            CompilationMode::Full => {
                if analysis.template.errors().is_some_and(|e| !e.is_empty()) {
                    return None;
                }
                let mut resolution_mut = res.clone();
                let per_component_deferred_deps = self
                    .can_defer_deps()
                    .then(|| self.resolve_all_deferred_dependencies(&mut resolution_mut));
                let defer = Self::compile_defer_blocks(&resolution_mut);
                let foreign_imports = Self::resolve_foreign_component_imports(analysis);

                let mut meta = analysis.meta.clone();
                meta.declarations.clone_from(&resolution_mut.declarations);
                meta.declaration_list_emit_mode = resolution_mut.declaration_list_emit_mode;
                meta.has_directive_dependencies = resolution_mut.has_directive_dependencies;
                meta.defer = defer.clone();
                meta.foreign_imports = foreign_imports;

                let streaming_shell = (!self.options.enable_hmr).then(|| {
                    let input_transform_fields = compile_input_transform_fields(&analysis.inputs);
                    let deferrable_imports = if self.can_defer_deps() {
                        self.deferred_symbol_tracker
                            .and_then(|t| t.borrow().get_deferrable_import_decls_for_node(node.node))
                    } else {
                        None
                    };
                    crate::transform::api::StreamingComponentShell::Deferred {
                        class_metadata: analysis.class_metadata.clone(),
                        class_debug_info: analysis.class_debug_info.clone(),
                        input_transform_fields,
                        deferrable_imports: deferrable_imports.map(|s| s.into_iter().collect()),
                    }
                });

                Some(crate::transform::api::PreparedComponentPrecompile {
                    class_decl: node.clone(),
                    meta,
                    per_component_deferred_deps,
                    defer,
                    streaming_shell,
                })
            }
            CompilationMode::Local => {
                let per_component_deferred_deps = if self.can_defer_deps() {
                    analysis.explicitly_deferred_types.clone()
                } else {
                    None
                };
                let defer = Self::compile_defer_blocks(res);
                let foreign_imports = Self::resolve_foreign_component_imports(analysis);

                let mut meta = analysis.meta.clone();
                meta.declarations.clone_from(&res.declarations);
                meta.declaration_list_emit_mode = res.declaration_list_emit_mode;
                meta.has_directive_dependencies = res.has_directive_dependencies;
                meta.defer = defer.clone();
                meta.foreign_imports = foreign_imports;

                let streaming_shell = (!self.options.enable_hmr).then(|| {
                    let input_transform_fields = compile_input_transform_fields(&analysis.inputs);
                    let deferrable_imports = if self.can_defer_deps() {
                        self.deferred_symbol_tracker
                            .and_then(|t| t.borrow().get_deferrable_import_decls_for_node(node.node))
                    } else {
                        None
                    };
                    crate::transform::api::StreamingComponentShell::Deferred {
                        class_metadata: analysis.class_metadata.clone(),
                        class_debug_info: analysis.class_debug_info.clone(),
                        input_transform_fields,
                        deferrable_imports: deferrable_imports.map(|s| s.into_iter().collect()),
                    }
                });

                Some(crate::transform::api::PreparedComponentPrecompile {
                    class_decl: node.clone(),
                    meta,
                    per_component_deferred_deps,
                    defer,
                    streaming_shell,
                })
            }
        }
    }

    fn store_precompiled_component(
        &self,
        output: crate::transform::api::PrecompiledComponentOutput,
    ) {
        self.precompiled_cache
            .borrow_mut()
            .insert(output.class_decl.clone(), output);
    }

    fn preparse_templates_parallel(
        &self,
        files: &[P<SourceFile>],
        preload_resources: &dyn Fn(&[(String, String)]),
    ) {
        self.preanalyze_components_parallel(files, preload_resources, None);
    }

    fn preanalyze_components_parallel(
        &self,
        files: &[P<SourceFile>],
        preload_resources: &dyn Fn(&[(String, String)]),
        ctx: Option<&crate::transform::api::ParallelAnalysisContext<'_>>,
    ) {
        use rayon::prelude::*;
        use tsrs_ast::{is_no_substitution_template_literal, is_string_literal};

        enum PendingTemplateKind {
            External {
                url: String,
                expr: P<Node>,
            },
            Inline {
                src_text: String,
                range: Option<ngrs_compiler::ml_parser::lexer::LexerRange>,
                content: String,
                expr: P<Node>,
            },
        }

        struct PendingComponent {
            sf: P<SourceFile>,
            clazz: ClassDeclaration,
            decorator: Decorator,
            containing_file: String,
            tpl: PendingTemplateKind,
            can_full_analyze: bool,
        }

        struct PreparseJob {
            class_node: DeclarationNode,
            clazz: ClassDeclaration,
            decorator: Decorator,
            containing_file: String,
            declaration: super::resources::TemplateDeclaration,
            source_mapping: SourceMapping,
            source_str: String,
            range: Option<ngrs_compiler::ml_parser::lexer::LexerRange>,
            escaped_string: bool,
            source_map_url: Option<String>,
            content: std::sync::Arc<str>,
            extract_opts: ExtractTemplateOptions,
            can_full_analyze: bool,
        }

        struct FrozenResourceLoader {
            resolved: rustc_hash::FxHashMap<(String, String), Result<String, String>>,
            loaded: rustc_hash::FxHashMap<String, Result<String, String>>,
        }

        impl ComponentResourceLoader for FrozenResourceLoader {
            fn resolve(&self, file: &str, base_path: &str) -> Result<String, String> {
                self.resolved
                    .get(&(file.to_owned(), base_path.to_owned()))
                    .cloned()
                    .unwrap_or_else(|| Err(format!("unpreloaded resource: {file}")))
            }

            fn load(&self, resolved_url: &str) -> Result<String, String> {
                self.loaded
                    .get(resolved_url)
                    .cloned()
                    .unwrap_or_else(|| Err(format!("unpreloaded url: {resolved_url}")))
            }
        }

        enum PreparseWorkerOutput {
            TemplateOnly(DeclarationNode, ParsedTemplateWithSource),
            FullAnalysis(
                DeclarationNode,
                Box<Result<AnalysisOutput<ComponentAnalysisData>, FatalDiagnosticError>>,
            ),
        }

        if self.options.compilation_mode == CompilationMode::Local || files.len() <= 4 {
            return;
        }

        let mut prep_t = std::time::Instant::now();
        let mut resource_requests: Vec<(String, String)> = Vec::new();
        let mut pending_components: Vec<PendingComponent> = Vec::new();

        for &sf in files {
            let containing_file = sf.file_name().to_owned();
            for &stmt in sf.statements().nodes() {
                let Some(clazz) = self.reflector.as_class_declaration(stmt) else {
                    continue;
                };
                let Some(decorators) = self.reflector.get_decorators_of_declaration(clazz.node)
                else {
                    continue;
                };
                let Some(detected) = self.detect(&clazz, Some(&decorators)) else {
                    continue;
                };
                let decorator = detected.metadata;
                let Some(args) = decorator.args.as_deref().filter(|a| a.len() == 1) else {
                    continue;
                };
                let meta = unwrap_expression(args[0]);
                if !is_object_literal_expression(meta) {
                    continue;
                }
                let component = reflect_object_literal(meta);

                let mut styles_are_literal = true;
                if let Some(&s_expr) = component.get("styleUrl") {
                    if is_string_literal(s_expr) || is_no_substitution_template_literal(s_expr) {
                        resource_requests.push((s_expr.text().to_owned(), containing_file.clone()));
                    } else {
                        styles_are_literal = false;
                    }
                }
                if let Some(&s_arr) = component.get("styleUrls") {
                    if is_array_literal_expression(s_arr) {
                        for &el in s_arr.as_array_literal_expression().elements().nodes() {
                            if is_string_literal(el) || is_no_substitution_template_literal(el) {
                                resource_requests
                                    .push((el.text().to_owned(), containing_file.clone()));
                            } else {
                                styles_are_literal = false;
                            }
                        }
                    } else {
                        styles_are_literal = false;
                    }
                }

                let has_custom_tpl_opts = component.contains_key("preserveWhitespaces")
                    || component.contains_key("interpolation");
                let can_full_analyze = styles_are_literal
                    && !component.contains_key("deferredImports")
                    && !component.contains_key("jit");

                if let Some(&tpl_url_expr) = component.get("templateUrl") {
                    if is_string_literal(tpl_url_expr)
                        || is_no_substitution_template_literal(tpl_url_expr)
                    {
                        let url = tpl_url_expr.text().to_owned();
                        resource_requests.push((url.clone(), containing_file.clone()));
                        if !has_custom_tpl_opts {
                            pending_components.push(PendingComponent {
                                sf,
                                clazz,
                                decorator,
                                containing_file: containing_file.clone(),
                                tpl: PendingTemplateKind::External {
                                    url,
                                    expr: tpl_url_expr,
                                },
                                can_full_analyze,
                            });
                        }
                    }
                } else if !has_custom_tpl_opts
                    && let Some(&tpl_expr) = component.get("template")
                    && (is_string_literal(tpl_expr)
                        || is_no_substitution_template_literal(tpl_expr))
                {
                    let range = super::resources::get_template_range(tpl_expr, sf);
                    pending_components.push(PendingComponent {
                        sf,
                        clazz,
                        decorator,
                        containing_file: containing_file.clone(),
                        tpl: PendingTemplateKind::Inline {
                            src_text: sf.text().to_owned(),
                            range,
                            content: tpl_expr.text().to_owned(),
                            expr: tpl_expr,
                        },
                        can_full_analyze,
                    });
                }
            }
        }

        crate::core::compiler::log_phase("    03a1_scan_decorators", &mut prep_t);

        let par_ctx =
            ctx.filter(|c| c.can_full_preanalyze && !self.resource_loader.can_preprocess());
        let direct_par_loader = par_ctx.and_then(|c| c.par_resource_loader);

        if direct_par_loader.is_none() && !resource_requests.is_empty() {
            preload_resources(&resource_requests);
        }
        crate::core::compiler::log_phase("    03a2_preload_resources", &mut prep_t);

        if pending_components.len() <= 2 {
            return;
        }

        let extract_opts = self.options.extract_template_options();
        let preserve_ws = self.options.default_preserve_whitespaces;
        let handler_opts = &self.options;
        let import_tracker = self.import_tracker;
        let default_selector = self
            .element_schema_registry
            .get_default_component_element_name();

        if let (Some(pctx), Some(par_loader)) = (par_ctx, direct_par_loader) {
            let noop_refs = super::super::ng_module::handler::NoopReferencesRegistry;
            let chunk_size = (pending_components.len() / 8).max(1);
            let mut item_slots: Vec<Option<PendingComponent>> =
                pending_components.into_iter().map(Some).collect();
            let outputs: Vec<PreparseWorkerOutput> = crate::worker_pool().install(|| {
                item_slots
                    .par_chunks_mut(chunk_size)
                    .flat_map_iter(|chunk| {
                        tsrs_ast::use_id_blocks();
                        let dep_tracker_dyn = pctx.dep_tracker.map(|d| d as &dyn DependencyTracker);
                        let is_ephemeral = dep_tracker_dyn.is_none();
                        let ephemeral_loader = super::resources::EphemeralResourceLoader(par_loader);
                        let active_loader: &dyn ComponentResourceLoader = if is_ephemeral {
                            &ephemeral_loader
                        } else {
                            par_loader
                        };
                        let evaluator = PartialEvaluator::new(pctx.reflector, dep_tracker_dyn);
                        let ref_emitter = (pctx.make_ref_emitter)();
                        let mut chunk_out = Vec::with_capacity(chunk.len());
                        for slot in chunk {
                            let Some(item) = slot.take() else {
                                continue;
                            };
                            let (
                                declaration,
                                source_mapping,
                                source_str,
                                range,
                                escaped_string,
                                source_map_url,
                                content,
                            ) = match item.tpl {
                                PendingTemplateKind::External { url, expr } => {
                                    let Ok((resolved_url, template_content)) =
                                        active_loader.resolve_and_load(&url, &item.containing_file)
                                    else {
                                        continue;
                                    };
                                    if let Some(tracker) = dep_tracker_dyn {
                                        tracker.add_resource_dependency(
                                            item.sf,
                                            &super::resources::safe_abs_path(&resolved_url),
                                        );
                                    }
                                    let decl = super::resources::TemplateDeclaration::External(
                                        super::resources::ExternalTemplateDeclaration {
                                            common: super::resources::CommonTemplateDeclaration {
                                                preserve_whitespaces: preserve_ws,
                                                template_url: url,
                                                resolved_template_url: resolved_url.clone(),
                                            },
                                            template_url_expression: expr,
                                        },
                                    );
                                    let content_arc: std::sync::Arc<str> =
                                        template_content.into();
                                    let mapping = SourceMapping::External {
                                        component_class: item.clazz.clone(),
                                        node: expr,
                                        template: std::sync::Arc::clone(&content_arc),
                                        template_url: resolved_url.clone(),
                                    };
                                    (
                                        decl,
                                        mapping,
                                        String::new(),
                                        None,
                                        false,
                                        Some(resolved_url),
                                        content_arc,
                                    )
                                }
                                PendingTemplateKind::Inline {
                                    src_text,
                                    range,
                                    content,
                                    expr,
                                } => {
                                    let decl = super::resources::TemplateDeclaration::Inline(
                                        super::resources::InlineTemplateDeclaration {
                                            common: super::resources::CommonTemplateDeclaration {
                                                preserve_whitespaces: preserve_ws,
                                                template_url: item.containing_file.clone(),
                                                resolved_template_url: item.containing_file.clone(),
                                            },
                                            expression: expr,
                                        },
                                    );
                                    let mapping = SourceMapping::Direct { node: expr };
                                    (
                                        decl,
                                        mapping,
                                        src_text,
                                        range,
                                        true,
                                        Some(item.containing_file.clone()),
                                        std::sync::Arc::from(content),
                                    )
                                }
                            };

                            let src_ref = if source_str.is_empty() {
                                &*content
                            } else {
                                source_str.as_str()
                            };
                            let parsed_cmp = super::resources::parse_extracted_template(
                                &declaration,
                                src_ref,
                                range,
                                escaped_string,
                                source_map_url.as_deref(),
                                extract_opts,
                            );
                            let tpl_with_source = ParsedTemplateWithSource {
                                parsed: parsed_cmp.parsed,
                                nodes_arc: parsed_cmp.nodes_arc,
                                diag_nodes: parsed_cmp.diag_nodes,
                                file: parsed_cmp.file,
                                content,
                                source_mapping,
                                declaration,
                            };

                            if !item.can_full_analyze
                                || !tpl_with_source.parsed.style_urls.is_empty()
                            {
                                chunk_out.push(PreparseWorkerOutput::TemplateOnly(
                                    item.clazz.node,
                                    tpl_with_source,
                                ));
                                continue;
                            }

                            let full_res = analyze_component_parallel_worker(
                                &item.clazz,
                                &item.decorator,
                                &item.containing_file,
                                pctx.reflector,
                                &evaluator,
                                &ref_emitter,
                                &noop_refs,
                                dep_tracker_dyn,
                                active_loader,
                                import_tracker,
                                handler_opts,
                                default_selector,
                                tpl_with_source,
                            );
                            chunk_out.push(PreparseWorkerOutput::FullAnalysis(
                                item.clazz.node,
                                Box::new(full_res),
                            ));
                        }
                        chunk_out
                    })
                    .collect()
            });

            crate::core::compiler::log_phase("    03a4_rayon_parse_templates", &mut prep_t);
            let mut tpl_cache = self.preanalyze_template_cache.borrow_mut();
            let mut full_cache = self.preanalyzed_full_cache.borrow_mut();
            for out in outputs {
                match out {
                    PreparseWorkerOutput::TemplateOnly(decl_node, tpl) => {
                        tpl_cache.insert(decl_node, tpl);
                    }
                    PreparseWorkerOutput::FullAnalysis(decl_node, full_res) => {
                        full_cache.insert(decl_node, full_res);
                    }
                }
            }
            return;
        }

        let mut frozen_loader = FrozenResourceLoader {
            resolved: rustc_hash::FxHashMap::default(),
            loaded: rustc_hash::FxHashMap::default(),
        };
        if par_ctx.is_some() {
            for (url, base) in &resource_requests {
                let key = (url.clone(), base.clone());
                if frozen_loader.resolved.contains_key(&key) {
                    continue;
                }
                let res = self.resource_loader.resolve(url, base);
                if let Ok(ref resolved_url) = res
                    && !self.options.external_runtime_styles
                    && !frozen_loader.loaded.contains_key(resolved_url)
                {
                    let load_res = self.resource_loader.load(resolved_url);
                    frozen_loader.loaded.insert(resolved_url.clone(), load_res);
                }
                frozen_loader.resolved.insert(key, res);
            }
        }

        let mut jobs: Vec<PreparseJob> = Vec::with_capacity(pending_components.len());

        for item in pending_components {
            match item.tpl {
                PendingTemplateKind::External { url, expr } => {
                    let resolved_res = frozen_loader
                        .resolved
                        .get(&(url.clone(), item.containing_file.clone()))
                        .cloned()
                        .unwrap_or_else(|| {
                            self.resource_loader.resolve(&url, &item.containing_file)
                        });
                    let Ok(resolved_url) = resolved_res else {
                        continue;
                    };
                    let loaded_res = frozen_loader
                        .loaded
                        .get(&resolved_url)
                        .cloned()
                        .unwrap_or_else(|| self.resource_loader.load(&resolved_url));
                    let Ok(template_content) = loaded_res else {
                        continue;
                    };
                    if let Some(tracker) = self.dep_tracker {
                        tracker.add_resource_dependency(
                            item.sf,
                            &super::resources::safe_abs_path(&resolved_url),
                        );
                    }
                    let decl = super::resources::TemplateDeclaration::External(
                        super::resources::ExternalTemplateDeclaration {
                            common: super::resources::CommonTemplateDeclaration {
                                preserve_whitespaces: preserve_ws,
                                template_url: url,
                                resolved_template_url: resolved_url.clone(),
                            },
                            template_url_expression: expr,
                        },
                    );
                    let content_arc: std::sync::Arc<str> = template_content.into();
                    let mapping = SourceMapping::External {
                        component_class: item.clazz.clone(),
                        node: expr,
                        template: std::sync::Arc::clone(&content_arc),
                        template_url: resolved_url.clone(),
                    };
                    jobs.push(PreparseJob {
                        class_node: item.clazz.node,
                        clazz: item.clazz,
                        decorator: item.decorator,
                        containing_file: item.containing_file,
                        declaration: decl,
                        source_mapping: mapping,
                        source_str: String::new(),
                        range: None,
                        escaped_string: false,
                        source_map_url: Some(resolved_url),
                        content: content_arc,
                        extract_opts,
                        can_full_analyze: item.can_full_analyze,
                    });
                }
                PendingTemplateKind::Inline {
                    src_text,
                    range,
                    content,
                    expr,
                } => {
                    let decl = super::resources::TemplateDeclaration::Inline(
                        super::resources::InlineTemplateDeclaration {
                            common: super::resources::CommonTemplateDeclaration {
                                preserve_whitespaces: preserve_ws,
                                template_url: item.containing_file.clone(),
                                resolved_template_url: item.containing_file.clone(),
                            },
                            expression: expr,
                        },
                    );
                    let mapping = SourceMapping::Direct { node: expr };
                    jobs.push(PreparseJob {
                        class_node: item.clazz.node,
                        clazz: item.clazz,
                        decorator: item.decorator,
                        containing_file: item.containing_file.clone(),
                        declaration: decl,
                        source_mapping: mapping,
                        source_str: src_text,
                        range,
                        escaped_string: true,
                        source_map_url: Some(item.containing_file),
                        content: std::sync::Arc::from(content),
                        extract_opts,
                        can_full_analyze: item.can_full_analyze,
                    });
                }
            }
        }

        if jobs.len() <= 2 {
            return;
        }

        crate::core::compiler::log_phase("    03a3_prepare_jobs", &mut prep_t);

        let outputs: Vec<PreparseWorkerOutput> = crate::worker_pool().install(|| {
            if let Some(pctx) = par_ctx {
                let noop_refs = super::super::ng_module::handler::NoopReferencesRegistry;
                let chunk_size = (jobs.len() / 8).max(1);
                let mut job_slots: Vec<Option<PreparseJob>> =
                    jobs.into_iter().map(Some).collect();
                job_slots
                    .par_chunks_mut(chunk_size)
                    .flat_map_iter(|chunk| {
                        tsrs_ast::use_id_blocks();
                        let dep_tracker_dyn = pctx.dep_tracker.map(|d| d as &dyn DependencyTracker);
                        let evaluator = PartialEvaluator::new(pctx.reflector, dep_tracker_dyn);
                        let ref_emitter = (pctx.make_ref_emitter)();
                        let mut chunk_out = Vec::with_capacity(chunk.len());
                        for slot in chunk {
                            let Some(job) = slot.take() else {
                                continue;
                            };
                            let src_ref = if job.source_str.is_empty() {
                                &*job.content
                            } else {
                                job.source_str.as_str()
                            };
                            let parsed_cmp = super::resources::parse_extracted_template(
                                &job.declaration,
                                src_ref,
                                job.range,
                                job.escaped_string,
                                job.source_map_url.as_deref(),
                                job.extract_opts,
                            );
                            let tpl_with_source = ParsedTemplateWithSource {
                                parsed: parsed_cmp.parsed,
                                nodes_arc: parsed_cmp.nodes_arc,
                                diag_nodes: parsed_cmp.diag_nodes,
                                file: parsed_cmp.file,
                                content: job.content,
                                source_mapping: job.source_mapping,
                                declaration: job.declaration,
                            };

                            if !job.can_full_analyze
                                || !tpl_with_source.parsed.style_urls.is_empty()
                            {
                                chunk_out.push(PreparseWorkerOutput::TemplateOnly(
                                    job.class_node,
                                    tpl_with_source,
                                ));
                                continue;
                            }

                            let full_res = analyze_component_parallel_worker(
                                &job.clazz,
                                &job.decorator,
                                &job.containing_file,
                                pctx.reflector,
                                &evaluator,
                                &ref_emitter,
                                &noop_refs,
                                dep_tracker_dyn,
                                &frozen_loader,
                                import_tracker,
                                handler_opts,
                                default_selector,
                                tpl_with_source,
                            );
                            chunk_out.push(PreparseWorkerOutput::FullAnalysis(
                                job.class_node,
                                Box::new(full_res),
                            ));
                        }
                        chunk_out
                    })
                    .collect()
            } else {
                jobs.into_par_iter()
                    .map(|job| {
                        let src_ref = if job.source_str.is_empty() {
                            &*job.content
                        } else {
                            job.source_str.as_str()
                        };
                        let parsed_cmp = super::resources::parse_extracted_template(
                            &job.declaration,
                            src_ref,
                            job.range,
                            job.escaped_string,
                            job.source_map_url.as_deref(),
                            job.extract_opts,
                        );
                        PreparseWorkerOutput::TemplateOnly(
                            job.class_node,
                            ParsedTemplateWithSource {
                                parsed: parsed_cmp.parsed,
                                nodes_arc: parsed_cmp.nodes_arc,
                                diag_nodes: parsed_cmp.diag_nodes,
                                file: parsed_cmp.file,
                                content: job.content,
                                source_mapping: job.source_mapping,
                                declaration: job.declaration,
                            },
                        )
                    })
                    .collect()
            }
        });

        crate::core::compiler::log_phase("    03a4_rayon_parse_templates", &mut prep_t);
        let mut tpl_cache = self.preanalyze_template_cache.borrow_mut();
        let mut full_cache = self.preanalyzed_full_cache.borrow_mut();
        for out in outputs {
            match out {
                PreparseWorkerOutput::TemplateOnly(decl_node, tpl) => {
                    tpl_cache.insert(decl_node, tpl);
                }
                PreparseWorkerOutput::FullAnalysis(decl_node, full_res) => {
                    full_cache.insert(decl_node, full_res);
                }
            }
        }
    }

    fn try_reuse_prior_resolution(
        &self,
        node: &ClassDeclaration,
        analysis: &Self::Analysis,
        symbol: Option<&SemanticSymbolRef>,
        prior_symbol: Option<&SemanticSymbolRef>,
        prior_resolution: &Self::Resolution,
    ) -> bool {
        if self.options.compilation_mode == CompilationMode::Local
            || analysis.is_poisoned
            || !analysis.meta.directive.is_standalone
            || analysis.base_class.is_some()
            || analysis.raw_deferred_imports.is_some()
            || analysis.explicitly_deferred_types.is_some()
            || analysis.explicitly_deferred_types_by_block.is_some()
            || analysis.providers_requiring_factory.is_some()
            || analysis.view_providers_requiring_factory.is_some()
            || analysis.host_directives.is_some()
            || !prior_resolution.defer_per_block_dependencies.is_empty()
            || !prior_resolution.deferrable_decl_to_import_decl.is_empty()
            || !prior_resolution.defer_per_component_dependencies.is_empty()
        {
            return false;
        }

        let Some(updater_cell) = self.semantic_dep_graph_updater else {
            return false;
        };
        let (Some(curr_sym_ref), Some(prev_sym_ref)) = (symbol, prior_symbol) else {
            return false;
        };
        let (Some(curr_cmp), Some(prev_cmp)) = (
            curr_sym_ref.downcast_ref::<ComponentSymbol>(),
            prev_sym_ref.downcast_ref::<ComponentSymbol>(),
        ) else {
            return false;
        };
        if prev_cmp.is_remotely_scoped() || curr_cmp.is_public_api_affected(prev_cmp) {
            return false;
        }
        if self.scope_registry.get_duplicate_declarations(node).is_some() {
            return false;
        }
        if analysis.raw_imports.is_some() && analysis.resolved_imports.is_none() {
            return false;
        }

        {
            let mut updater_mut = updater_cell.borrow_mut();
            if updater_mut.prior_graph().is_none() {
                return false;
            }

            // Every local declaration in this component's `imports` must exist in the prior
            // semantic graph and have an unchanged public API (`selector`, `inputs`, `outputs`,
            // `exportAs`, pipe `name`, or `NgModule` exports) without constructing `StandaloneScope`
            // or re-reflecting `.d.ts` modules.
            for imp_ref in analysis.resolved_imports.iter().flatten() {
                let dep_decl = &imp_ref.node;
                if dep_decl == node {
                    continue;
                }
                if is_from_dts_file(dep_decl.node) || is_dts_path(&dep_decl.source_file_path) {
                    continue;
                }
                let curr_dep = updater_mut.get_symbol(dep_decl.clone());
                if curr_dep.as_any().downcast_ref::<OpaqueSymbol>().is_some() {
                    return false;
                }
                let Some(prior_graph) = updater_mut.prior_graph() else {
                    return false;
                };
                let Some(prev_dep) = prior_graph.get_equivalent_symbol(curr_dep.as_symbol()) else {
                    return false;
                };
                if curr_dep.is_public_api_affected(prev_dep.as_symbol()) {
                    return false;
                }
                if curr_dep.downcast_ref::<NgModuleSymbol>().is_some() {
                    let mod_ok = self
                        .scope_registry
                        .get_scope_of_module(curr_dep.decl())
                        .is_some_and(|s| !s.exported.is_poisoned);
                    if !mod_ok {
                        return false;
                    }
                } else if curr_dep.decl() != dep_decl {
                    let curr_ref = Reference::new(curr_dep.decl().clone());
                    let standalone_ok = self
                        .meta_reader
                        .get_directive_metadata(&curr_ref)
                        .is_some_and(|m| m.is_standalone && !m.is_poisoned)
                        || self
                            .meta_reader
                            .get_pipe_metadata(&curr_ref)
                            .is_some_and(|m| m.is_standalone);
                    if !standalone_ok {
                        return false;
                    }
                }
            }

            // Re-link `used_directives` and `used_pipes` onto `curr_cmp` using the current
            // compilation's `SemanticSymbolRef`s so `SemanticDepGraphUpdater::finalize()` and
            // `SimpleTemplateUsageTracker` see exact dependency edges!
            let prev_dirs = prev_cmp.used_directives();
            let mut new_dirs = Vec::with_capacity(prev_dirs.len());
            for prev_ref in prev_dirs {
                let sym = updater_mut.get_symbol(prev_ref.symbol.decl().clone());
                new_dirs.push(SemanticReference {
                    symbol: sym,
                    import_path: prev_ref.import_path,
                });
            }
            curr_cmp.set_used_directives(new_dirs);

            let prev_pipes = prev_cmp.used_pipes();
            let mut new_pipes = Vec::with_capacity(prev_pipes.len());
            for prev_ref in prev_pipes {
                let sym = updater_mut.get_symbol(prev_ref.symbol.decl().clone());
                new_pipes.push(SemanticReference {
                    symbol: sym,
                    import_path: prev_ref.import_path,
                });
            }
            curr_cmp.set_used_pipes(new_pipes);
        }

        if let Some(context) = get_source_file(node.node) {
            for decl in &prior_resolution.declarations {
                let expr = match decl {
                    R3TemplateDependencyMetadata::Directive(d) => &d.r#type,
                    R3TemplateDependencyMetadata::Pipe(p) => &p.r#type,
                    R3TemplateDependencyMetadata::NgModule(m) => &m.r#type,
                };
                self.maybe_record_synthetic_import(ImportedFile::Unknown, expr, context);
            }
        }

        true
    }

    fn preresolve_components_parallel(&self, items: &[(ClassDeclaration, &Self::Analysis)]) {
        self.preresolve_components_parallel_with_scope(items, None, None, None);
    }

    fn preresolve_components_parallel_with_scope<'r>(
        &self,
        items: &[(ClassDeclaration, &Self::Analysis)],
        par_scope_reader: Option<&(dyn ComponentScopeReader + Sync)>,
        par_tc_scope_reg: Option<&(dyn TypeCheckScopeLookup + Sync)>,
        make_ref_emitter: Option<&'r (dyn Fn() -> ReferenceEmitter<'r> + Sync)>,
    ) {
        use ngrs_compiler::render3::view::t2_api::{HostTarget, MatchSource, Target, TargetBinder};
        use ngrs_compiler::render3::view::t2_binder::R3TargetBinder;
        use rayon::prelude::*;

        struct PreresolveJob {
            clazz: ClassDeclaration,
            is_standalone: bool,
            enable_hmr: bool,
            raw_deferred_imports: Option<P<Node>>,
            foreign_imports: Option<Vec<crate::metadata::ForeignComponentMeta>>,
            template_nodes: std::sync::Arc<[ngrs_compiler::render3::r3_ast::Node]>,
            scope: ComponentScope,
        }

        if self.options.compilation_mode == CompilationMode::Local || items.len() <= 4 {
            return;
        }

        let enable_hmr = self.options.enable_hmr;
        let use_poisoned = self.options.use_poisoned_data;
        let type_check_host_bindings = self.options.type_check_host_bindings;

        if let Some(par_scope) = par_scope_reader {
            let chunk_size = (items.len() / 8).max(1);
            let fused: Vec<(
                ClassDeclaration,
                (
                    Option<ComponentScope>,
                    ResolvedComponentDeps,
                    Option<NgDiagnostic>,
                    Option<Result<ComponentDeclarations, FatalDiagnosticError>>,
                    Option<bool>,
                ),
                Option<PreboundTcbEntry>,
            )> = crate::worker_pool().install(|| {
                items
                    .par_chunks(chunk_size)
                    .flat_map_iter(|chunk| {
                        tsrs_ast::use_id_blocks();
                        let ref_emitter_opt = make_ref_emitter.map(|f| f());
                        let mut chunk_out = Vec::with_capacity(chunk.len());
                        for (clazz, analysis) in chunk {
                            if analysis.is_poisoned && !use_poisoned {
                                continue;
                            }
                            let Some(scope) = par_scope.get_scope_for_component(clazz) else {
                                continue;
                            };

                            if let Some(par_tc_reg) = par_tc_scope_reg
                                && tsrs_ast::is_class_declaration(clazz.node)
                            {
                                let host_el = type_check_host_bindings
                                    .then(|| {
                                        ngrs_compiler::typecheck::create_host_element(
                                            ngrs_compiler::typecheck::HostElementOwnerType::Component,
                                            analysis.meta.directive.selector.as_deref(),
                                            super::super::directive::shared::create_source_span(
                                                clazz.name_node,
                                            ),
                                            &analysis.host_binding_nodes.host_object_literal_bindings,
                                            &analysis.host_binding_nodes.host_binding_decorators,
                                            &analysis.host_binding_nodes.host_listener_decorators,
                                        )
                                    })
                                    .flatten();
                                let has_foreign_imports = analysis
                                    .foreign_imports
                                    .as_ref()
                                    .is_some_and(|v| !v.is_empty());
                                let mut prepared_scope = par_tc_reg
                                    .prepare_type_check_scope_with_options(
                                        &Reference::new(clazz.clone()),
                                        Some(scope.clone()),
                                        host_el.is_some(),
                                        has_foreign_imports,
                                    );
                                if !prepared_scope.is_poisoned || use_poisoned {
                                    let host_ctx = host_el.map(|he| {
                                        crate::typecheck::api::HostBindingsContext {
                                            node: he,
                                            directives: prepared_scope
                                                .directives_on_host
                                                .take()
                                                .unwrap_or_default(),
                                            source_mapping:
                                                crate::typecheck::api::TemplateSourceMapping::Direct {
                                                    node: clazz.name_node,
                                                },
                                        }
                                    });
                                    let matcher = prepared_scope.take_or_share_selector_matcher();
                                    let binder = R3TargetBinder::new(
                                        matcher.as_deref(),
                                        prepared_scope.t2_foreign_matcher.as_ref(),
                                    );
                                    let target = Target {
                                        template: Some(std::sync::Arc::clone(
                                            &analysis.template.diag_nodes,
                                        )),
                                        host: host_ctx.as_ref().map(|h| HostTarget {
                                            node: h.node.clone(),
                                            directives: h.directives.clone(),
                                        }),
                                    };
                                    let bound_concrete = binder.bind(target);
                                    let has_explicit_defer = matches!(
                                        &scope,
                                        ComponentScope::Standalone(st)
                                            if !st.deferred_dependencies.is_empty()
                                    );
                                    let can_derive_deps_from_tcb = !has_explicit_defer
                                        && !prepared_scope.is_poisoned
                                        && analysis.template.parsed.errors.is_none();

                                    if can_derive_deps_from_tcb
                                        && let Some(re) = ref_emitter_opt.as_ref()
                                        && let Some(ctx_sf) = get_source_file(clazz.node)
                                    {
                                        // Zero-clone fast path: borrow `&DirectiveMeta` / `&PipeMeta`
                                        // directly from `&scope` without cloning `Box<DirectiveMeta>`
                                        // or `PipeMeta` maps, and handle `@defer` blocks in-place
                                        // reusing the already-built `binder`!
                                        let mut pipes_ref: IndexMap<&str, &PipeMeta> =
                                            IndexMap::new();
                                        match &scope {
                                            ComponentScope::NgModule(mod_scope) => {
                                                for dep in &mod_scope.compilation.dependencies {
                                                    if let crate::scope::ScopeDependency::Pipe(p) =
                                                        dep
                                                        && let Some(name) = p.name.as_deref()
                                                    {
                                                        pipes_ref.insert(name, p);
                                                    }
                                                }
                                            }
                                            ComponentScope::Standalone(st_scope) => {
                                                for dep in &st_scope.dependencies {
                                                    if let StandaloneScopeDependency::Pipe(p) = dep
                                                        && let Some(name) = p.name.as_deref()
                                                    {
                                                        pipes_ref.insert(name, p);
                                                    }
                                                }
                                            }
                                        }

                                        let mut eagerly_used: IndexSet<ClassDeclaration> =
                                            IndexSet::new();
                                        if enable_hmr {
                                            let record_hmr_dep = |dep_node: &ClassDeclaration,
                                                                  eagerly_used: &mut IndexSet<ClassDeclaration>| {
                                                if dep_node != clazz {
                                                    eagerly_used.insert(dep_node.clone());
                                                } else if bound_concrete
                                                    .get_eagerly_used_directives()
                                                    .iter()
                                                    .any(|curr| {
                                                        curr.match_source == MatchSource::Selector
                                                            && curr.r#ref.node == *clazz
                                                    })
                                                {
                                                    eagerly_used.insert(clazz.clone());
                                                }
                                            };
                                            match &scope {
                                                ComponentScope::NgModule(mod_scope) => {
                                                    for dep in &mod_scope.compilation.dependencies {
                                                        record_hmr_dep(
                                                            &dep.ref_().node,
                                                            &mut eagerly_used,
                                                        );
                                                    }
                                                }
                                                ComponentScope::Standalone(st_scope) => {
                                                    for dep in &st_scope.dependencies {
                                                        record_hmr_dep(
                                                            &dep.ref_().node,
                                                            &mut eagerly_used,
                                                        );
                                                    }
                                                }
                                            }
                                        } else {
                                            for dir in bound_concrete.get_eagerly_used_directives() {
                                                if dir.match_source == MatchSource::Selector {
                                                    eagerly_used.insert(dir.r#ref.node.clone());
                                                }
                                            }
                                            for pipe_name in bound_concrete.get_eagerly_used_pipes() {
                                                if let Some(pipe_meta) =
                                                    pipes_ref.get(pipe_name.as_str())
                                                {
                                                    eagerly_used.insert(pipe_meta.r#ref.node.clone());
                                                }
                                            }
                                        }

                                        let mut template_used_directives: rustc_hash::FxHashSet<
                                            ClassDeclaration,
                                        > = rustc_hash::FxHashSet::default();
                                        let mut template_used_pipes_set: IndexSet<String> =
                                            IndexSet::new();
                                        for dir in bound_concrete.get_used_directives() {
                                            if dir.match_source == MatchSource::Selector {
                                                template_used_directives
                                                    .insert(dir.r#ref.node.clone());
                                            }
                                        }
                                        for pipe_name in bound_concrete.get_used_pipes() {
                                            if pipes_ref.contains_key(pipe_name.as_str()) {
                                                template_used_pipes_set.insert(pipe_name);
                                            }
                                        }

                                        let mut whole_template_used = eagerly_used.clone();
                                        let mut defer_blocks: Vec<ResolvedDeferBlockDeps> =
                                            Vec::new();
                                        if !bound_concrete.get_defer_blocks().is_empty() {
                                            let located = Self::locate_defer_blocks_without_scope(
                                                &analysis.meta.template.nodes,
                                            );
                                            defer_blocks.reserve(located.len());
                                            for (defer_block, _) in located {
                                                let block_bound = binder.bind(
                                                    Target::from_template(
                                                        defer_block.children.clone(),
                                                    ),
                                                );
                                                for dir in block_bound.get_used_directives() {
                                                    if dir.match_source == MatchSource::Selector {
                                                        whole_template_used
                                                            .insert(dir.r#ref.node.clone());
                                                        template_used_directives
                                                            .insert(dir.r#ref.node.clone());
                                                    }
                                                }
                                                for pipe_name in block_bound.get_used_pipes() {
                                                    if let Some(pipe_meta) =
                                                        pipes_ref.get(pipe_name.as_str())
                                                    {
                                                        whole_template_used
                                                            .insert(pipe_meta.r#ref.node.clone());
                                                        template_used_pipes_set.insert(pipe_name);
                                                    }
                                                }
                                                let used_directives: IndexSet<ClassDeclaration> =
                                                    block_bound
                                                        .get_eagerly_used_directives()
                                                        .into_iter()
                                                        .filter(|d| {
                                                            d.match_source == MatchSource::Selector
                                                        })
                                                        .map(|d| d.r#ref.node)
                                                        .collect();
                                                let used_pipes: IndexSet<String> = block_bound
                                                    .get_eagerly_used_pipes()
                                                    .into_iter()
                                                    .collect();
                                                defer_blocks.push(ResolvedDeferBlockDeps {
                                                    block: defer_block,
                                                    used_directives,
                                                    used_pipes,
                                                });
                                            }
                                        }

                                        let mut has_dir_deps = !analysis.meta.directive.is_standalone;
                                        let mut emit_decls = || -> Result<
                                            ComponentDeclarations,
                                            FatalDiagnosticError,
                                        > {
                                            let mut declarations: ComponentDeclarations =
                                                IndexMap::new();
                                            let emit_dir = |d: &DirectiveMeta,
                                                            declarations: &mut ComponentDeclarations,
                                                            has_dir_deps: &mut bool|
                                             -> Result<(), FatalDiagnosticError> {
                                                if !whole_template_used.contains(&d.r#ref.node) {
                                                    return Ok(());
                                                }
                                                *has_dir_deps = true;
                                                if declarations.contains_key(&d.r#ref.node)
                                                    || d.match_source != MatchSource::Selector
                                                {
                                                    return Ok(());
                                                }
                                                let Some(selector) = d.selector.clone() else {
                                                    return Ok(());
                                                };
                                                let emitted = re.emit(
                                                    &d.r#ref.to_erased(),
                                                    ctx_sf,
                                                    ImportFlags::None,
                                                );
                                                let emitted = assert_successful_reference_emit(
                                                    emitted,
                                                    clazz.name_node,
                                                    if d.is_component {
                                                        "component"
                                                    } else {
                                                        "directive"
                                                    },
                                                )?;
                                                declarations.insert(
                                                    d.r#ref.node.clone(),
                                                    AnyUsedType::Directive(UsedDirective {
                                                        meta: R3DirectiveDependencyMetadata {
                                                            r#type: emitted.expression,
                                                            selector,
                                                            inputs: d.inputs.property_names(),
                                                            outputs: d.outputs.property_names(),
                                                            export_as: d.export_as.clone(),
                                                            is_component: d.is_component,
                                                        },
                                                        r#ref: d.r#ref.clone(),
                                                        imported_file: emitted.imported_file,
                                                    }),
                                                );
                                                Ok(())
                                            };
                                            match &scope {
                                                ComponentScope::NgModule(mod_scope) => {
                                                    for dep in &mod_scope.compilation.dependencies {
                                                        if let crate::scope::ScopeDependency::Directive(d) = dep {
                                                            emit_dir(
                                                                d,
                                                                &mut declarations,
                                                                &mut has_dir_deps,
                                                            )?;
                                                        }
                                                    }
                                                }
                                                ComponentScope::Standalone(st_scope) => {
                                                    for dep in &st_scope.dependencies {
                                                        match dep {
                                                            StandaloneScopeDependency::Directive(d) => {
                                                                emit_dir(
                                                                    d,
                                                                    &mut declarations,
                                                                    &mut has_dir_deps,
                                                                )?;
                                                            }
                                                            StandaloneScopeDependency::NgModule(m) => {
                                                                if whole_template_used.contains(&m.r#ref.node) {
                                                                    has_dir_deps = true;
                                                                }
                                                                if declarations.contains_key(&m.r#ref.node) {
                                                                    continue;
                                                                }
                                                                let emitted = re.emit(
                                                                    &m.r#ref.to_erased(),
                                                                    ctx_sf,
                                                                    ImportFlags::None,
                                                                );
                                                                let emitted =
                                                                    assert_successful_reference_emit(
                                                                        emitted,
                                                                        clazz.name_node,
                                                                        "NgModule",
                                                                    )?;
                                                                declarations.insert(
                                                                    m.r#ref.node.clone(),
                                                                    AnyUsedType::NgModule(UsedNgModule {
                                                                        meta: R3NgModuleDependencyMetadata {
                                                                            r#type: emitted.expression,
                                                                        },
                                                                        imported_file: emitted.imported_file,
                                                                    }),
                                                                );
                                                            }
                                                            StandaloneScopeDependency::Pipe(_) => {}
                                                        }
                                                    }
                                                }
                                            }
                                            for (&local_name, &pipe_meta) in &pipes_ref {
                                                if !whole_template_used.contains(&pipe_meta.r#ref.node)
                                                    || declarations.contains_key(&pipe_meta.r#ref.node)
                                                {
                                                    continue;
                                                }
                                                let emitted = re.emit(
                                                    &pipe_meta.r#ref.to_erased(),
                                                    ctx_sf,
                                                    ImportFlags::None,
                                                );
                                                let emitted = assert_successful_reference_emit(
                                                    emitted,
                                                    clazz.name_node,
                                                    "pipe",
                                                )?;
                                                declarations.insert(
                                                    pipe_meta.r#ref.node.clone(),
                                                    AnyUsedType::Pipe(UsedPipe {
                                                        meta: R3PipeDependencyMetadata {
                                                            r#type: emitted.expression,
                                                            name: local_name.to_owned(),
                                                        },
                                                        r#ref: pipe_meta.r#ref.clone(),
                                                        imported_file: emitted.imported_file,
                                                    }),
                                                );
                                            }
                                            Ok(declarations)
                                        };
                                        let pre_decls = Some(emit_decls());
                                        let slim_deps = ResolvedComponentDeps {
                                            all_dependencies: Vec::new(),
                                            eagerly_used,
                                            whole_template_used: IndexSet::new(),
                                            template_used_directives,
                                            template_used_pipes: template_used_pipes_set
                                                .into_iter()
                                                .collect(),
                                            defer_blocks,
                                            pipes: IndexMap::new(),
                                        };
                                        let bound_target: std::sync::Arc<
                                            dyn ngrs_compiler::render3::view::t2_api::BoundTarget<
                                                    DirectiveMeta,
                                                > + Send
                                                + Sync,
                                        > = std::sync::Arc::new(bound_concrete);

                                        chunk_out.push((
                                            clazz.clone(),
                                            (
                                                Some(scope),
                                                slim_deps,
                                                None,
                                                pre_decls,
                                                Some(has_dir_deps),
                                            ),
                                            Some(PreboundTcbEntry {
                                                bound_target,
                                                pipes: prepared_scope.pipes,
                                                schemas: prepared_scope.schemas,
                                                host_ctx,
                                            }),
                                        ));
                                        continue;
                                    }

                                    let (mut resolved_deps, overlap_diag) =
                                        compute_component_dependencies_pure(
                                            clazz,
                                            analysis.meta.directive.is_standalone,
                                            enable_hmr,
                                            analysis.raw_deferred_imports,
                                            analysis.foreign_imports.as_deref(),
                                            std::sync::Arc::clone(&analysis.meta.template.nodes),
                                            &scope,
                                        );
                                    let pre_decls = ref_emitter_opt.as_ref().and_then(|re| {
                                        let ctx_sf = get_source_file(clazz.node)?;
                                        Some(Self::compute_declarations_with_emitter(
                                            re,
                                            clazz,
                                            ctx_sf,
                                            &resolved_deps.all_dependencies,
                                            &resolved_deps.whole_template_used,
                                            &resolved_deps.pipes,
                                        ))
                                    });
                                    let pre_has_dirs = pre_decls.is_some().then(|| {
                                        let has = !analysis.meta.directive.is_standalone
                                            || resolved_deps.all_dependencies.iter().any(|dep| {
                                                matches!(
                                                    dep.kind(),
                                                    MetaKind::Directive | MetaKind::NgModule
                                                ) && resolved_deps
                                                    .whole_template_used
                                                    .contains(&dep.ref_().node)
                                            });
                                        resolved_deps.all_dependencies = Vec::new();
                                        resolved_deps.pipes = IndexMap::new();
                                        resolved_deps.whole_template_used = IndexSet::new();
                                        has
                                    });

                                    let bound_target: std::sync::Arc<
                                        dyn ngrs_compiler::render3::view::t2_api::BoundTarget<
                                                DirectiveMeta,
                                            > + Send
                                            + Sync,
                                    > = std::sync::Arc::new(bound_concrete);

                                    chunk_out.push((
                                        clazz.clone(),
                                        (
                                            Some(scope),
                                            resolved_deps,
                                            overlap_diag,
                                            pre_decls,
                                            pre_has_dirs,
                                        ),
                                        Some(PreboundTcbEntry {
                                            bound_target,
                                            pipes: prepared_scope.pipes,
                                            schemas: prepared_scope.schemas,
                                            host_ctx,
                                        }),
                                    ));
                                    continue;
                                }
                            }

                            let (mut resolved_deps, overlap_diag) = compute_component_dependencies_pure(
                                clazz,
                                analysis.meta.directive.is_standalone,
                                enable_hmr,
                                analysis.raw_deferred_imports,
                                analysis.foreign_imports.as_deref(),
                                std::sync::Arc::clone(&analysis.meta.template.nodes),
                                &scope,
                            );
                            let pre_decls = ref_emitter_opt.as_ref().and_then(|re| {
                                let ctx_sf = get_source_file(clazz.node)?;
                                Some(Self::compute_declarations_with_emitter(
                                    re,
                                    clazz,
                                    ctx_sf,
                                    &resolved_deps.all_dependencies,
                                    &resolved_deps.whole_template_used,
                                    &resolved_deps.pipes,
                                ))
                            });
                            let pre_has_dirs = pre_decls.is_some().then(|| {
                                let has = !analysis.meta.directive.is_standalone
                                    || resolved_deps.all_dependencies.iter().any(|dep| {
                                        matches!(
                                            dep.kind(),
                                            MetaKind::Directive | MetaKind::NgModule
                                        ) && resolved_deps
                                            .whole_template_used
                                            .contains(&dep.ref_().node)
                                    });
                                resolved_deps.all_dependencies = Vec::new();
                                resolved_deps.pipes = IndexMap::new();
                                resolved_deps.whole_template_used = IndexSet::new();
                                has
                            });
                            chunk_out.push((
                                clazz.clone(),
                                (
                                    Some(scope),
                                    resolved_deps,
                                    overlap_diag,
                                    pre_decls,
                                    pre_has_dirs,
                                ),
                                None,
                            ));
                        }
                        chunk_out
                    })
                    .collect()
            });

            let mut deps_cache = self.preresolved_deps_cache.borrow_mut();
            let mut tcb_cache = self.prebound_tcb_cache.borrow_mut();
            for (clazz, deps_res, tcb_opt) in fused {
                if let Some(tcb_entry) = tcb_opt {
                    tcb_cache.insert(clazz.clone(), tcb_entry);
                }
                deps_cache.insert(clazz, deps_res);
            }
            return;
        }

        let mut jobs: Vec<PreresolveJob> = Vec::with_capacity(items.len());
        for (clazz, analysis) in items {
            if analysis.is_poisoned && !use_poisoned {
                continue;
            }
            let Some(scope) = self.scope_reader.get_scope_for_component(clazz) else {
                continue;
            };
            jobs.push(PreresolveJob {
                clazz: clazz.clone(),
                is_standalone: analysis.meta.directive.is_standalone,
                enable_hmr,
                raw_deferred_imports: analysis.raw_deferred_imports,
                foreign_imports: analysis.foreign_imports.clone(),
                template_nodes: std::sync::Arc::clone(&analysis.meta.template.nodes),
                scope,
            });
        }
        if jobs.len() <= 4 {
            return;
        }
        let computed: Vec<(
            ClassDeclaration,
            (
                Option<ComponentScope>,
                ResolvedComponentDeps,
                Option<NgDiagnostic>,
                Option<Result<ComponentDeclarations, FatalDiagnosticError>>,
                Option<bool>,
            ),
        )> = crate::worker_pool().install(|| {
            jobs.into_par_iter()
                .map(|job| {
                    tsrs_ast::use_id_blocks();
                    let (deps, diag) = compute_component_dependencies_pure(
                        &job.clazz,
                        job.is_standalone,
                        job.enable_hmr,
                        job.raw_deferred_imports,
                        job.foreign_imports.as_deref(),
                        job.template_nodes,
                        &job.scope,
                    );
                    (job.clazz, (Some(job.scope), deps, diag, None, None))
                })
                .collect()
        });

        let mut cache = self.preresolved_deps_cache.borrow_mut();
        for (clazz, res) in computed {
            cache.insert(clazz, res);
        }
    }

    fn prebind_typecheck_parallel(&self, items: &[(ClassDeclaration, &Self::Analysis)]) {
        self.prebind_typecheck_parallel_with_scope(items, None);
    }

    fn prebind_typecheck_parallel_with_scope(
        &self,
        items: &[(ClassDeclaration, &Self::Analysis)],
        par_tc_scope_reg: Option<&(dyn TypeCheckScopeLookup + Sync)>,
    ) {
        use ngrs_compiler::render3::view::t2_api::{HostTarget, Target, TargetBinder};
        use ngrs_compiler::render3::view::t2_binder::R3TargetBinder;
        use rayon::prelude::*;

        struct PrebindJob {
            clazz: ClassDeclaration,
            prepared_scope: crate::scope::typecheck::PreparedTypeCheckScope,
            diag_nodes: std::sync::Arc<[ngrs_compiler::render3::r3_ast::Node]>,
            host_ctx: Option<crate::typecheck::api::HostBindingsContext>,
        }

        if self.options.compilation_mode == CompilationMode::Local || items.len() <= 4 {
            return;
        }

        let remaining_items: Vec<(ClassDeclaration, &Self::Analysis)> = {
            let existing = self.prebound_tcb_cache.borrow();
            items
                .iter()
                .filter(|(clazz, _)| !existing.contains_key(clazz))
                .map(|(clazz, analysis)| (clazz.clone(), *analysis))
                .collect()
        };
        if remaining_items.len() <= 4 {
            return;
        }
        let items = remaining_items.as_slice();

        let use_poisoned = self.options.use_poisoned_data;

        let computed: Vec<(ClassDeclaration, PreboundTcbEntry)> =
            if let Some(par_tc_reg) = par_tc_scope_reg {
                let type_check_host_bindings = self.options.type_check_host_bindings;
                crate::worker_pool().install(|| {
                    items
                        .par_iter()
                        .filter_map(|(clazz, analysis)| {
                            if !tsrs_ast::is_class_declaration(clazz.node)
                                || (analysis.is_poisoned && !use_poisoned)
                            {
                                return None;
                            }
                            tsrs_ast::use_id_blocks();
                            let prepared_scope = par_tc_reg
                                .prepare_type_check_scope(&Reference::new(clazz.clone()));
                            if prepared_scope.is_poisoned && !use_poisoned {
                                return None;
                            }
                            let host_el = type_check_host_bindings
                                .then(|| {
                                    ngrs_compiler::typecheck::create_host_element(
                                        ngrs_compiler::typecheck::HostElementOwnerType::Component,
                                        analysis.meta.directive.selector.as_deref(),
                                        super::super::directive::shared::create_source_span(
                                            clazz.name_node,
                                        ),
                                        &analysis.host_binding_nodes.host_object_literal_bindings,
                                        &analysis.host_binding_nodes.host_binding_decorators,
                                        &analysis.host_binding_nodes.host_listener_decorators,
                                    )
                                })
                                .flatten();
                            let host_ctx =
                                host_el.map(|he| crate::typecheck::api::HostBindingsContext {
                                    node: he,
                                    directives: prepared_scope
                                        .directives_on_host
                                        .clone()
                                        .unwrap_or_default(),
                                    source_mapping:
                                        crate::typecheck::api::TemplateSourceMapping::Direct {
                                            node: clazz.name_node,
                                        },
                                });
                            let matcher = prepared_scope.build_or_share_selector_matcher();
                            let binder = R3TargetBinder::new(
                                matcher.as_deref(),
                                prepared_scope.t2_foreign_matcher.as_ref(),
                            );
                            let target = Target {
                                template: Some(std::sync::Arc::clone(
                                    &analysis.template.diag_nodes,
                                )),
                                host: host_ctx.as_ref().map(|h| HostTarget {
                                    node: h.node.clone(),
                                    directives: h.directives.clone(),
                                }),
                            };
                            let bound_target: std::sync::Arc<
                                dyn ngrs_compiler::render3::view::t2_api::BoundTarget<DirectiveMeta>
                                    + Send
                                    + Sync,
                            > = std::sync::Arc::new(binder.bind(target));
                            Some((
                                clazz.clone(),
                                PreboundTcbEntry {
                                    bound_target,
                                    pipes: prepared_scope.pipes,
                                    schemas: prepared_scope.schemas,
                                    host_ctx,
                                },
                            ))
                        })
                        .collect()
                })
            } else {
                let Some(tc_scope_reg) = self.type_check_scope_registry else {
                    return;
                };
                let mut jobs: Vec<PrebindJob> = Vec::with_capacity(items.len());
                for (clazz, analysis) in items {
                    if !tsrs_ast::is_class_declaration(clazz.node)
                        || (analysis.is_poisoned && !use_poisoned)
                    {
                        continue;
                    }
                    let prepared_scope =
                        tc_scope_reg.prepare_type_check_scope(&Reference::new(clazz.clone()));
                    if prepared_scope.is_poisoned && !use_poisoned {
                        continue;
                    }
                    let host_el = self.create_type_check_host_element(clazz, analysis);
                    let host_ctx = host_el.map(|he| crate::typecheck::api::HostBindingsContext {
                        node: he,
                        directives: prepared_scope
                            .directives_on_host
                            .clone()
                            .unwrap_or_default(),
                        source_mapping: crate::typecheck::api::TemplateSourceMapping::Direct {
                            node: clazz.name_node,
                        },
                    });
                    jobs.push(PrebindJob {
                        clazz: clazz.clone(),
                        prepared_scope,
                        diag_nodes: std::sync::Arc::clone(&analysis.template.diag_nodes),
                        host_ctx,
                    });
                }
                if jobs.len() <= 4 {
                    return;
                }
                crate::worker_pool().install(|| {
                    jobs.into_par_iter()
                        .map(|job| {
                            tsrs_ast::use_id_blocks();
                            let matcher = job.prepared_scope.build_or_share_selector_matcher();
                            let binder = R3TargetBinder::new(
                                matcher.as_deref(),
                                job.prepared_scope.t2_foreign_matcher.as_ref(),
                            );
                            let target = Target {
                                template: Some(job.diag_nodes),
                                host: job.host_ctx.as_ref().map(|h| HostTarget {
                                    node: h.node.clone(),
                                    directives: h.directives.clone(),
                                }),
                            };
                            let bound_target: std::sync::Arc<
                                dyn ngrs_compiler::render3::view::t2_api::BoundTarget<DirectiveMeta>
                                    + Send
                                    + Sync,
                            > = std::sync::Arc::new(binder.bind(target));
                            (
                                job.clazz,
                                PreboundTcbEntry {
                                    bound_target,
                                    pipes: job.prepared_scope.pipes,
                                    schemas: job.prepared_scope.schemas,
                                    host_ctx: job.host_ctx,
                                },
                            )
                        })
                        .collect()
                })
            };

        let mut cache = self.prebound_tcb_cache.borrow_mut();
        for (clazz, entry) in computed {
            cache.insert(clazz, entry);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn analyze_component_parallel_worker<H: ReflectionHost + ?Sized>(
    node: &ClassDeclaration,
    decorator: &Decorator,
    containing_file: &str,
    reflector: &H,
    evaluator: &PartialEvaluator<'_, H>,
    ref_emitter: &ReferenceEmitter<'_>,
    references_registry: &dyn ReferencesRegistry,
    dep_tracker: Option<&dyn DependencyTracker>,
    resource_loader: &dyn ComponentResourceLoader,
    import_tracker: &ImportedSymbolsTracker,
    options: &ComponentHandlerOptions,
    default_selector: &str,
    preanalyzed_tpl: ParsedTemplateWithSource,
) -> Result<AnalysisOutput<ComponentAnalysisData>, FatalDiagnosticError> {
    let extract_cfg = ExtractDirectiveConfig {
        is_core: options.is_core,
        annotate_for_closure_compiler: options.annotate_for_closure_compiler,
        compilation_mode: options.compilation_mode,
        default_selector: Some(default_selector.to_owned()),
        strict_standalone: options.strict_standalone,
        implicit_standalone_value: options.implicit_standalone_value,
        emit_declaration_only: options.emit_declaration_only,
        legacy_optional_chaining: options.legacy_optional_chaining,
        enable_css_var_namespacing: options.enable_css_var_namespacing,
    };
    let directive_outcome = extract_directive_metadata(
        node,
        decorator,
        reflector.as_reflection_host(),
        import_tracker,
        evaluator,
        ref_emitter,
        references_registry,
        &extract_cfg,
    )?;

    let dir_data = match directive_outcome {
        DirectiveMetadataResult::JitForced => {
            return Ok(AnalysisOutput::default());
        }
        DirectiveMetadataResult::Extracted(data) => *data,
    };

    let mut diagnostics: Vec<NgDiagnostic> = dir_data.diagnostics;
    let mut is_poisoned = false;
    let component = dir_data.decorator;
    let directive_meta = dir_data.metadata;

    let encapsulation = resolve_enum_value(
        evaluator,
        &component,
        "encapsulation",
        "ViewEncapsulation",
        options.is_core,
    )?
    .map_or(ViewEncapsulation::Emulated, num_to_view_encapsulation);

    let change_detection = resolve_enum_value(
        evaluator,
        &component,
        "changeDetection",
        "ChangeDetectionStrategy",
        options.is_core,
    )?
    .map(|n| R3ChangeDetectionMetadata::Strategy(num_to_change_detection_strategy(n)));

    let mut animations: Option<Expression> = None;
    let mut legacy_animation_trigger_names = None;
    if let Some(&anim_expr) = component.get("animations") {
        animations = Some(Expression::WrappedNode(WrappedNodeExpr::new(anim_expr)));
        let anim_resolver = legacy_animation_trigger_resolver();
        let anim_val = evaluator.evaluate_with_resolver(anim_expr, Some(&anim_resolver));
        let mut names = ngrs_compiler::render3::view::t2_api::LegacyAnimationTriggerNames {
            includes_dynamic_animations: false,
            static_trigger_names: Vec::new(),
        };
        collect_legacy_animation_names(&anim_val, &mut names);
        legacy_animation_trigger_names = Some(names);
    }

    let containing_abs = safe_abs_path(containing_file);
    let relative_context_file_path = options
        .root_dirs
        .iter()
        .fold(None::<String>, |prev, root_dir| {
            let candidate = if is_file_system_configured() {
                relative(&safe_abs_path(root_dir), &containing_abs).into_string()
            } else {
                posix_relative(root_dir, containing_abs.as_str()).into_string()
            };
            match prev {
                None => Some(candidate),
                Some(p) if candidate.len() < p.len() => Some(candidate),
                Some(p) => Some(p),
            }
        })
        .unwrap_or_else(|| containing_file.to_owned());

    let mut view_providers_requiring_factory = None;
    let mut wrapped_view_providers = None;
    if let Some(&vp_expr) = component.get("viewProviders") {
        view_providers_requiring_factory = Some(resolve_providers_requiring_factory(
            vp_expr,
            reflector,
            evaluator,
        ));
        let wrapped = if options.annotate_for_closure_compiler {
            wrap_function_expressions_in_parens(vp_expr, &tsrs_ast::NodeFactory::default())
        } else {
            vp_expr
        };
        wrapped_view_providers = Some(Expression::WrappedNode(WrappedNodeExpr::new(wrapped)));
    }

    let providers_requiring_factory = component
        .get("providers")
        .map(|&p_expr| resolve_providers_requiring_factory(p_expr, reflector, evaluator));

    let mut resolved_imports = None;
    let mut foreign_imports = None;
    let raw_imports = component.get("imports").copied();
    let raw_foreign_imports = component.get("foreignImports").copied();

    if (raw_imports.is_some() || raw_foreign_imports.is_some()) && !directive_meta.is_standalone {
        let (field_name, field_expr) = if let Some(e) = raw_imports {
            ("imports", e)
        } else {
            ("foreignImports", raw_foreign_imports.unwrap())
        };
        diagnostics.push(make_diagnostic(
            ErrorCode::ComponentNotStandalone,
            field_expr,
            format!("'{field_name}' is only valid on a component that is standalone."),
            Some(vec![make_related_information(
                node.name_node,
                "Did you forget to add 'standalone: true' to this @Component?",
            )]),
        ));
        is_poisoned = true;
    } else if raw_imports.is_some() || raw_foreign_imports.is_some() {
        let mut import_diags: Vec<NgDiagnostic> = Vec::new();

        if let Some(raw_foreign) = raw_foreign_imports
            && !options.emit_declaration_only
        {
            let extracted = extract_foreign_imports_from_ast(raw_foreign);
            import_diags.extend(extracted.diagnostics);
            foreign_imports = Some(extracted.foreign_imports);
        }

        if let Some(expr) = raw_imports {
            let mut fast_cached_ok = false;
            if is_array_literal_expression(expr) {
                let elems = expr.as_array_literal_expression().elements().nodes();
                if elems.iter().all(|&el| tsrs_ast::is_identifier(el)) {
                    let mut fast_vals = Vec::with_capacity(elems.len());
                    let mut all_cls_or_arr = true;
                    for &el in elems {
                        let v = evaluator.evaluate(el);
                        match &v {
                            crate::partial_evaluator::ResolvedValue::Reference(r)
                                if reflector.is_class(r.node) =>
                            {
                                fast_vals.push(v);
                            }
                            crate::partial_evaluator::ResolvedValue::Array(arr)
                                if arr.iter().all(|item| {
                                    matches!(
                                        item,
                                        crate::partial_evaluator::ResolvedValue::Reference(r)
                                            if reflector.is_class(r.node)
                                    )
                                }) =>
                            {
                                fast_vals.push(v);
                            }
                            _ => {
                                all_cls_or_arr = false;
                                break;
                            }
                        }
                    }
                    if all_cls_or_arr {
                        let flat = validate_and_flatten_component_imports(
                            &crate::partial_evaluator::ResolvedValue::Array(fast_vals),
                            expr,
                            false,
                        );
                        import_diags.extend(flat.diagnostics);
                        resolved_imports = Some(flat.imports);
                        fast_cached_ok = true;
                    }
                }
            }
            if !fast_cached_ok {
                let mwp_resolver =
                    create_module_with_providers_resolver(reflector, options.is_core);
                let ffr = create_forward_ref_resolver(options.is_core);
                let import_resolvers = combine_resolvers(vec![&mwp_resolver, &ffr]);
                let imported = evaluator.evaluate_with_resolver(expr, Some(&import_resolvers));
                if let Some(fatal) = mwp_resolver.take_fatal_error() {
                    return Err(fatal);
                }
                let flat = validate_and_flatten_component_imports(&imported, expr, false);
                import_diags.extend(flat.diagnostics);
                resolved_imports = Some(flat.imports);
            }
        }

        if !import_diags.is_empty() {
            is_poisoned = true;
            diagnostics.extend(import_diags);
        }
    }

    let schemas: Option<Vec<SchemaMetadata>> = if let Some(&schemas_expr) = component.get("schemas")
    {
        if !directive_meta.is_standalone {
            diagnostics.push(make_diagnostic(
                ErrorCode::ComponentNotStandalone,
                schemas_expr,
                "'schemas' is only valid on a component that is standalone.",
                None,
            ));
            None
        } else {
            Some(extract_schemas(schemas_expr, evaluator, "Component")?)
        }
    } else if directive_meta.is_standalone {
        Some(Vec::new())
    } else {
        None
    };

    let host_binding_nodes = super::metadata::HostBindingNodes {
        host_object_literal_bindings: dir_data.host_binding_nodes.host_object_literal_bindings,
        host_binding_decorators: dir_data.host_binding_nodes.host_binding_decorators,
        host_listener_decorators: dir_data.host_binding_nodes.host_listener_decorators,
        raw_nodes: dir_data.host_binding_nodes.raw_nodes,
    };
    let host_binding_resources = extract_host_binding_resources(&host_binding_nodes);

    let extracted_res = extract_component_resources(
        node,
        decorator,
        &component,
        containing_file,
        evaluator,
        dep_tracker,
        resource_loader,
        None,
        Some(host_binding_resources),
        options.default_preserve_whitespaces,
        options.extract_template_options(),
        options.compilation_mode,
        options.external_runtime_styles,
        Some(preanalyzed_tpl),
        None,
    )?;

    diagnostics.extend(extracted_res.diagnostics);
    is_poisoned |= extracted_res.is_poisoned;

    let template = extracted_res.template;
    let styles = extracted_res.styles;
    let external_styles = extracted_res.external_styles;

    if let Some(&anim_expr) = component.get("animations") {
        let anim_analysis = analyze_template_for_animations(template.nodes());
        if anim_analysis.has_animations {
            diagnostics.push(make_diagnostic(
                ErrorCode::ComponentAnimationsConflict,
                anim_expr,
                "A component cannot have both the '@Component.animations' property (legacy animations) and use 'animate.enter' or 'animate.leave' in the template.",
                None,
            ));
            is_poisoned = true;
        }
    }

    let foreign_matcher = create_foreign_component_matcher(foreign_imports.as_deref());
    let foreign_diags = analyze_foreign_component_features(&template, foreign_matcher.as_ref());
    if !foreign_diags.is_empty() {
        is_poisoned = true;
        diagnostics.extend(foreign_diags);
    }

    if (encapsulation == ViewEncapsulation::ShadowDom
        || encapsulation == ViewEncapsulation::ExperimentalIsolatedShadowDom)
        && let Some(sel) = directive_meta.selector.as_deref()
        && let Some(sel_error) = check_custom_element_selector_for_errors(sel)
    {
        diagnostics.push(make_diagnostic(
            ErrorCode::ComponentInvalidShadowDomSelector,
            component.get("selector").copied().unwrap_or(decorator.node),
            sel_error,
            None,
        ));
    }

    let tpl_path_for_rel = extracted_res
        .resources
        .template
        .as_ref()
        .and_then(|r| r.path.as_ref().map(|p| p.as_str().to_owned()))
        .unwrap_or_else(|| containing_file.to_owned());
    let canonical_fn =
        |p: &str| get_canonical_file_name(p, options.use_case_sensitive_file_names);
    let relative_template_path =
        get_project_relative_path(&tpl_path_for_rel, &options.root_dirs, canonical_fn);

    let class_metadata = if options.include_class_metadata {
        let undecorated_extractor = get_directive_undecorated_metadata_extractor(
            reflector.as_reflection_host(),
            import_tracker,
        );
        let undecorated_err: RefCell<Option<FatalDiagnosticError>> = RefCell::new(None);
        let res = extract_class_metadata(
            node,
            reflector,
            options.is_core,
            options.annotate_for_closure_compiler,
            |dec| transform_decorator_resources(dec, &component, &styles, &template),
            |member| match undecorated_extractor(member) {
                Ok(v) => v,
                Err(e) => {
                    if undecorated_err.borrow().is_none() {
                        *undecorated_err.borrow_mut() = Some(e);
                    }
                    None
                }
            },
        )?;
        if let Some(err) = undecorated_err.into_inner() {
            return Err(err);
        }
        res
    } else {
        None
    };

    let class_debug_info = extract_class_debug_info(
        node,
        options.effective_hmr_root_dirs(),
        canonical_fn,
        options.forbid_orphan_rendering,
    );

    let type_check_meta =
        extract_directive_type_check_meta(node, &dir_data.inputs, reflector.as_reflection_host());
    let base_class = read_base_class(node, reflector.as_reflection_host());

    let meta = R3ComponentMetadata {
        directive: directive_meta,
        template: template.to_r3_template_metadata(),
        declarations: Vec::new(),
        defer: R3ComponentDeferMetadata::PerBlock { blocks: Vec::new() },
        declaration_list_emit_mode: DeclarationListEmitMode::Direct,
        styles,
        external_styles: Some(external_styles),
        encapsulation,
        animations,
        view_providers: wrapped_view_providers,
        relative_context_file_path,
        i18n_use_external_ids: options.i18n_use_external_ids,
        change_detection,
        relative_template_path,
        has_directive_dependencies: true,
        raw_imports: raw_imports.map(|e| Expression::WrappedNode(WrappedNodeExpr::new(e))),
        foreign_imports: None,
        enable_template_source_locations: Some(options.enable_template_source_locations),
    };

    let is_standalone = meta.directive.is_standalone;

    Ok(AnalysisOutput {
        analysis: Some(ComponentAnalysisData {
            meta,
            base_class,
            type_check_meta,
            template,
            class_metadata,
            class_debug_info,
            inputs: dir_data.inputs,
            input_field_names_from_metadata_array: dir_data.input_field_names_from_metadata_array,
            outputs: dir_data.outputs,
            providers_requiring_factory,
            view_providers_requiring_factory,
            resources: extracted_res.resources,
            style_urls: Some(extracted_res.style_urls),
            inline_styles: extracted_res.inline_styles,
            is_poisoned,
            legacy_animation_trigger_names,
            raw_imports,
            resolved_imports,
            foreign_imports,
            raw_deferred_imports: None,
            resolved_deferred_imports: None,
            resolved_deferred_imports_by_block: None,
            explicitly_deferred_types: None,
            explicitly_deferred_types_by_block: None,
            schemas,
            decorator: Some(decorator.node),
            decorator_fields: component,
            host_directives: dir_data.host_directives,
            raw_host_directives: dir_data.raw_host_directives,
            host_binding_nodes,
        }),
        diagnostics: (!diagnostics.is_empty()).then_some(diagnostics),
        is_standalone,
    })
}
