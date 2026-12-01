//! `@Directive` decorator handler (`DirectiveDecoratorHandler`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/annotations/directive/src/handler.ts`.

use std::cell::RefCell;

use indexmap::IndexSet;
use ngrs_compiler::constant_pool::ConstantPool;
use ngrs_compiler::property_mapping::{ClassPropertyMapping, InputOrOutput};
use ngrs_compiler::render3::partial::{
    compile_declare_class_metadata, compile_declare_directive_from_metadata,
};
use ngrs_compiler::render3::r3_class_metadata_compiler::{
    R3ClassMetadata, compile_class_metadata,
};
use ngrs_compiler::render3::r3_factory::FactoryTarget;
use ngrs_compiler::render3::view::api::R3DirectiveMetadata;
use ngrs_compiler::render3::view::compiler::compile_directive_from_metadata;
use ngrs_compiler::render3::view::template::make_binding_parser;
use ngrs_compiler::typecheck::{HostElementOwnerType, create_host_element};
use ngrs_compiler::render3::r3_ast::HostElement;
use tsrs_ast::{Node, is_class_declaration};
use tsrs_core::P;

use crate::diagnostics::FatalDiagnosticError;
use crate::imports::{ImportedSymbolsTracker, Reference, ReferenceEmitter};
use crate::incremental::semantic_graph::{SemanticDepGraphUpdater, SemanticSymbolRef};
use crate::metadata::{
    BaseClass, DirectiveMeta, DirectiveResources, DirectiveTypeCheckMeta, HostDirectiveMeta,
    InputMapping, MetadataReader, MetadataRegistry, ResourceRegistry,
};
use crate::partial_evaluator::PartialEvaluator;
use crate::perf::{PerfEvent, PerfRecorder};
use crate::reflection::{
    ClassDeclaration, ClassMember, ClassMemberKind, Decorator, ReflectionHost,
};
use crate::scope::{LocalModuleScopeRegistry, TypeCheckScopeLookup};

use super::shared::{
    AnalysisOutput, CompilationMode, CompileResult, DecoratorHandler, DetectResult,
    DirectiveMetadataResult, ExtractDirectiveConfig, HandlerPrecedence, HostBindingNodes,
    InjectableMeta, InjectableRegistry, JitDeclarationRegistry, ReferencesRegistry, ResolveResult,
    compile_declare_factory, compile_input_transform_fields, compile_ng_factory_def_field,
    compile_results, create_source_span, directive_deps_to_factory_deps, extract_class_metadata,
    extract_directive_metadata, extract_host_binding_resources, find_angular_decorator,
    get_directive_diagnostics, get_directive_undecorated_metadata_extractor,
    get_provider_diagnostics, get_undecorated_class_with_angular_features_diagnostic,
    is_angular_decorator, resolve_providers_requiring_factory, to_factory_metadata,
    validate_host_directives,
};
use super::symbol::{DirectiveSymbol, create_directive_symbol};

const FIELD_DECORATORS: &[&str] = &[
    "Input",
    "Output",
    "ViewChild",
    "ViewChildren",
    "ContentChild",
    "ContentChildren",
    "HostBinding",
    "HostListener",
];

const LIFECYCLE_HOOKS: &[&str] = &[
    "ngOnChanges",
    "ngOnInit",
    "ngOnDestroy",
    "ngDoCheck",
    "ngAfterViewInit",
    "ngAfterViewChecked",
    "ngAfterContentInit",
    "ngAfterContentChecked",
];

/// Analyzed metadata produced by [`DirectiveDecoratorHandler::analyze`].
///
/// Mirrors `DirectiveHandlerData` in `directive/src/handler.ts`.
#[derive(Debug, Clone, PartialEq)]
pub struct DirectiveHandlerData {
    pub base_class: Option<BaseClass>,
    pub type_check_meta: DirectiveTypeCheckMeta,
    pub meta: R3DirectiveMetadata,
    pub directive_meta: DirectiveMeta,
    pub class_metadata: Option<R3ClassMetadata>,
    pub providers_requiring_factory: Option<Vec<Reference<ClassDeclaration>>>,
    pub raw_providers: Option<P<Node>>,
    pub inputs: ClassPropertyMapping<InputMapping>,
    pub input_field_names_from_metadata_array: IndexSet<String>,
    pub outputs: ClassPropertyMapping<InputOrOutput>,
    pub is_poisoned: bool,
    pub is_structural: bool,
    pub has_signals: bool,
    pub decorator: Option<P<Node>>,
    pub host_directives: Option<Vec<HostDirectiveMeta>>,
    pub raw_host_directives: Option<P<Node>>,
    pub host_binding_nodes: HostBindingNodes,
    pub resources: DirectiveResources,
}

/// Configuration options for [`DirectiveDecoratorHandler`].
#[derive(Debug, Clone)]
pub struct DirectiveHandlerOptions {
    pub is_core: bool,
    pub strict_ctor_deps: bool,
    pub annotate_for_closure_compiler: bool,
    pub include_class_metadata: bool,
    pub compilation_mode: CompilationMode,
    pub strict_standalone: bool,
    /// Defaults to `true` per modern Angular (`standalone: true` unless `standalone: false`).
    pub implicit_standalone_value: bool,
    pub use_poisoned_data: bool,
    pub type_check_host_bindings: bool,
    pub emit_declaration_only: bool,
    pub legacy_optional_chaining: bool,
    pub enable_css_var_namespacing: bool,
}

impl Default for DirectiveHandlerOptions {
    fn default() -> Self {
        Self {
            is_core: false,
            strict_ctor_deps: false,
            annotate_for_closure_compiler: false,
            include_class_metadata: true,
            compilation_mode: CompilationMode::Full,
            strict_standalone: false,
            implicit_standalone_value: true,
            use_poisoned_data: true,
            type_check_host_bindings: true,
            emit_declaration_only: false,
            legacy_optional_chaining: false,
            enable_css_var_namespacing: false,
        }
    }
}

/// Decorator handler compiling `@Directive` declarations to `ɵfac` + `ɵdir` (full/local) or
/// `ɵfac` + `ɵɵngDeclareDirective` (partial).
///
/// Mirrors `DirectiveDecoratorHandler` in
/// `@angular/compiler-cli/src/ngtsc/annotations/directive/src/handler.ts`.
pub struct DirectiveDecoratorHandler<'a> {
    reflector: &'a dyn ReflectionHost,
    evaluator: &'a PartialEvaluator<'a, dyn ReflectionHost>,
    meta_registry: &'a dyn MetadataRegistry,
    meta_reader: &'a dyn MetadataReader,
    scope_registry: Option<&'a LocalModuleScopeRegistry<'a>>,
    type_check_scope_registry: Option<&'a dyn TypeCheckScopeLookup>,
    injectable_registry: &'a dyn InjectableRegistry,
    ref_emitter: &'a ReferenceEmitter<'a>,
    references_registry: &'a dyn ReferencesRegistry,
    import_tracker: &'a ImportedSymbolsTracker,
    jit_declaration_registry: &'a JitDeclarationRegistry,
    resource_registry: &'a ResourceRegistry,
    perf: &'a dyn PerfRecorder,
    semantic_dep_graph_updater: Option<&'a RefCell<SemanticDepGraphUpdater>>,
    options: DirectiveHandlerOptions,
}

impl<'a> DirectiveDecoratorHandler<'a> {
    /// Creates a new [`DirectiveDecoratorHandler`].
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        reflector: &'a dyn ReflectionHost,
        evaluator: &'a PartialEvaluator<'a, dyn ReflectionHost>,
        meta_registry: &'a dyn MetadataRegistry,
        meta_reader: &'a dyn MetadataReader,
        injectable_registry: &'a dyn InjectableRegistry,
        ref_emitter: &'a ReferenceEmitter<'a>,
        references_registry: &'a dyn ReferencesRegistry,
        import_tracker: &'a ImportedSymbolsTracker,
        jit_declaration_registry: &'a JitDeclarationRegistry,
        resource_registry: &'a ResourceRegistry,
        perf: &'a dyn PerfRecorder,
        semantic_dep_graph_updater: Option<&'a RefCell<SemanticDepGraphUpdater>>,
        options: DirectiveHandlerOptions,
    ) -> Self {
        Self {
            reflector,
            evaluator,
            meta_registry,
            meta_reader,
            scope_registry: None,
            type_check_scope_registry: None,
            injectable_registry,
            ref_emitter,
            references_registry,
            import_tracker,
            jit_declaration_registry,
            resource_registry,
            perf,
            semantic_dep_graph_updater,
            options,
        }
    }

    /// Attaches a [`LocalModuleScopeRegistry`] so `DecoratorHandler::resolve` checks for duplicate
    /// `NgModule` declarations.
    #[must_use]
    pub fn with_scope_registry(mut self, scope_registry: &'a LocalModuleScopeRegistry<'a>) -> Self {
        self.scope_registry = Some(scope_registry);
        self
    }

    /// Attaches a [`TypeCheckScopeLookup`] enabling `DecoratorHandler::type_check` for directive
    /// host bindings.
    #[must_use]
    pub fn with_type_check_scope_registry(
        mut self,
        type_check_scope_registry: &'a dyn TypeCheckScopeLookup,
    ) -> Self {
        self.type_check_scope_registry = Some(type_check_scope_registry);
        self
    }

    /// Handler precedence (`HandlerPrecedence::Primary`).
    #[inline]
    pub const fn precedence(&self) -> HandlerPrecedence {
        HandlerPrecedence::Primary
    }

    /// Handler diagnostic/registration name (`"DirectiveDecoratorHandler"`).
    #[inline]
    pub const fn name(&self) -> &'static str {
        "DirectiveDecoratorHandler"
    }

    /// Returns the handler configuration options.
    #[inline]
    pub const fn options(&self) -> &DirectiveHandlerOptions {
        &self.options
    }

    /// Detects `@Directive` on `node`, or an undecorated class using Angular field decorators or
    /// lifecycle hooks.
    pub fn detect(
        &self,
        node: &ClassDeclaration,
        decorators: Option<&[Decorator]>,
    ) -> Option<DetectResult<Option<Decorator>>> {
        match decorators {
            None | Some([]) => {
                let angular_field = self.find_class_field_with_angular_features(node)?;
                Some(DetectResult {
                    trigger: angular_field.node,
                    decorator: None,
                    metadata: None,
                })
            }
            Some(decs) => {
                let decorator =
                    find_angular_decorator(decs, "Directive", self.options.is_core)?.clone();
                Some(DetectResult {
                    trigger: Some(decorator.node),
                    decorator: Some(decorator.clone()),
                    metadata: Some(decorator),
                })
            }
        }
    }

    /// Analyzes `@Directive` metadata and class members into [`DirectiveHandlerData`].
    pub fn analyze(
        &self,
        node: &ClassDeclaration,
        decorator: Option<&Decorator>,
    ) -> Result<AnalysisOutput<DirectiveHandlerData>, FatalDiagnosticError> {
        let Some(decorator) = decorator else {
            if self.options.is_core {
                return Ok(AnalysisOutput::default());
            }
            return Ok(AnalysisOutput::errors(vec![
                get_undecorated_class_with_angular_features_diagnostic(node),
            ]));
        };

        self.perf.event_count(PerfEvent::AnalyzeDirective);

        let extract_cfg = ExtractDirectiveConfig {
            is_core: self.options.is_core,
            annotate_for_closure_compiler: self.options.annotate_for_closure_compiler,
            compilation_mode: self.options.compilation_mode,
            default_selector: None,
            strict_standalone: self.options.strict_standalone,
            implicit_standalone_value: self.options.implicit_standalone_value,
            emit_declaration_only: self.options.emit_declaration_only,
            legacy_optional_chaining: self.options.legacy_optional_chaining,
            enable_css_var_namespacing: self.options.enable_css_var_namespacing,
        };

        let extracted = match extract_directive_metadata(
            node,
            decorator,
            self.reflector,
            self.import_tracker,
            self.evaluator,
            self.ref_emitter,
            self.references_registry,
            &extract_cfg,
        )? {
            DirectiveMetadataResult::JitForced => {
                self.jit_declaration_registry.mark_for_jit(node.clone());
                return Ok(AnalysisOutput::default());
            }
            DirectiveMetadataResult::Extracted(boxed) => *boxed,
        };

        let raw_providers = extracted.decorator.get("providers").copied();
        let providers_requiring_factory = raw_providers.map(|raw_prov| {
            resolve_providers_requiring_factory(raw_prov, self.reflector, self.evaluator)
        });

        let undecorated_extractor =
            get_directive_undecorated_metadata_extractor(self.reflector, self.import_tracker);
        let class_metadata = if self.options.include_class_metadata {
            extract_class_metadata(
                node,
                self.reflector,
                self.options.is_core,
                self.options.annotate_for_closure_compiler,
                Some(undecorated_extractor.as_ref()),
            )?
        } else {
            None
        };

        let base_class = extracted.directive_meta.base_class.clone();
        let type_check_meta = extracted.directive_meta.type_check_meta();
        let host_binding_resources = extract_host_binding_resources(&extracted.host_binding_nodes);
        let is_standalone = extracted.metadata.is_standalone;
        let data = DirectiveHandlerData {
            base_class,
            type_check_meta,
            meta: extracted.metadata,
            directive_meta: extracted.directive_meta,
            class_metadata,
            providers_requiring_factory,
            raw_providers,
            inputs: extracted.inputs,
            input_field_names_from_metadata_array: extracted
                .input_field_names_from_metadata_array,
            outputs: extracted.outputs,
            is_poisoned: false,
            is_structural: extracted.is_structural,
            has_signals: extracted.has_signals,
            decorator: Some(decorator.node),
            host_directives: extracted.host_directives,
            raw_host_directives: extracted.raw_host_directives,
            host_binding_nodes: extracted.host_binding_nodes,
            resources: DirectiveResources {
                template: None,
                styles: None,
                host_bindings: Some(host_binding_resources),
            },
        };

        let out = if extracted.diagnostics.is_empty() {
            AnalysisOutput::of(data)
        } else {
            AnalysisOutput::with_diagnostics(data, extracted.diagnostics)
        };
        Ok(out.with_standalone(is_standalone))
    }

    /// Creates the incremental [`DirectiveSymbol`] for `node` and `analysis`.
    pub fn symbol(
        &self,
        node: &ClassDeclaration,
        analysis: &DirectiveHandlerData,
    ) -> DirectiveSymbol {
        create_directive_symbol(
            node.clone(),
            analysis.meta.selector.clone(),
            analysis.inputs.clone(),
            analysis.outputs.clone(),
            analysis.meta.export_as.clone(),
            analysis.type_check_meta.clone(),
        )
    }

    /// Registers `DirectiveMeta`, `DirectiveResources`, and `InjectableMeta` into the compilation
    /// registries.
    pub fn register(&self, node: &ClassDeclaration, analysis: &DirectiveHandlerData) {
        let mut dir_meta = analysis.directive_meta.clone();
        dir_meta.is_component = false;
        dir_meta.is_poisoned = analysis.is_poisoned;
        self.meta_registry.register_directive_metadata(dir_meta);

        self.resource_registry
            .register_resources(analysis.resources.clone(), node.clone());

        self.injectable_registry.register_injectable(
            node.clone(),
            InjectableMeta {
                ctor_deps: directive_deps_to_factory_deps(&analysis.meta.deps),
            },
        );
    }

    /// Constructs the [`HostElement`] AST for host-binding type-checking on `node`, if enabled and
    /// applicable.
    pub fn create_type_check_host_element(
        &self,
        node: &ClassDeclaration,
        meta: &DirectiveHandlerData,
    ) -> Option<HostElement> {
        if !self.options.type_check_host_bindings {
            return None;
        }
        if !is_class_declaration(node.node)
            || (meta.is_poisoned && !self.options.use_poisoned_data)
        {
            return None;
        }
        create_host_element(
            HostElementOwnerType::Directive,
            meta.meta.selector.as_deref(),
            create_source_span(node.name_node),
            &meta.host_binding_nodes.host_object_literal_bindings,
            &meta.host_binding_nodes.host_binding_decorators,
            &meta.host_binding_nodes.host_listener_decorators,
        )
    }

    /// Performs whole-program resolution checks without a `LocalModuleScopeRegistry` (providers,
    /// constructor inheritance, `hostDirectives` forwarding validation, and semantic base-class
    /// linking).
    pub fn resolve(
        &self,
        node: &ClassDeclaration,
        analysis: &DirectiveHandlerData,
        symbol: Option<&DirectiveSymbol>,
    ) -> ResolveResult<()> {
        self.resolve_with_scope(node, analysis, symbol, None)
    }

    /// Performs whole-program resolution checks including duplicate `NgModule` declaration checks
    /// against `scope_registry`.
    pub fn resolve_with_scope(
        &self,
        node: &ClassDeclaration,
        analysis: &DirectiveHandlerData,
        symbol: Option<&DirectiveSymbol>,
        scope_registry: Option<&LocalModuleScopeRegistry<'_>>,
    ) -> ResolveResult<()> {
        if self.options.compilation_mode == CompilationMode::Local {
            return ResolveResult::default();
        }

        if let (Some(updater), Some(sym), Some(BaseClass::Reference(base_ref))) = (
            self.semantic_dep_graph_updater,
            symbol,
            &analysis.base_class,
        ) {
            let base_sym = updater.borrow_mut().get_symbol(base_ref.node.clone());
            sym.set_base_class(Some(base_sym));
        }

        let mut diagnostics = Vec::new();

        if let (Some(prov_classes), Some(raw_prov)) = (
            &analysis.providers_requiring_factory,
            analysis.raw_providers,
        ) {
            diagnostics.extend(get_provider_diagnostics(
                prov_classes,
                raw_prov,
                self.injectable_registry,
            ));
        }

        diagnostics.extend(get_directive_diagnostics(
            node,
            self.injectable_registry,
            self.reflector,
            scope_registry,
            self.options.strict_ctor_deps,
            "Directive",
        ));

        if let (Some(hds), Some(raw_hd)) = (&analysis.host_directives, analysis.raw_host_directives)
        {
            diagnostics.extend(validate_host_directives(raw_hd, hds, self.meta_reader));
        }

        if !diagnostics.is_empty() {
            return ResolveResult::from_diagnostics(diagnostics);
        }

        ResolveResult::from_data(())
    }

    /// Compiles full Ivy definitions (`ɵfac` + `ɵdir` + `setClassMetadata` + input transform
    /// coercion fields).
    pub fn compile_full(
        &self,
        _node: &ClassDeclaration,
        analysis: &DirectiveHandlerData,
        pool: &mut ConstantPool,
    ) -> Vec<CompileResult> {
        let fac_meta = to_factory_metadata(
            analysis.meta.name.clone(),
            analysis.meta.r#type.clone(),
            analysis.meta.type_argument_count,
            directive_deps_to_factory_deps(&analysis.meta.deps),
            FactoryTarget::Directive,
        );
        let fac = compile_ng_factory_def_field(&fac_meta);
        let mut binding_parser = make_binding_parser();
        let def = compile_directive_from_metadata(&analysis.meta, pool, &mut binding_parser);
        let input_transform_fields = compile_input_transform_fields(&analysis.inputs);
        let class_metadata = analysis
            .class_metadata
            .as_ref()
            .map(|cm| compile_class_metadata(cm).to_stmt());

        compile_results(
            fac,
            def,
            class_metadata,
            "ɵdir",
            (!input_transform_fields.is_empty()).then_some(input_transform_fields),
            None,
        )
    }

    /// Compiles partial linker declarations (`ɵfac` via `ɵɵngDeclareFactory` + `ɵdir` via
    /// `ɵɵngDeclareDirective` + `ɵɵngDeclareClassMetadata` + input transform coercion fields).
    pub fn compile_partial(
        &self,
        _node: &ClassDeclaration,
        analysis: &DirectiveHandlerData,
    ) -> Vec<CompileResult> {
        let fac_meta = to_factory_metadata(
            analysis.meta.name.clone(),
            analysis.meta.r#type.clone(),
            analysis.meta.type_argument_count,
            directive_deps_to_factory_deps(&analysis.meta.deps),
            FactoryTarget::Directive,
        );
        let fac = compile_declare_factory(&fac_meta);
        let def = compile_declare_directive_from_metadata(&analysis.meta);
        let input_transform_fields = compile_input_transform_fields(&analysis.inputs);
        let class_metadata = analysis
            .class_metadata
            .as_ref()
            .map(|cm| compile_declare_class_metadata(cm).to_stmt());

        compile_results(
            fac,
            def,
            class_metadata,
            "ɵdir",
            (!input_transform_fields.is_empty()).then_some(input_transform_fields),
            None,
        )
    }

    /// Compiles local-mode Ivy definitions (`ɵfac` + `ɵdir` + `setClassMetadata`).
    pub fn compile_local(
        &self,
        node: &ClassDeclaration,
        analysis: &DirectiveHandlerData,
        pool: &mut ConstantPool,
    ) -> Vec<CompileResult> {
        self.compile_full(node, analysis, pool)
    }

    fn find_class_field_with_angular_features(
        &self,
        node: &ClassDeclaration,
    ) -> Option<ClassMember> {
        self.reflector
            .get_members_of_class(node)
            .into_iter()
            .find(|member| {
                if !member.is_static
                    && member.kind == ClassMemberKind::Method
                    && LIFECYCLE_HOOKS.contains(&member.name.as_str())
                {
                    return true;
                }
                if let Some(decs) = &member.decorators {
                    return decs.iter().any(|dec| {
                        FIELD_DECORATORS.iter().any(|&dec_name| {
                            is_angular_decorator(dec, dec_name, self.options.is_core)
                        })
                    });
                }
                false
            })
    }
}

impl DecoratorHandler for DirectiveDecoratorHandler<'_> {
    type Metadata = Option<Decorator>;
    type Analysis = DirectiveHandlerData;
    type Resolution = ();

    fn name(&self) -> &str {
        Self::name(self)
    }

    fn precedence(&self) -> HandlerPrecedence {
        Self::precedence(self)
    }

    fn detect(
        &self,
        node: &ClassDeclaration,
        decorators: Option<&[Decorator]>,
    ) -> Option<DetectResult<Self::Metadata>> {
        Self::detect(self, node, decorators)
    }

    fn analyze(
        &self,
        node: &ClassDeclaration,
        metadata: &Self::Metadata,
    ) -> Result<AnalysisOutput<Self::Analysis>, FatalDiagnosticError> {
        Self::analyze(self, node, metadata.as_ref())
    }

    fn is_standalone(&self, analysis: &Self::Analysis) -> bool {
        analysis.meta.is_standalone
    }

    fn symbol(
        &self,
        node: &ClassDeclaration,
        analysis: &Self::Analysis,
    ) -> Option<SemanticSymbolRef> {
        Some(SemanticSymbolRef::new(Self::symbol(self, node, analysis)))
    }

    fn register(&self, node: &ClassDeclaration, analysis: &Self::Analysis) {
        Self::register(self, node, analysis);
    }

    fn resolve(
        &self,
        node: &ClassDeclaration,
        analysis: &Self::Analysis,
        symbol: Option<&SemanticSymbolRef>,
    ) -> Result<ResolveResult<Self::Resolution>, FatalDiagnosticError> {
        let dir_sym = symbol.and_then(|s| s.downcast_ref::<DirectiveSymbol>());
        Ok(self.resolve_with_scope(node, analysis, dir_sym, self.scope_registry))
    }

    fn type_check(
        &self,
        ctx: &mut dyn std::any::Any,
        node: &ClassDeclaration,
        analysis: &Self::Analysis,
        _resolution: Option<&Self::Resolution>,
    ) {
        let Some(host_el) = self.create_type_check_host_element(node, analysis) else {
            return;
        };
        let Some(tc_scope_reg) = self.type_check_scope_registry else {
            return;
        };
        let Some(erased_ctx) = ctx.downcast_mut::<crate::typecheck::api::ErasedTypeCheckContext>()
        else {
            return;
        };
        let scope = tc_scope_reg.get_type_check_scope(&Reference::new(node.clone()));
        if scope.is_poisoned && !self.options.use_poisoned_data {
            return;
        }
        let binder = scope.create_target_binder();
        let host_ctx = crate::typecheck::api::HostBindingsContext {
            node: host_el,
            directives: scope.directives_on_host.clone().unwrap_or_default(),
            source_mapping: crate::typecheck::api::TemplateSourceMapping::Direct {
                node: node.name_node,
            },
        };
        erased_ctx.get_mut().add_directive(
            Reference::new(node.clone()),
            &binder,
            scope.schemas.clone(),
            None,
            Some(host_ctx),
            analysis.meta.is_standalone,
        );
    }

    fn compile_full(
        &self,
        node: &ClassDeclaration,
        analysis: &Self::Analysis,
        _resolution: Option<&Self::Resolution>,
        constant_pool: &mut ConstantPool,
    ) -> Vec<CompileResult> {
        Self::compile_full(self, node, analysis, constant_pool)
    }

    fn compile_partial(
        &self,
        node: &ClassDeclaration,
        analysis: &Self::Analysis,
        _resolution: Option<&Self::Resolution>,
    ) -> Option<Vec<CompileResult>> {
        Some(Self::compile_partial(self, node, analysis))
    }

    fn compile_local(
        &self,
        node: &ClassDeclaration,
        analysis: &Self::Analysis,
        _resolution: Option<&Self::Resolution>,
        constant_pool: &mut ConstantPool,
    ) -> Vec<CompileResult> {
        Self::compile_local(self, node, analysis, constant_pool)
    }
}
