//! Primary Angular Template Type Checker engine (`TemplateTypeCheckerImpl`) powered in-process by
//! `tsrs_checker` and `ngrs_compiler::typecheck`.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/typecheck/src/checker.ts`.

use std::sync::Arc;

use indexmap::IndexMap;
use ngrs_compiler::directive_matching::CssSelector;
use ngrs_compiler::expression_parser::ast::AST;
use ngrs_compiler::output::output_ast::Expression;
use ngrs_compiler::render3::r3_ast::{self, Element, HostElement, Template, Reference as TmplReference};
use ngrs_compiler::render3::view::t2_api::{
    BindingConsumer, BindingNode, BoundTarget, DirectiveMeta as T2DirectiveMeta, DirectiveOwner,
    ForeignComponentMeta as T2ForeignComponentMeta, ReferenceTarget, TemplateEntity,
};
use ngrs_compiler::schema::{DomElementSchemaRegistry, ElementSchemaRegistry};
use ngrs_compiler::typecheck::api::TypeCheckingConfig;
use rustc_hash::FxHashMap;
use tsrs_ast::{
    Node, NodeId, SourceFile, Symbol as TsSymbol, get_source_file_of_node, is_call_expression,
    is_class_declaration, is_element_access_expression, is_function_declaration, is_identifier,
    is_interface_declaration, is_property_access_expression, is_string_literal,
};
use tsrs_checker::types::Type as TsType;
use tsrs_compiler::{Context as TsCompilerContext, Program};
use tsrs_core::P;

use crate::diagnostics::{
    ErrorCode, NgDiagnosticCategory, NgDiagnosticMessageText, ng_error_code,
};
use crate::file_system::AbsoluteFsPath;
use crate::imports::{ImportFlags, Reference, ReferenceEmitResult, ReferenceEmitter};
use crate::incremental::{IncrementalBuild, source_file_to_abs_path};
use crate::metadata::{
    DirectiveMeta, MetaKind, MetadataReader, MetadataReaderWithIndex, NgModuleIndex, NgModuleMeta,
    PipeMeta,
};
use crate::perf::{PerfCheckpoint, PerfEvent, PerfPhase, PerfRecorder};
use crate::program_driver::{InliningMode, ProgramDriver, UpdateMode};
use crate::reflection::{ClassDeclaration, ReflectionHost};
use crate::scope::{
    ComponentScope, ComponentScopeReader, HostDirectivesLookup, ScopeDependency,
    TypeCheckScopeRegistry,
};
use crate::translator::typescript_ast_factory::unwrap_node_from_wrapped;
use crate::util::{
    get_token_at_position, is_dts_path, is_symbol_with_value_declaration, node_start,
};

use super::api::{
    ExpressionCompletion, ExpressionCompletionTarget, FullTemplateMapping,
    GetPotentialAngularMetaOptions, GlobalCompletion, LiteralCompletionTarget, OptimizeFor,
    PotentialDirective, PotentialDirectiveModuleSpecifierResolver, PotentialDomBinding,
    PotentialImport, PotentialImportKind, PotentialImportMode, PotentialPipe,
    ProgramTypeCheckAdapter, Symbol, SymbolNode, SymbolReference, TcbLocation, TemplateDiagnostic,
    TemplateRelatedMessage, TemplateSpan, TemplateTypeChecker, TypeCheckConfig,
    TypeCheckableDirectiveMeta,
};
use super::completion::CompletionEngine;
use super::context::{
    FileTypeCheckingData, ShimTypeCheckingData, TypeCheckContextImpl, TypeCheckData,
    TypeCheckingHost,
};
use super::diagnostics::{convert_diagnostic, make_template_diagnostic};
use super::oob::SourceFileLookupFn;
use super::shim::TypeCheckShimGenerator;
use super::source::{TemplateSourceManager, TypeCheckSourceResolver};
use super::tcb_util::{find_type_check_block, get_source_mapping};
use super::template_semantics::TemplateSemanticsCheckerImpl;
use super::template_symbol_builder::{SymbolBoundTarget, SymbolBuilder, SymbolDirectiveMeta};
use super::type_check_file::TCB_FUNCTION_PREFIX;

const DOM_REGISTRY: DomElementSchemaRegistry = DomElementSchemaRegistry;

fn in_phase_dyn<T>(perf: &dyn PerfRecorder, phase: PerfPhase, f: impl FnOnce() -> T) -> T {
    struct DynPhaseGuard<'a> {
        recorder: &'a dyn PerfRecorder,
        previous: PerfPhase,
    }
    impl Drop for DynPhaseGuard<'_> {
        fn drop(&mut self) {
            self.recorder.phase(self.previous);
        }
    }
    if !perf.is_active() {
        return f();
    }
    let previous = perf.phase(phase);
    let _guard = DynPhaseGuard {
        recorder: perf,
        previous,
    };
    f()
}

#[derive(Debug, Clone, Copy)]
struct GeneratedRange {
    pos: u32,
    end: u32,
}

#[derive(Debug, Clone)]
struct CachedScopeData {
    directives: Vec<PotentialDirective>,
    pipes: Vec<PotentialPipe>,
}

struct BoundTargetSymbolAdapter {
    delegate: Arc<dyn BoundTarget<TypeCheckableDirectiveMeta> + Send + Sync>,
    module_map: FxHashMap<NodeId, Option<ClassDeclaration>>,
}

impl BoundTargetSymbolAdapter {
    fn adapt_dir(&self, meta: &TypeCheckableDirectiveMeta) -> SymbolDirectiveMeta {
        let sf_name = get_source_file_of_node(meta.r#ref.node.node)
            .map_or_else(|| meta.r#ref.node.source_file_path.clone(), |sf| sf.file_name().to_owned());
        let pos = node_start(
            meta.r#ref.node.name_node,
            get_source_file_of_node(meta.r#ref.node.node),
        )
        .unwrap_or(0);
        let ng_module = self.module_map.get(&meta.r#ref.node.id).cloned().flatten();

        SymbolDirectiveMeta {
            symbol_ref: SymbolReference {
                file_path: sf_name,
                position: pos,
                name: meta.r#ref.node.name.clone(),
                module_specifier: meta.r#ref.owned_by_module_guess().map(str::to_owned),
            },
            ng_module,
            match_source: meta.match_source,
            is_component: meta.is_component,
            selector: meta.selector.clone(),
            is_structural: meta.is_structural,
            inputs: T2DirectiveMeta::inputs(meta).clone(),
            outputs: meta.outputs.clone(),
            host_directives: meta.host_directives.clone(),
        }
    }
}

impl SymbolBoundTarget for BoundTargetSymbolAdapter {
    fn get_directives_of_node(&self, node: &DirectiveOwner) -> Option<Vec<SymbolDirectiveMeta>> {
        self.delegate
            .get_directives_of_node(node)
            .map(|dirs| dirs.iter().map(|d| self.adapt_dir(d)).collect())
    }

    fn get_consumer_of_binding(
        &self,
        binding: &BindingNode,
    ) -> Option<BindingConsumer<SymbolDirectiveMeta>> {
        self.delegate
            .get_consumer_of_binding(binding)
            .map(|c| match c {
                BindingConsumer::Directive(d) => BindingConsumer::Directive(self.adapt_dir(d)),
                BindingConsumer::Element(el) => BindingConsumer::Element(el.clone()),
                BindingConsumer::Template(tpl) => BindingConsumer::Template(tpl.clone()),
            })
    }

    fn get_reference_target(
        &self,
        reference: &TmplReference,
    ) -> Option<ReferenceTarget<SymbolDirectiveMeta>> {
        self.delegate.get_reference_target(reference).map(|t| match t {
            ReferenceTarget::Directive { directive, node } => ReferenceTarget::Directive {
                directive: self.adapt_dir(directive),
                node: node.clone(),
            },
            ReferenceTarget::Element(el) => ReferenceTarget::Element(el.clone()),
            ReferenceTarget::Template(tpl) => ReferenceTarget::Template(tpl.clone()),
        })
    }

    fn get_expression_target(&self, expr: &AST) -> Option<TemplateEntity> {
        self.delegate.get_expression_target(expr).cloned()
    }
}

struct LatestComponentState {
    data: Option<TypeCheckData>,
    tcb: Option<P<Node>>,
    tcb_path: AbsoluteFsPath,
    tcb_is_shim: bool,
}

/// Primary Angular Template Type Checker engine orchestrating lazy per-component, per-file, and
/// whole-program `.ngtypecheck.ts` TCB generation, `ProgramDriver` incremental updates,
/// in-process `tsrs_checker` semantic diagnostic & symbol/type queries, DOM schema checks,
/// out-of-band diagnostics, and template semantics checks.
///
/// Mirrors `TemplateTypeCheckerImpl` in `@angular/compiler-cli/src/ngtsc/typecheck/src/checker.ts`.
pub struct TemplateTypeCheckerImpl<'a, D, A, IB, MR, LMR, NMI, CSR, S, M, H>
where
    D: ProgramDriver,
    A: ProgramTypeCheckAdapter,
    IB: IncrementalBuild<(), FileTypeCheckingData>,
    MR: MetadataReader,
    LMR: MetadataReaderWithIndex,
    NMI: NgModuleIndex,
    CSR: ComponentScopeReader,
    S: ComponentScopeReader,
    M: MetadataReader,
    H: HostDirectivesLookup,
{
    original_program: &'static Program,
    pub program_driver: D,
    type_check_adapter: A,
    config: TypeCheckingConfig,
    ref_emitter: &'a ReferenceEmitter<'a>,
    reflector: &'a dyn ReflectionHost,
    use_case_sensitive_file_names: bool,
    prior_build: &'a IB,
    meta_reader: MR,
    local_meta_reader: LMR,
    ng_module_index: NMI,
    component_scope_reader: CSR,
    type_check_scope_registry: &'a TypeCheckScopeRegistry<S, M, H>,
    perf: &'a dyn PerfRecorder,

    state: IndexMap<AbsoluteFsPath, FileTypeCheckingData>,
    completion_cache: FxHashMap<NodeId, CompletionEngine>,
    symbol_builder_cache: FxHashMap<NodeId, SymbolBuilder>,
    scope_cache: FxHashMap<NodeId, CachedScopeData>,
    element_tag_cache: FxHashMap<(NodeId, bool), IndexMap<String, Option<PotentialDirective>>>,
    is_complete: bool,
    prior_results_adopted: bool,
    retain_incremental_state: bool,
    had_any_inlines_cached: bool,
}

impl<'a, D, A, IB, MR, LMR, NMI, CSR, S, M, H>
    TemplateTypeCheckerImpl<'a, D, A, IB, MR, LMR, NMI, CSR, S, M, H>
where
    D: ProgramDriver,
    A: ProgramTypeCheckAdapter,
    IB: IncrementalBuild<(), FileTypeCheckingData>,
    MR: MetadataReader,
    LMR: MetadataReaderWithIndex,
    NMI: NgModuleIndex,
    CSR: ComponentScopeReader,
    S: ComponentScopeReader,
    M: MetadataReader,
    H: HostDirectivesLookup,
{
    /// Creates a new [`TemplateTypeCheckerImpl`].
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        original_program: &'static Program,
        program_driver: D,
        type_check_adapter: A,
        config: impl Into<TypeCheckingConfig>,
        ref_emitter: &'a ReferenceEmitter<'a>,
        reflector: &'a dyn ReflectionHost,
        use_case_sensitive_file_names: bool,
        prior_build: &'a IB,
        meta_reader: MR,
        local_meta_reader: LMR,
        ng_module_index: NMI,
        component_scope_reader: CSR,
        type_check_scope_registry: &'a TypeCheckScopeRegistry<S, M, H>,
        perf: &'a dyn PerfRecorder,
    ) -> Self {
        let mut resolved_config: TypeCheckingConfig = config.into();
        apply_tsconfig_type_checking_overrides(original_program, &mut resolved_config);

        Self {
            original_program,
            program_driver,
            type_check_adapter,
            config: resolved_config,
            ref_emitter,
            reflector,
            use_case_sensitive_file_names,
            prior_build,
            meta_reader,
            local_meta_reader,
            ng_module_index,
            component_scope_reader,
            type_check_scope_registry,
            perf,
            state: IndexMap::new(),
            completion_cache: FxHashMap::default(),
            symbol_builder_cache: FxHashMap::default(),
            scope_cache: FxHashMap::default(),
            element_tag_cache: FxHashMap::default(),
            is_complete: false,
            prior_results_adopted: false,
            retain_incremental_state: true,
            had_any_inlines_cached: false,
        }
    }

    /// Creates a [`TemplateTypeCheckerImpl`] from a [`TypeCheckConfig`].
    #[allow(clippy::too_many_arguments)]
    pub fn with_type_check_config(
        original_program: &'static Program,
        program_driver: D,
        type_check_adapter: A,
        config: &TypeCheckConfig,
        ref_emitter: &'a ReferenceEmitter<'a>,
        reflector: &'a dyn ReflectionHost,
        use_case_sensitive_file_names: bool,
        prior_build: &'a IB,
        meta_reader: MR,
        local_meta_reader: LMR,
        ng_module_index: NMI,
        component_scope_reader: CSR,
        type_check_scope_registry: &'a TypeCheckScopeRegistry<S, M, H>,
        perf: &'a dyn PerfRecorder,
    ) -> Self {
        Self::new(
            original_program,
            program_driver,
            type_check_adapter,
            config.to_compiler_config(),
            ref_emitter,
            reflector,
            use_case_sensitive_file_names,
            prior_build,
            meta_reader,
            local_meta_reader,
            ng_module_index,
            component_scope_reader,
            type_check_scope_registry,
            perf,
        )
    }

    fn is_non_user_or_shim_file(&self, sf: P<SourceFile>) -> bool {
        sf.is_declaration_file()
            || is_dts_path(sf.file_name())
            || TypeCheckShimGenerator::is_shim_path(sf.file_name())
            || sf.file_name().ends_with(".ngfactory.ts")
            || sf.file_name().ends_with(".ngsummary.ts")
            || self.original_program.is_source_file_from_external_library(sf)
            || self.original_program.is_source_file_default_library(sf.path())
    }

    fn get_or_insert_file_data(&mut self, path: &AbsoluteFsPath) -> &mut FileTypeCheckingData {
        if !self.state.contains_key(path) {
            self.state
                .insert(path.clone(), FileTypeCheckingData::new());
        }
        self.state.get_mut(path).expect("inserted FileTypeCheckingData")
    }

    fn maybe_adopt_prior_results(&mut self) {
        if self.prior_results_adopted {
            return;
        }
        for &sf in self.original_program.get_source_files() {
            if self.is_non_user_or_shim_file(sf) {
                continue;
            }
            let sf_path = source_file_to_abs_path(&sf);
            if self
                .state
                .get(&sf_path)
                .is_some_and(|existing| existing.is_complete)
            {
                continue;
            }
            if let Some(prev) = self.prior_build.prior_type_checking_results_for(sf)
                && prev.is_complete
            {
                self.perf.event_count(PerfEvent::ReuseTypeCheckFile);
                self.state.insert(sf_path, prev);
            }
        }
        self.prior_results_adopted = true;
    }

    /// Clears cached shim data that relied on inline user-file edits when new inlines are added.
    pub fn clear_all_shim_data_using_inlines(&mut self) {
        clear_shim_data_using_inlines_on_map(&mut self.state, &mut self.is_complete);
    }

    fn ensure_all_shims_for_all_files(&mut self) {
        self.ensure_all_shims_for_all_files_with_parallel(None, false);
    }

    fn ensure_all_shims_for_all_files_with_parallel(
        &mut self,
        par_ctx: Option<&crate::transform::api::ParallelAnalysisContext<'_>>,
        fast_exported_ts_ok: bool,
    ) {
        if self.is_complete {
            return;
        }
        self.maybe_adopt_prior_results();

        let original_program = self.original_program;
        let inlining_mode = self.program_driver.inlining_mode();
        let config = self.config.clone();
        let use_cs = self.use_case_sensitive_file_names;
        let ref_emitter = self.ref_emitter;
        let reflector = self.reflector;
        let perf = self.perf;

        let files_to_check: Vec<(P<SourceFile>, AbsoluteFsPath)> = original_program
            .get_source_files()
            .iter()
            .copied()
            .filter(|&sf| !self.is_non_user_or_shim_file(sf))
            .map(|sf| (sf, source_file_to_abs_path(&sf)))
            .filter(|(_, sf_path)| !self.state.get(sf_path).is_some_and(|fd| fd.is_complete))
            .collect();

        let updates = in_phase_dyn(perf, PerfPhase::TcbGeneration, || {
            let mut host = WholeProgramHost {
                state: &mut self.state,
            };
            let sf_lookup: SourceFileLookupFn<'_> =
                Box::new(move |name: &str| original_program.get_source_file(name));
            let mut ctx = TypeCheckContextImpl::new(
                config,
                use_cs,
                Some(sf_lookup),
                ref_emitter,
                reflector,
                &mut host,
                inlining_mode,
                perf,
            )
            .with_core_supports_signal_brand(program_supports_signal_brand(original_program))
            .with_parallel_codegen(!original_program.single_threaded())
            .with_parallel_analysis_context(par_ctx.is_some(), fast_exported_ts_ok);

            let mut tcb_sub = crate::perf::recorder::ClockInstant::now();
            for (sf, _) in &files_to_check {
                self.type_check_adapter.type_check(*sf, &mut ctx);
            }
            crate::core::compiler::log_phase("    03d1_tcb_add_directives", &mut tcb_sub);

            let res = ctx.finalize_with_parallel(par_ctx);
            crate::core::compiler::log_phase("    03d2_tcb_finalize_and_render", &mut tcb_sub);
            res
        });

        let mut upd_t = crate::perf::recorder::ClockInstant::now();
        for (_, sf_path) in files_to_check {
            self.get_or_insert_file_data(&sf_path).is_complete = true;
        }
        self.apply_updates(updates);
        if !self.retain_incremental_state {
            self.program_driver.drop_one_shot_overlays();
        }
        crate::core::compiler::log_phase("    03d3_program_driver_update_files", &mut upd_t);
        self.is_complete = true;
    }

    fn ensure_all_shims_for_one_file(&mut self, sf: P<SourceFile>) {
        self.maybe_adopt_prior_results();
        let sf_path = source_file_to_abs_path(&sf);
        if self
            .state
            .get(&sf_path)
            .is_some_and(|fd| fd.is_complete)
        {
            return;
        }

        let _ = self.get_or_insert_file_data(&sf_path);
        let original_program = self.original_program;
        let inlining_mode = self.program_driver.inlining_mode();
        let config = self.config.clone();
        let use_cs = self.use_case_sensitive_file_names;
        let ref_emitter = self.ref_emitter;
        let reflector = self.reflector;
        let perf = self.perf;

        let updates = in_phase_dyn(perf, PerfPhase::TcbGeneration, || {
            let mut host = SingleFileHost {
                sf_path: sf_path.clone(),
                target_shim_path: None,
                seen_inlines: false,
                state: &mut self.state,
                is_complete: &mut self.is_complete,
            };
            let sf_lookup: SourceFileLookupFn<'_> =
                Box::new(move |name: &str| original_program.get_source_file(name));
            let mut ctx = TypeCheckContextImpl::new(
                config,
                use_cs,
                Some(sf_lookup),
                ref_emitter,
                reflector,
                &mut host,
                inlining_mode,
                perf,
            )
            .with_core_supports_signal_brand(program_supports_signal_brand(original_program));
            self.type_check_adapter.type_check(sf, &mut ctx);
            ctx.finalize()
        });

        self.get_or_insert_file_data(&sf_path).is_complete = true;
        self.apply_updates(updates);
    }

    fn ensure_shim_for_component(&mut self, component: &ClassDeclaration) {
        self.maybe_adopt_prior_results();
        let Some(sf) = get_source_file_of_node(component.node) else {
            return;
        };
        let sf_path = source_file_to_abs_path(&sf);
        let shim_path = TypeCheckShimGenerator::shim_for(&sf_path);

        if self
            .state
            .get(&sf_path)
            .is_some_and(|fd| fd.shim_data.contains_key(&shim_path))
        {
            return;
        }

        let _ = self.get_or_insert_file_data(&sf_path);
        let original_program = self.original_program;
        let inlining_mode = self.program_driver.inlining_mode();
        let config = self.config.clone();
        let use_cs = self.use_case_sensitive_file_names;
        let ref_emitter = self.ref_emitter;
        let reflector = self.reflector;
        let perf = self.perf;

        let updates = in_phase_dyn(perf, PerfPhase::TcbGeneration, || {
            let mut host = SingleFileHost {
                sf_path: sf_path.clone(),
                target_shim_path: Some(shim_path),
                seen_inlines: false,
                state: &mut self.state,
                is_complete: &mut self.is_complete,
            };
            let sf_lookup: SourceFileLookupFn<'_> =
                Box::new(move |name: &str| original_program.get_source_file(name));
            let mut ctx = TypeCheckContextImpl::new(
                config,
                use_cs,
                Some(sf_lookup),
                ref_emitter,
                reflector,
                &mut host,
                inlining_mode,
                perf,
            )
            .with_core_supports_signal_brand(program_supports_signal_brand(original_program));
            self.type_check_adapter.type_check(sf, &mut ctx);
            ctx.finalize()
        });

        self.apply_updates(updates);
    }

    fn apply_updates(&mut self, mut updates: IndexMap<AbsoluteFsPath, crate::program_driver::FileUpdate>) {
        if !updates.is_empty() && self.original_program.options().no_lib.is_true() {
            let ambient_path = AbsoluteFsPath::new_unchecked("/__ng_typecheck_ambient__.d.ts");
            let current_prog = self.program_driver.get_program();
            if current_prog.get_source_file(ambient_path.as_str()).is_none()
                && let Some(ambient_dts) = build_missing_nolib_ambient_dts(current_prog)
            {
                updates.insert(ambient_path, crate::program_driver::FileUpdate::shim(ambient_dts));
            }
        }
        in_phase_dyn(self.perf, PerfPhase::TcbUpdateProgram, || {
            if !updates.is_empty() {
                self.perf.event_count(PerfEvent::UpdateTypeCheckProgram);
            }
            // SAFETY RULE 2: No `CheckerHandle` is held across `ProgramDriver::update_files`!
            self.program_driver
                .update_files(updates, UpdateMode::Incremental);
            if self.retain_incremental_state {
                self.prior_build
                    .record_successful_type_check(self.state.clone());
            }
            self.perf.memory(PerfCheckpoint::TtcUpdateProgram);
        });
    }

    fn get_latest_component_state(
        &mut self,
        component: &ClassDeclaration,
        optimize_for: OptimizeFor,
    ) -> LatestComponentState {
        match optimize_for {
            OptimizeFor::WholeProgram => self.ensure_all_shims_for_all_files(),
            OptimizeFor::SingleFile => self.ensure_shim_for_component(component),
        }

        let sf_path = get_source_file_of_node(component.node).map_or_else(
            || {
                AbsoluteFsPath::try_new(&component.source_file_path)
                    .unwrap_or_else(|_| AbsoluteFsPath::new_unchecked(&component.source_file_path))
            },
            |sf| source_file_to_abs_path(&sf),
        );
        let shim_path = TypeCheckShimGenerator::shim_for(&sf_path);

        let Some(file_record) = self.state.get(&sf_path) else {
            return LatestComponentState {
                data: None,
                tcb: None,
                tcb_path: shim_path,
                tcb_is_shim: true,
            };
        };
        let Some(shim_record) = file_record.shim_data.get(&shim_path) else {
            return LatestComponentState {
                data: None,
                tcb: None,
                tcb_path: shim_path,
                tcb_is_shim: true,
            };
        };

        let id = file_record.source_manager.get_type_check_id(component);
        let data = shim_record.data.get(&id).cloned();

        let program = self.program_driver.get_program();
        let mut tcb = program
            .get_source_file(shim_path.as_str())
            .and_then(|shim_sf| find_type_check_block(shim_sf, &id, false));
        let mut tcb_path = shim_path.clone();

        if tcb.is_none()
            && let Some(inline_sf) = program.get_source_file(sf_path.as_str())
            && let Some(inline_tcb) = find_type_check_block(inline_sf, &id, false)
        {
            tcb = Some(inline_tcb);
            tcb_path = sf_path;
        }

        let tcb_is_shim = tcb_path == shim_path;
        LatestComponentState {
            data,
            tcb,
            tcb_path,
            tcb_is_shim,
        }
    }

    fn ensure_completion_engine(&mut self, component: &ClassDeclaration) -> Option<&CompletionEngine> {
        if !self.completion_cache.contains_key(&component.id) {
            let state = self.get_latest_component_state(component, OptimizeFor::SingleFile);
            let tcb = state.tcb?;
            let data = state.data?;
            let engine = CompletionEngine::new(tcb, data, state.tcb_path, state.tcb_is_shim);
            self.completion_cache.insert(component.id, engine);
        }
        self.completion_cache.get(&component.id)
    }

    fn ensure_symbol_builder(&mut self, component: &ClassDeclaration) -> Option<&SymbolBuilder> {
        if !self.symbol_builder_cache.contains_key(&component.id) {
            let state = self.get_latest_component_state(component, OptimizeFor::SingleFile);
            let tcb = state.tcb?;
            let data = state.data?;

            let mut module_map = FxHashMap::default();
            for dir in data.bound_target.get_used_directives() {
                let ng_mod = if dir.is_standalone {
                    None
                } else {
                    self.component_scope_reader
                        .get_scope_for_component(&dir.r#ref.node)
                        .and_then(|s| match s {
                            ComponentScope::NgModule(m) => Some(m.ng_module.clone()),
                            ComponentScope::Standalone(_) => None,
                        })
                };
                module_map.insert(dir.r#ref.node.id, ng_mod);
            }

            let adapter = BoundTargetSymbolAdapter {
                delegate: Arc::clone(&data.bound_target),
                module_map,
            };
            let builder = SymbolBuilder::new(
                state.tcb_path,
                state.tcb_is_shim,
                tcb,
                Box::new(adapter),
                self.config.clone(),
            );
            self.symbol_builder_cache.insert(component.id, builder);
        }
        self.symbol_builder_cache.get(&component.id)
    }

    fn get_file_and_shim_records_for_path(
        &self,
        shim_path: &AbsoluteFsPath,
    ) -> Option<(&FileTypeCheckingData, &ShimTypeCheckingData)> {
        if let Some(stem) = shim_path.as_str().strip_suffix(".ngtypecheck.ts") {
            let ts_candidate = AbsoluteFsPath::new_unchecked(format!("{stem}.ts"));
            if let Some(file_record) = self.state.get(&ts_candidate)
                && let Some(shim_record) = file_record.shim_data.get(shim_path)
            {
                return Some((file_record, shim_record));
            }
        }
        for file_record in self.state.values() {
            if let Some(shim_record) = file_record.shim_data.get(shim_path) {
                return Some((file_record, shim_record));
            }
        }
        None
    }

    fn filter_shim_diagnostics(
        &self,
        shim_sf: P<SourceFile>,
        semantic_diagnostics: Vec<P<tsrs_ast::Diagnostic>>,
    ) -> Vec<P<tsrs_ast::Diagnostic>> {
        if self.program_driver.inlining_mode() != InliningMode::CopySourceToTcb {
            return semantic_diagnostics;
        }
        let ranges = collect_generated_tcb_ranges(shim_sf);
        semantic_diagnostics
            .into_iter()
            .filter(|&diag| match diag.pos() {
                None => true,
                Some(start) => ranges.iter().any(|r| start >= r.pos && start < r.end),
            })
            .collect()
    }

    fn resolve_node_at_tcb_location(&self, location: &TcbLocation) -> Option<P<Node>> {
        if let Some(resolved) = location.resolved_node {
            return Some(resolved);
        }
        let sf = self
            .program_driver
            .get_program()
            .get_source_file(location.tcb_path.as_str())?;
        let mut node = get_token_at_position(sf, location.position_in_file);
        let mut best_match = node;

        if let Some(end_in_file) = location.end_in_file {
            while let Some(n_end) = node.end().source_offset() {
                if n_end > end_in_file {
                    break;
                }
                if let Some(n_start) = node_start(node, Some(sf))
                    && n_start >= location.position_in_file
                {
                    best_match = node;
                    if n_start == location.position_in_file && n_end == end_in_file {
                        break;
                    }
                }
                let Some(parent) = node.parent() else {
                    break;
                };
                node = parent;
            }
        }
        Some(best_match)
    }

    fn get_ts_symbol_of_reference(&self, sym_ref: &SymbolReference) -> Option<P<TsSymbol>> {
        let program = self.program_driver.get_program();
        let sf = program.get_source_file(&sym_ref.file_path)?;
        let class_decl = find_class_decl_containing(sf.as_node(), sym_ref.position)?;
        let name_node = class_decl.name().unwrap_or(class_decl);
        let ctx = TsCompilerContext::default();
        let mut checker = if let Some(prog_sf) = program.get_source_file_by_path(sf.path()) {
            program.get_type_checker_for_file(&ctx, prog_sf)
        } else {
            program.get_type_checker(&ctx)
        };
        checker.get_symbol_at_location_exported(name_node)
    }

    fn resolve_ts_symbol_at_node(
        program: &Program,
        node: P<Node>,
        is_pipe_class_symbol: bool,
    ) -> Option<P<TsSymbol>> {
        let ctx = TsCompilerContext::default();
        let mut checker = if let Some(prog_sf) =
            get_source_file_of_node(node).and_then(|sf| program.get_source_file_by_path(sf.path()))
        {
            program.get_type_checker_for_file(&ctx, prog_sf)
        } else {
            program.get_type_checker(&ctx)
        };

        if is_pipe_class_symbol {
            let t = checker.get_type_at_location(node);
            if let Some(sym) = t.symbol() {
                return Some(sym);
            }
        }

        let mut ts_symbol = if is_property_access_expression(node) {
            checker.get_symbol_at_location_exported(node.as_property_access_expression().name())
        } else if is_call_expression(node) {
            checker.get_symbol_at_location_exported(node.as_call_expression().expression)
        } else if is_element_access_expression(node) {
            let ea = node.as_element_access_expression();
            if is_string_literal(ea.argument_expression) {
                let obj_type = checker.get_type_at_location(ea.expression);
                checker.get_property_of_type_exported(obj_type, ea.argument_expression.text())
            } else {
                checker.get_symbol_at_location_exported(node)
            }
        } else {
            checker.get_symbol_at_location_exported(node)
        };

        if ts_symbol.is_some_and(|s| s.name().starts_with("_t"))
            || (ts_symbol.is_none() && is_identifier(node) && node.text().starts_with("_t"))
        {
            let t = checker.get_type_at_location(node);
            ts_symbol = t.alias().and_then(|a| a.symbol()).or_else(|| t.symbol());
        }

        ts_symbol.or_else(|| checker.get_type_at_location(node).symbol())
    }

    fn scope_data_of_directive_meta(&self, dep: &DirectiveMeta) -> Option<PotentialDirective> {
        let selector = dep.selector.as_ref()?;
        let program = self.program_driver.get_program();
        {
            let ctx = TsCompilerContext::default();
            let mut checker = if let Some(prog_sf) = get_source_file_of_node(dep.r#ref.node.name_node)
                .and_then(|sf| program.get_source_file_by_path(sf.path()))
            {
                program.get_type_checker_for_file(&ctx, prog_sf)
            } else {
                program.get_type_checker(&ctx)
            };
            let ts_sym = checker.get_symbol_at_location_exported(dep.r#ref.node.name_node);
            if !is_symbol_with_value_declaration(ts_sym) {
                return None;
            }
        }

        let ng_module = self
            .component_scope_reader
            .get_scope_for_component(&dep.r#ref.node)
            .and_then(|s| match s {
                ComponentScope::NgModule(m) => Some(m.ng_module.clone()),
                ComponentScope::Standalone(_) => None,
            });

        let sf_name = get_source_file_of_node(dep.r#ref.node.node)
            .map_or_else(|| dep.r#ref.node.source_file_path.clone(), |sf| sf.file_name().to_owned());
        let pos = node_start(
            dep.r#ref.node.name_node,
            get_source_file_of_node(dep.r#ref.node.node),
        )
        .unwrap_or(0);

        Some(PotentialDirective {
            r#ref: SymbolReference {
                file_path: sf_name,
                position: pos,
                name: dep.r#ref.node.name.clone(),
                module_specifier: dep.r#ref.owned_by_module_guess().map(str::to_owned),
            },
            ng_module,
            selector: Some(selector.clone()),
            is_component: dep.is_component,
            is_structural: dep.is_structural,
            is_in_scope: false,
            ts_completion_entry_infos: None,
        })
    }

    fn scope_data_of_pipe_meta(&self, dep: &PipeMeta) -> PotentialPipe {
        let sf_name = get_source_file_of_node(dep.r#ref.node.node)
            .map_or_else(|| dep.r#ref.node.source_file_path.clone(), |sf| sf.file_name().to_owned());
        let pos = node_start(
            dep.r#ref.node.name_node,
            get_source_file_of_node(dep.r#ref.node.node),
        )
        .unwrap_or(0);

        PotentialPipe {
            r#ref: SymbolReference {
                file_path: sf_name,
                position: pos,
                name: dep.r#ref.node.name.clone(),
                module_specifier: dep.r#ref.owned_by_module_guess().map(str::to_owned),
            },
            name: dep.name.clone(),
            is_in_scope: false,
            ts_completion_entry_infos: None,
        }
    }

    fn get_cached_scope_data(
        &mut self,
        component: &ClassDeclaration,
        scope: &ComponentScope,
    ) -> CachedScopeData {
        if let Some(cached) = self.scope_cache.get(&component.id) {
            return cached.clone();
        }

        let mut directives = Vec::new();
        let mut pipes = Vec::new();

        match scope {
            ComponentScope::NgModule(ng_scope) => {
                for dep in &ng_scope.compilation.dependencies {
                    match dep {
                        ScopeDependency::Directive(d) => {
                            if let Some(mut pd) = self.scope_data_of_directive_meta(d) {
                                pd.is_in_scope = true;
                                directives.push(pd);
                            }
                        }
                        ScopeDependency::Pipe(p) => {
                            let mut pp = self.scope_data_of_pipe_meta(p);
                            pp.is_in_scope = true;
                            pipes.push(pp);
                        }
                    }
                }
            }
            ComponentScope::Standalone(st_scope) => {
                for dep in &st_scope.dependencies {
                    match dep {
                        crate::scope::StandaloneScopeDependency::Directive(d) => {
                            if let Some(mut pd) = self.scope_data_of_directive_meta(d) {
                                pd.is_in_scope = true;
                                directives.push(pd);
                            }
                        }
                        crate::scope::StandaloneScopeDependency::Pipe(p) => {
                            let mut pp = self.scope_data_of_pipe_meta(p);
                            pp.is_in_scope = true;
                            pipes.push(pp);
                        }
                        crate::scope::StandaloneScopeDependency::NgModule(_) => {}
                    }
                }
            }
        }

        let data = CachedScopeData { directives, pipes };
        self.scope_cache.insert(component.id, data.clone());
        data
    }

    fn emit_potential_import(
        &self,
        kind: PotentialImportKind,
        ref_to: &Reference<ClassDeclaration>,
        in_context: P<Node>,
    ) -> Option<PotentialImport> {
        let context_sf = get_source_file_of_node(in_context)?;
        let emitted_res =
            self.ref_emitter
                .emit(&ref_to.to_erased(), context_sf, ImportFlags::None);
        let ReferenceEmitResult::Emitted(emitted_ref) = emitted_res else {
            return None;
        };

        match emitted_ref.expression {
            Expression::WrappedNode(wrapped) => {
                if ref_to.node.node == in_context {
                    return None;
                }
                let raw_node = unwrap_node_from_wrapped(&wrapped.node)?;
                let mut is_forward_reference = false;
                if let (Some(emitted_start), Some(ctx_start)) = (
                    node_start(raw_node, Some(context_sf)),
                    node_start(in_context, Some(context_sf)),
                ) && emitted_start > ctx_start
                {
                    let program = self.program_driver.get_program();
                    let ctx = TsCompilerContext::default();
                    let mut checker =
                        if let Some(prog_sf) = program.get_source_file_by_path(context_sf.path()) {
                            program.get_type_checker_for_file(&ctx, prog_sf)
                        } else {
                            program.get_type_checker(&ctx)
                        };
                    let decl = checker
                        .get_type_at_location(raw_node)
                        .symbol()
                        .and_then(|s| s.declarations().first().copied());
                    drop(checker);
                    if decl
                        .and_then(get_source_file_of_node)
                        .is_some_and(|dsf| dsf == context_sf)
                    {
                        is_forward_reference = true;
                    }
                }
                Some(PotentialImport {
                    kind,
                    module_specifier: None,
                    symbol_name: raw_node.text().to_owned(),
                    is_forward_reference,
                })
            }
            Expression::External(ext) => {
                let module_specifier = ext.value.module_name?.into_owned();
                let symbol_name = ext.value.name?.into_owned();
                Some(PotentialImport {
                    kind,
                    module_specifier: Some(module_specifier),
                    symbol_name,
                    is_forward_reference: false,
                })
            }
            _ => None,
        }
    }
}

impl<D, A, IB, MR, LMR, NMI, CSR, S, M, H> TemplateTypeChecker
    for TemplateTypeCheckerImpl<'_, D, A, IB, MR, LMR, NMI, CSR, S, M, H>
where
    D: ProgramDriver,
    A: ProgramTypeCheckAdapter,
    IB: IncrementalBuild<(), FileTypeCheckingData>,
    MR: MetadataReader,
    LMR: MetadataReaderWithIndex,
    NMI: NgModuleIndex,
    CSR: ComponentScopeReader,
    S: ComponentScopeReader,
    M: MetadataReader,
    H: HostDirectivesLookup,
{
    fn get_template(
        &mut self,
        component: &ClassDeclaration,
        optimize_for: OptimizeFor,
    ) -> Option<Arc<[r3_ast::Node]>> {
        self.get_latest_component_state(component, optimize_for)
            .data
            .and_then(|d| d.template)
    }

    fn get_host_element(
        &mut self,
        directive: &ClassDeclaration,
        optimize_for: OptimizeFor,
    ) -> Option<HostElement> {
        self.get_latest_component_state(directive, optimize_for)
            .data
            .and_then(|d| d.host_element)
    }

    fn get_diagnostics_for_file(
        &mut self,
        sf: P<SourceFile>,
        optimize_for: OptimizeFor,
    ) -> Vec<TemplateDiagnostic> {
        let empty = FxHashMap::default();
        self.get_diagnostics_for_file_with_precomputed_shims(sf, optimize_for, &empty)
    }

    fn has_any_inline_type_check_blocks(&self) -> bool {
        self.had_any_inlines_cached || self.state.values().any(|fd| fd.has_inlines)
    }

    fn drop_transient_one_shot_data(&mut self) {
        use rayon::prelude::*;
        self.had_any_inlines_cached = self.has_any_inline_type_check_blocks();
        self.program_driver.drop_one_shot_overlays();
        let old_state = std::mem::take(&mut self.state);
        let old_scope = std::mem::take(&mut self.scope_cache);
        self.completion_cache = FxHashMap::default();
        self.symbol_builder_cache = FxHashMap::default();
        self.element_tag_cache = FxHashMap::default();
        if old_state.len() > 16 {
            let state_vec: Vec<_> = old_state.into_iter().collect();
            let scope_vec: Vec<_> = old_scope.into_iter().collect();
            crate::worker_pool().install(|| {
                state_vec.into_par_iter().for_each(drop);
                scope_vec.into_par_iter().for_each(drop);
            });
        }
    }

    fn release_type_check_program(&mut self, clear_overlays: bool) {
        self.completion_cache = FxHashMap::default();
        self.symbol_builder_cache = FxHashMap::default();
        self.element_tag_cache = FxHashMap::default();
        self.scope_cache = FxHashMap::default();
        if clear_overlays {
            self.had_any_inlines_cached = self.has_any_inline_type_check_blocks();
            self.state = IndexMap::new();
            self.is_complete = false;
        }
        self.program_driver.release_type_check_program(clear_overlays);
    }

    fn get_shim_paths_for_file(&self, sf: P<SourceFile>) -> Vec<AbsoluteFsPath> {
        let sf_path = source_file_to_abs_path(&sf);
        self.state
            .get(&sf_path)
            .map_or_else(Vec::new, |fd| fd.shim_data.keys().cloned().collect())
    }

    fn get_diagnostics_for_file_with_precomputed_shims(
        &mut self,
        sf: P<SourceFile>,
        optimize_for: OptimizeFor,
        precomputed_shims: &FxHashMap<AbsoluteFsPath, Vec<P<tsrs_ast::Diagnostic>>>,
    ) -> Vec<TemplateDiagnostic> {
        match optimize_for {
            OptimizeFor::WholeProgram => self.ensure_all_shims_for_all_files(),
            OptimizeFor::SingleFile => self.ensure_all_shims_for_one_file(sf),
        }

        let sf_path = source_file_to_abs_path(&sf);
        let mut diagnostics = in_phase_dyn(self.perf, PerfPhase::TtcDiagnostics, || {
            let Some(file_record) = self.state.get(&sf_path) else {
                return Vec::new();
            };

            let type_check_program = self.program_driver.get_program();
            let ctx = TsCompilerContext::default();
            let mut out: Vec<TemplateDiagnostic> = Vec::new();

            if file_record.has_inlines
                && let Some(inline_sf) = type_check_program.get_source_file(sf_path.as_str())
            {
                let ts_diags = type_check_program.get_semantic_diagnostics(&ctx, Some(inline_sf));
                for diag in ts_diags {
                    if let Some(converted) = convert_diagnostic(diag, file_record.source_manager.as_ref()) {
                        out.push(converted);
                    }
                }
            }

            for (shim_path, shim_record) in &file_record.shim_data {
                if let Some(shim_sf) = type_check_program.get_source_file(shim_path.as_str()) {
                    let semantic_diags = if let Some(pre) = precomputed_shims.get(shim_path) {
                        pre.clone()
                    } else {
                        type_check_program.get_semantic_diagnostics(&ctx, Some(shim_sf))
                    };
                    let filtered = self.filter_shim_diagnostics(shim_sf, semantic_diags);
                    for diag in filtered {
                        if let Some(converted) =
                            convert_diagnostic(diag, file_record.source_manager.as_ref())
                        {
                            out.push(converted);
                        }
                    }
                }
                out.extend(shim_record.genesis_diagnostics.iter().cloned());
                for template_data in shim_record.data.values() {
                    out.extend(template_data.template_parsing_diagnostics.iter().cloned());
                }
            }

            out
        });

        // Merge TemplateSemanticsChecker diagnostics (`NG8005` illegal template-var / `@let` writes)
        // for every component class declared in `sf`.
        let classes_in_sf = collect_classes_in_source_file(sf);
        for cls in classes_in_sf {
            if let Some(tpl) = self.get_template(&cls, optimize_for) {
                let sem_diags = TemplateSemanticsCheckerImpl::check_template_nodes(self, &cls, &tpl);
                diagnostics.extend(sem_diags);
            }
        }

        diagnostics
    }

    fn get_diagnostics_for_component(
        &mut self,
        component: &ClassDeclaration,
    ) -> Vec<TemplateDiagnostic> {
        self.ensure_shim_for_component(component);

        let Some(sf) = get_source_file_of_node(component.node) else {
            return Vec::new();
        };
        let sf_path = source_file_to_abs_path(&sf);
        let shim_path = TypeCheckShimGenerator::shim_for(&sf_path);

        let mut diagnostics = in_phase_dyn(self.perf, PerfPhase::TtcDiagnostics, || {
            let Some(file_record) = self.state.get(&sf_path) else {
                return Vec::new();
            };
            let Some(shim_record) = file_record.shim_data.get(&shim_path) else {
                return Vec::new();
            };

            let id = file_record.source_manager.get_type_check_id(component);
            let type_check_program = self.program_driver.get_program();
            let ctx = TsCompilerContext::default();
            let mut out: Vec<TemplateDiagnostic> = Vec::new();

            if shim_record.has_inlines
                && let Some(inline_sf) = type_check_program.get_source_file(sf_path.as_str())
            {
                for diag in type_check_program.get_semantic_diagnostics(&ctx, Some(inline_sf)) {
                    if let Some(converted) =
                        convert_diagnostic(diag, file_record.source_manager.as_ref())
                        && converted.type_check_id == id
                    {
                        out.push(converted);
                    }
                }
            }

            if let Some(shim_sf) = type_check_program.get_source_file(shim_path.as_str()) {
                let semantic_diags =
                    type_check_program.get_semantic_diagnostics(&ctx, Some(shim_sf));
                let filtered = self.filter_shim_diagnostics(shim_sf, semantic_diags);
                for diag in filtered {
                    if let Some(converted) =
                        convert_diagnostic(diag, file_record.source_manager.as_ref())
                        && converted.type_check_id == id
                    {
                        out.push(converted);
                    }
                }
            }

            out.extend(
                shim_record
                    .genesis_diagnostics
                    .iter()
                    .filter(|d| d.type_check_id == id)
                    .cloned(),
            );
            if let Some(template_data) = shim_record.data.get(&id) {
                out.extend(template_data.template_parsing_diagnostics.iter().cloned());
            }

            out
        });

        if let Some(tpl) = self.get_template(component, OptimizeFor::SingleFile) {
            diagnostics.extend(TemplateSemanticsCheckerImpl::check_template_nodes(
                self, component, &tpl,
            ));
        }

        diagnostics
    }

    fn get_source_mapping_at_tcb_location(
        &self,
        tcb_location: &TcbLocation,
    ) -> Option<FullTemplateMapping> {
        let file_record = if !tcb_location.is_shim_file {
            self.state.get(&tcb_location.tcb_path)?
        } else {
            self.get_file_and_shim_records_for_path(&tcb_location.tcb_path)?
                .0
        };

        let shim_sf = self
            .program_driver
            .get_program()
            .get_source_file(tcb_location.tcb_path.as_str())?;
        get_source_mapping(
            shim_sf,
            tcb_location.position_in_file,
            file_record.source_manager.as_ref(),
            false,
        )
    }

    fn generate_all_type_check_blocks(&mut self) {
        self.ensure_all_shims_for_all_files();
    }

    fn generate_all_type_check_blocks_with_parallel(
        &mut self,
        par_ctx: Option<&crate::transform::api::ParallelAnalysisContext<'_>>,
        fast_exported_ts_ok: bool,
    ) {
        self.ensure_all_shims_for_all_files_with_parallel(par_ctx, fast_exported_ts_ok);
    }

    fn uncached_type_check_files(&mut self) -> Vec<P<SourceFile>> {
        if self.is_complete {
            return Vec::new();
        }
        self.maybe_adopt_prior_results();
        self.original_program
            .get_source_files()
            .iter()
            .copied()
            .filter(|&sf| !self.is_non_user_or_shim_file(sf))
            .filter(|&sf| {
                let sf_path = source_file_to_abs_path(&sf);
                !self.state.get(&sf_path).is_some_and(|fd| fd.is_complete)
            })
            .collect()
    }

    fn is_tracked_type_check_file(&self, file_path: &AbsoluteFsPath) -> bool {
        self.get_file_and_shim_records_for_path(file_path).is_some()
    }

    fn get_type_check_block(&mut self, component: &ClassDeclaration) -> Option<P<Node>> {
        self.get_latest_component_state(component, OptimizeFor::SingleFile)
            .tcb
    }

    fn get_symbol_of_node(
        &mut self,
        node: SymbolNode,
        component: &ClassDeclaration,
    ) -> Option<Symbol> {
        let _ = self.ensure_symbol_builder(component)?;
        let perf = self.perf;
        let builder = self.symbol_builder_cache.get(&component.id)?;
        in_phase_dyn(perf, PerfPhase::TtcSymbol, || builder.get_symbol(node))
    }

    fn get_type_of_symbol(&mut self, symbol: &Symbol) -> Option<P<TsType>> {
        let location = symbol.type_tcb_location()?;
        self.get_type_at_tcb_location(location)
    }

    fn get_type_at_tcb_location(&mut self, location: &TcbLocation) -> Option<P<TsType>> {
        let node = self.resolve_node_at_tcb_location(location)?;
        let program = self.program_driver.get_program();
        let ctx = TsCompilerContext::default();
        let mut checker = if let Some(prog_sf) =
            get_source_file_of_node(node).and_then(|sf| program.get_source_file_by_path(sf.path()))
        {
            program.get_type_checker_for_file(&ctx, prog_sf)
        } else {
            program.get_type_checker(&ctx)
        };
        Some(checker.get_type_at_location(node))
    }

    fn get_ts_symbol_of_symbol(&mut self, symbol: &Symbol) -> Option<P<TsSymbol>> {
        let location = symbol.primary_tcb_location()?;
        let node = self.resolve_node_at_tcb_location(location)?;

        if let Symbol::Directive(dir_sym) = symbol
            && let Some(ts_sym) = self.get_ts_symbol_of_reference(&dir_sym.r#ref)
        {
            return Some(ts_sym);
        }

        if let Symbol::Reference(ref_sym) = symbol {
            if let super::api::ReferenceSymbolTarget::Directive(dir_ref) = &ref_sym.target
                && let Some(ts_sym) = self.get_ts_symbol_of_reference(dir_ref)
            {
                return Some(ts_sym);
            }
            if is_call_expression(node) {
                return None;
            }
        }

        let program = self.program_driver.get_program();
        Self::resolve_ts_symbol_at_node(program, node, false)
    }

    fn get_ts_symbol_of_binding(
        &mut self,
        binding: &super::api::BindingSymbol,
    ) -> Option<P<TsSymbol>> {
        let node = self.resolve_node_at_tcb_location(&binding.tcb_location)?;
        let program = self.program_driver.get_program();
        Self::resolve_ts_symbol_at_node(program, node, false)
    }

    fn get_ts_symbol_of_class_symbol(
        &mut self,
        class_symbol: &super::api::ClassSymbol,
    ) -> Option<P<TsSymbol>> {
        let node = self.resolve_node_at_tcb_location(&class_symbol.tcb_location)?;
        let program = self.program_driver.get_program();
        Self::resolve_ts_symbol_at_node(program, node, class_symbol.is_pipe_class_symbol)
    }

    fn get_global_completions(
        &mut self,
        context: Option<&Template>,
        component: &ClassDeclaration,
        node: Option<SymbolNode>,
    ) -> Option<GlobalCompletion> {
        let _ = self.ensure_completion_engine(component)?;
        let perf = self.perf;
        let engine = self.completion_cache.get(&component.id)?;
        in_phase_dyn(perf, PerfPhase::TtcAutocompletion, || {
            engine.get_global_completions(context, node)
        })
    }

    fn get_global_ts_context(&mut self, component: &ClassDeclaration) -> Option<TcbLocation> {
        self.ensure_completion_engine(component)?
            .get_global_ts_context()
    }

    fn get_expression_completion_location(
        &mut self,
        expr: ExpressionCompletionTarget,
        component: &ClassDeclaration,
    ) -> Option<TcbLocation> {
        let _ = self.ensure_completion_engine(component)?;
        let perf = self.perf;
        let engine = self.completion_cache.get(&component.id)?;
        in_phase_dyn(perf, PerfPhase::TtcAutocompletion, || {
            engine.get_expression_completion_location(&expr)
        })
    }

    fn get_expression_completions(
        &mut self,
        expr: ExpressionCompletionTarget,
        component: &ClassDeclaration,
    ) -> Option<Vec<ExpressionCompletion>> {
        let _ = self.ensure_completion_engine(component)?;
        let program = self.program_driver.get_program();
        let perf = self.perf;
        let engine = self.completion_cache.get(&component.id)?;
        let comp_sf = get_source_file_of_node(component.node)
            .and_then(|sf| program.get_source_file_by_path(sf.path()));
        in_phase_dyn(perf, PerfPhase::TtcAutocompletion, || {
            let ctx = TsCompilerContext::default();
            let mut checker = if let Some(sf) = comp_sf {
                program.get_type_checker_for_file(&ctx, sf)
            } else {
                program.get_type_checker(&ctx)
            };
            engine.collect_expression_completions(&expr, &mut checker)
        })
    }

    fn get_literal_completion_location(
        &mut self,
        node: LiteralCompletionTarget,
        component: &ClassDeclaration,
    ) -> Option<TcbLocation> {
        let _ = self.ensure_completion_engine(component)?;
        let perf = self.perf;
        let engine = self.completion_cache.get(&component.id)?;
        in_phase_dyn(perf, PerfPhase::TtcAutocompletion, || {
            engine.get_literal_completion_location(&node)
        })
    }

    fn get_potential_template_directives(
        &mut self,
        component: &ClassDeclaration,
        options: GetPotentialAngularMetaOptions,
    ) -> Vec<PotentialDirective> {
        let mut resulting: IndexMap<String, PotentialDirective> = IndexMap::new();

        if let Some(scope) = self.component_scope_reader.get_scope_for_component(component) {
            let scope_data = self.get_cached_scope_data(component, &scope);
            for d in scope_data.directives {
                let key = format!("{}#{}", d.r#ref.file_path, d.r#ref.position);
                resulting.insert(key, d);
            }
        }

        let current_file = get_source_file_of_node(component.node)
            .map_or_else(|| component.source_file_path.clone(), |sf| sf.file_name().to_owned());

        for dir_class in self.local_meta_reader.get_known(MetaKind::Directive) {
            let dir_file = get_source_file_of_node(dir_class.node)
                .map_or_else(|| dir_class.source_file_path.clone(), |sf| sf.file_name().to_owned());
            if !options.include_external_module && dir_file != current_file {
                continue;
            }
            let ref_ = Reference::new(dir_class);
            let Some(meta) = self.meta_reader.get_directive_metadata(&ref_) else {
                continue;
            };
            let Some(mut pd) = self.scope_data_of_directive_meta(&meta) else {
                continue;
            };
            let key = format!("{}#{}", pd.r#ref.file_path, pd.r#ref.position);
            if !resulting.contains_key(&key) {
                pd.is_in_scope = false;
                resulting.insert(key, pd);
            }
        }

        if options.include_external_module {
            for &sf in self.original_program.get_source_files() {
                if !sf.is_declaration_file() {
                    continue;
                }
                let text = sf.text();
                if !text.contains("ɵdir") && !text.contains("ɵcmp") {
                    continue;
                }
                for dir_class in collect_classes_in_source_file(sf) {
                    let ref_ = Reference::new(dir_class);
                    let Some(meta) = self.meta_reader.get_directive_metadata(&ref_) else {
                        continue;
                    };
                    let Some(mut pd) = self.scope_data_of_directive_meta(&meta) else {
                        continue;
                    };
                    let key = format!("{}#{}", pd.r#ref.file_path, pd.r#ref.position);
                    if !resulting.contains_key(&key) {
                        pd.is_in_scope = false;
                        resulting.insert(key, pd);
                    }
                }
            }
        }

        resulting.into_values().collect()
    }

    fn get_potential_pipes(&mut self, component: &ClassDeclaration) -> Vec<PotentialPipe> {
        let mut resulting: IndexMap<String, PotentialPipe> = IndexMap::new();

        if let Some(scope) = self.component_scope_reader.get_scope_for_component(component) {
            let scope_data = self.get_cached_scope_data(component, &scope);
            for p in scope_data.pipes {
                let key = format!("{}#{}", p.r#ref.file_path, p.r#ref.position);
                resulting.insert(key, p);
            }
        }

        for pipe_class in self.local_meta_reader.get_known(MetaKind::Pipe) {
            let ref_ = Reference::new(pipe_class);
            let Some(pipe_meta) = self.meta_reader.get_pipe_metadata(&ref_) else {
                continue;
            };
            let mut pp = self.scope_data_of_pipe_meta(&pipe_meta);
            let key = format!("{}#{}", pp.r#ref.file_path, pp.r#ref.position);
            if !resulting.contains_key(&key) {
                pp.is_in_scope = false;
                resulting.insert(key, pp);
            }
        }

        for &sf in self.original_program.get_source_files() {
            if !sf.is_declaration_file() || !sf.text().contains("ɵpipe") {
                continue;
            }
            for pipe_class in collect_classes_in_source_file(sf) {
                let ref_ = Reference::new(pipe_class);
                let Some(pipe_meta) = self.meta_reader.get_pipe_metadata(&ref_) else {
                    continue;
                };
                let mut pp = self.scope_data_of_pipe_meta(&pipe_meta);
                let key = format!("{}#{}", pp.r#ref.file_path, pp.r#ref.position);
                if !resulting.contains_key(&key) {
                    pp.is_in_scope = false;
                    resulting.insert(key, pp);
                }
            }
        }

        resulting.into_values().collect()
    }

    fn get_potential_element_tags(
        &mut self,
        component: &ClassDeclaration,
        options: GetPotentialAngularMetaOptions,
    ) -> IndexMap<String, Option<PotentialDirective>> {
        let cache_key = (component.id, options.include_external_module);
        if let Some(cached) = self.element_tag_cache.get(&cache_key) {
            return cached.clone();
        }

        let mut tag_map: IndexMap<String, Option<PotentialDirective>> = IndexMap::new();
        for tag in DOM_REGISTRY.all_known_element_names() {
            tag_map.insert(tag, None);
        }

        let directives = self.get_potential_template_directives(component, options);
        for dir in directives {
            let Some(selector_str) = dir.selector.as_deref() else {
                continue;
            };
            if let Ok(selectors) = CssSelector::parse(selector_str) {
                for sel in selectors {
                    if let Some(el_tag) = sel.element
                        && !tag_map.contains_key(&el_tag)
                    {
                        tag_map.insert(el_tag, Some(dir.clone()));
                    }
                }
            }
        }

        self.element_tag_cache.insert(cache_key, tag_map.clone());
        tag_map
    }

    fn get_elements_in_file_scope(
        &mut self,
        component: &ClassDeclaration,
    ) -> IndexMap<String, Option<PotentialDirective>> {
        let mut tag_map = IndexMap::new();
        let directives = self.get_potential_template_directives(
            component,
            GetPotentialAngularMetaOptions {
                include_external_module: false,
            },
        );
        for dir in directives {
            let Some(selector_str) = dir.selector.as_deref() else {
                continue;
            };
            if let Ok(selectors) = CssSelector::parse(selector_str) {
                for sel in selectors {
                    if let Some(el_tag) = sel.element
                        && !tag_map.contains_key(&el_tag)
                    {
                        tag_map.insert(el_tag, Some(dir.clone()));
                    }
                }
            }
        }
        tag_map
    }

    fn get_potential_imports_for(
        &mut self,
        to_import: &Reference<ClassDeclaration>,
        in_context: P<Node>,
        import_mode: PotentialImportMode,
        resolver: Option<&dyn PotentialDirectiveModuleSpecifierResolver>,
    ) -> Vec<PotentialImport> {
        let mut imports = Vec::new();
        let (is_standalone, target_node) =
            if let Some(dir_meta) = self.meta_reader.get_directive_metadata(to_import) {
                (dir_meta.is_standalone, dir_meta.r#ref.node)
            } else if let Some(pipe_meta) = self.meta_reader.get_pipe_metadata(to_import) {
                (pipe_meta.is_standalone, pipe_meta.r#ref.node)
            } else {
                return imports;
            };

        let mut highest_priority_idx: Option<usize> = None;

        if (is_standalone || import_mode == PotentialImportMode::ForceDirect)
            && let Some(mut emitted) =
                self.emit_potential_import(PotentialImportKind::Standalone, to_import, in_context)
        {
            if let Some(detail) = resolver.and_then(|r| r.resolve(to_import, Some(in_context))) {
                emitted.module_specifier = Some(detail.module_specifier);
                emitted.symbol_name = detail.export_name;
                highest_priority_idx.get_or_insert(imports.len());
            }
            imports.push(emitted);
        }

        for exporter in self.ng_module_index.get_ng_modules_exporting(&target_node) {
            if let Some(mut emitted) =
                self.emit_potential_import(PotentialImportKind::NgModule, &exporter, in_context)
            {
                if let Some(detail) = resolver.and_then(|r| r.resolve(&exporter, Some(in_context))) {
                    emitted.module_specifier = Some(detail.module_specifier);
                    emitted.symbol_name = detail.export_name;
                    highest_priority_idx.get_or_insert(imports.len());
                }
                imports.push(emitted);
            }
        }

        if let Some(idx) = highest_priority_idx
            && idx > 0
        {
            let high = imports.remove(idx);
            imports.insert(0, high);
        }

        imports
    }

    fn get_primary_angular_decorator(&mut self, target: &ClassDeclaration) -> Option<P<Node>> {
        if let Some(sf) = get_source_file_of_node(target.node) {
            self.ensure_all_shims_for_one_file(sf);
        }
        let ref_ = Reference::new(target.clone());
        if let Some(dir) = self.meta_reader.get_directive_metadata(&ref_) {
            return dir.decorator;
        }
        if let Some(pipe) = self.meta_reader.get_pipe_metadata(&ref_) {
            return pipe.decorator;
        }
        if let Some(ng_mod) = self.meta_reader.get_ng_module_metadata(&ref_) {
            return ng_mod.decorator;
        }
        None
    }

    fn get_owning_ng_module(&self, component: &ClassDeclaration) -> Option<ClassDeclaration> {
        let ref_ = Reference::new(component.clone());
        if self
            .meta_reader
            .get_directive_metadata(&ref_)
            .is_some_and(|m| m.is_standalone)
        {
            return None;
        }
        match self.component_scope_reader.get_scope_for_component(component)? {
            ComponentScope::NgModule(m) => Some(m.ng_module.clone()),
            ComponentScope::Standalone(_) => None,
        }
    }

    fn get_potential_dom_bindings(&self, tag_name: &str) -> Vec<PotentialDomBinding> {
        DOM_REGISTRY
            .all_known_attributes_of_element(tag_name)
            .into_iter()
            .map(|attr| PotentialDomBinding {
                attribute: attr.to_owned(),
                property: DOM_REGISTRY.get_mapped_prop_name(attr).to_owned(),
            })
            .collect()
    }

    fn get_potential_dom_events(&self, tag_name: &str) -> Vec<String> {
        DOM_REGISTRY
            .all_known_events_of_element(tag_name)
            .into_iter()
            .map(str::to_owned)
            .collect()
    }

    fn get_directive_metadata(
        &self,
        dir: &ClassDeclaration,
    ) -> Option<TypeCheckableDirectiveMeta> {
        self.type_check_scope_registry
            .get_type_check_directive_metadata(&Reference::new(dir.clone()))
    }

    fn get_ng_module_metadata(&self, module: &ClassDeclaration) -> Option<NgModuleMeta> {
        self.meta_reader
            .get_ng_module_metadata(&Reference::new(module.clone()))
    }

    fn get_pipe_metadata(&self, pipe: &ClassDeclaration) -> Option<PipeMeta> {
        self.meta_reader
            .get_pipe_metadata(&Reference::new(pipe.clone()))
    }

    fn get_directives_of_node(
        &mut self,
        component: &ClassDeclaration,
        node: &DirectiveOwner,
    ) -> Option<Vec<TypeCheckableDirectiveMeta>> {
        self.get_latest_component_state(component, OptimizeFor::SingleFile)
            .data?
            .bound_target
            .get_directives_of_node(node)
            .map( <[TypeCheckableDirectiveMeta]>::to_vec)
    }

    fn get_foreign_component(
        &mut self,
        component: &ClassDeclaration,
        element: &Element,
    ) -> Option<T2ForeignComponentMeta> {
        self.get_latest_component_state(component, OptimizeFor::SingleFile)
            .data?
            .bound_target
            .get_foreign_component(element)
            .cloned()
    }

    fn get_used_directives(
        &mut self,
        component: &ClassDeclaration,
    ) -> Option<Vec<TypeCheckableDirectiveMeta>> {
        Some(
            self.get_latest_component_state(component, OptimizeFor::SingleFile)
                .data?
                .bound_target
                .get_used_directives(),
        )
    }

    fn get_used_pipes(&mut self, component: &ClassDeclaration) -> Option<Vec<String>> {
        Some(
            self.get_latest_component_state(component, OptimizeFor::SingleFile)
                .data?
                .bound_target
                .get_used_pipes(),
        )
    }

    fn invalidate_class(&mut self, clazz: &ClassDeclaration) {
        self.completion_cache.remove(&clazz.id);
        self.symbol_builder_cache.remove(&clazz.id);
        self.scope_cache.remove(&clazz.id);
        self.element_tag_cache.remove(&(clazz.id, false));
        self.element_tag_cache.remove(&(clazz.id, true));

        if let Some(sf) = get_source_file_of_node(clazz.node) {
            let sf_path = source_file_to_abs_path(&sf);
            let shim_path = TypeCheckShimGenerator::shim_for(&sf_path);
            let file_data = self.get_or_insert_file_data(&sf_path);
            let _ = file_data.source_manager.get_type_check_id(clazz);
            file_data.shim_data.shift_remove(&shim_path);
            file_data.is_complete = false;
        }
        self.is_complete = false;
    }

    fn get_expression_target(
        &mut self,
        expression: &AST,
        clazz: &ClassDeclaration,
    ) -> Option<TemplateEntity> {
        self.get_latest_component_state(clazz, OptimizeFor::SingleFile)
            .data?
            .bound_target
            .get_expression_target(expression)
            .cloned()
    }

    fn get_type_check_program(&self) -> &'static Program {
        self.program_driver.get_program()
    }

    fn set_retain_incremental_state(&mut self, retain: bool) {
        self.retain_incremental_state = retain;
    }

    fn collect_whole_program_ng_diagnostics_parallel(
        &mut self,
        files: &[P<SourceFile>],
        precomputed_shims: &FxHashMap<AbsoluteFsPath, Vec<P<tsrs_ast::Diagnostic>>>,
        par_scope_reader: &(dyn ComponentScopeReader + Sync),
        par_tc_scope_reg: &(dyn crate::scope::TypeCheckScopeLookup + Sync),
        par_validator: &(dyn Fn(P<SourceFile>) -> Option<Vec<crate::diagnostics::NgDiagnostic>>
              + Sync),
        extended_check: Option<(
            &crate::core::NgCompilerOptions,
            &(dyn Fn(P<SourceFile>) -> Vec<ClassDeclaration> + Sync),
        )>,
    ) -> Option<Vec<Vec<crate::diagnostics::NgDiagnostic>>> {
        use rayon::prelude::*;

        self.ensure_all_shims_for_all_files();

        let state_ref = &self.state;
        let tc_program = self.program_driver.get_program();
        let inlining_mode = self.program_driver.inlining_mode();
        let config_ref = &self.config;
        let prepared_ext_plan = extended_check.map(|(ext_opts, _)| {
            crate::typecheck::extended::extended_template_checker::PreparedExtendedCheckPlan::from_options(
                ext_opts,
            )
        });
        let prepared_ext_ref = prepared_ext_plan.as_ref();

        let can_group_by_checker = !tc_program.single_threaded()
            && files
                .iter()
                .all(|sf| tc_program.get_source_file_by_path(sf.path()).is_some());

        let results: Vec<Vec<crate::diagnostics::NgDiagnostic>> = if can_group_by_checker {
            let tc_sfs: Vec<P<SourceFile>> = files
                .iter()
                .map(|sf| {
                    let sf_path = source_file_to_abs_path(sf);
                    if let Some(file_rec) = state_ref.get(&sf_path)
                        && let Some(shim_path) = file_rec.shim_data.keys().next()
                        && let Some(shim_sf) = tc_program.get_source_file(shim_path.as_str())
                    {
                        return shim_sf;
                    }
                    tc_program
                        .get_source_file_by_path(sf.path())
                        .expect("verified above")
                })
                .collect();
            let slots: Vec<std::sync::Mutex<Vec<crate::diagnostics::NgDiagnostic>>> =
                (0..files.len())
                    .map(|_| std::sync::Mutex::new(Vec::new()))
                    .collect();
            if !tc_program.single_threaded() {
                drop(tc_program.get_type_checker(&TsCompilerContext::default()));
            }
            let caller_fs = crate::file_system::active_file_system_opt();
            let (_, val_results): ((), Vec<Option<Vec<crate::diagnostics::NgDiagnostic>>>) =
                crate::worker_pool().install(|| {
                    rayon::join(
                        || {
                            let group_ctx = TsCompilerContext::default();
                            tc_program.for_each_checker_group(&group_ctx, &tc_sfs, |checker, idx, _| {
                                tsrs_ast::use_id_blocks();
                                let _fs_guard =
                                    crate::file_system::ScopedThreadFileSystemGuard::enter_opt(
                                        caller_fs.as_ref(),
                                    );
                                let sf = files[idx];
                                let checker_addr = std::ptr::from_ref(checker) as usize;
                                let saved_brand_cache = GROUP_SIGNAL_BRAND_CACHE.with(|cell| {
                                    let mut guard = cell.borrow_mut();
                                    if guard.0 != checker_addr {
                                        guard.0 = checker_addr;
                                        guard.1.clear();
                                    }
                                    std::mem::take(&mut guard.1)
                                });
                                let mut worker_ttc = WorkerReadOnlyTypeChecker {
                                    state: state_ref,
                                    tc_program,
                                    inlining_mode,
                                    config: config_ref,
                                    par_scope_reader,
                                    par_tc_scope_reg,
                                    symbol_builder_cache: FxHashMap::default(),
                                    type_at_node_cache: FxHashMap::default(),
                                    signal_brand_cache: saved_brand_cache,
                                    borrowed_checker: Some(std::ptr::from_mut(checker)),
                                    last_component_data: std::cell::Cell::new(None),
                                };
                                let mut per_file_ng = Vec::new();
                                for tpl_diag in
                                    worker_ttc.collect_file_diagnostics(sf, precomputed_shims)
                                {
                                    per_file_ng.push(tpl_diag.into_ng_diagnostic());
                                }
                                if let (Some((ext_opts, get_ext_classes)), Some(plan)) =
                                    (extended_check, prepared_ext_ref)
                                {
                                    let ext_classes = get_ext_classes(sf);
                                    for cls in &ext_classes {
                                        for tpl_diag in
                                            plan.check_component(&mut worker_ttc, ext_opts, cls)
                                        {
                                            per_file_ng.push(tpl_diag.into_ng_diagnostic());
                                        }
                                    }
                                }
                                GROUP_SIGNAL_BRAND_CACHE.with(|cell| {
                                    cell.borrow_mut().1 =
                                        std::mem::take(&mut worker_ttc.signal_brand_cache);
                                });
                                *slots[idx].lock().unwrap() = per_file_ng;
                            });
                        },
                        || {
                            files
                                .par_iter()
                                .map(|&sf| {
                                    let _fs_guard =
                                        crate::file_system::ScopedThreadFileSystemGuard::enter_opt(
                                            caller_fs.as_ref(),
                                        );
                                    par_validator(sf)
                                })
                                .collect()
                        },
                    )
                });
            slots
                .into_iter()
                .zip(val_results)
                .map(|(m, val_opt)| {
                    let tpl_diags = m.into_inner().unwrap();
                    if let Some(mut vals) = val_opt {
                        vals.extend(tpl_diags);
                        vals
                    } else {
                        tpl_diags
                    }
                })
                .collect()
        } else {
            if !tc_program.single_threaded() {
                drop(tc_program.get_type_checker(&TsCompilerContext::default()));
            }
            let caller_fs = crate::file_system::active_file_system_opt();
            crate::worker_pool().install(|| {
                files
                    .par_iter()
                    .map_init(
                        || WorkerReadOnlyTypeChecker {
                            state: state_ref,
                            tc_program,
                            inlining_mode,
                            config: config_ref,
                            par_scope_reader,
                            par_tc_scope_reg,
                            symbol_builder_cache: FxHashMap::default(),
                            type_at_node_cache: FxHashMap::default(),
                            signal_brand_cache: FxHashMap::default(),
                            borrowed_checker: None,
                            last_component_data: std::cell::Cell::new(None),
                        },
                        |worker_ttc, &sf| {
                            tsrs_ast::use_id_blocks();
                            let _fs_guard =
                                crate::file_system::ScopedThreadFileSystemGuard::enter_opt(
                                    caller_fs.as_ref(),
                                );
                            let mut per_file_ng = Vec::new();

                            if let Some(val_diags) = par_validator(sf) {
                                per_file_ng.extend(val_diags);
                            }

                            for tpl_diag in
                                worker_ttc.collect_file_diagnostics(sf, precomputed_shims)
                            {
                                per_file_ng.push(tpl_diag.into_ng_diagnostic());
                            }

                            if let (Some((ext_opts, get_ext_classes)), Some(plan)) =
                                (extended_check, prepared_ext_ref)
                            {
                                let ext_classes = get_ext_classes(sf);
                                for cls in &ext_classes {
                                    for tpl_diag in
                                        plan.check_component(worker_ttc, ext_opts, cls)
                                    {
                                        per_file_ng.push(tpl_diag.into_ng_diagnostic());
                                    }
                                }
                            }
                            worker_ttc.symbol_builder_cache.clear();
                            worker_ttc.type_at_node_cache.clear();
                            worker_ttc.signal_brand_cache.clear();

                            per_file_ng
                        },
                    )
                    .collect()
            })
        };

        Some(results)
    }

    fn collect_fused_whole_program_diagnostics_parallel(
        &mut self,
        orig_program: &'static Program,
        files: &[P<SourceFile>],
        par_scope_reader: &(dyn ComponentScopeReader + Sync),
        par_tc_scope_reg: &(dyn crate::scope::TypeCheckScopeLookup + Sync),
        par_validator: &(dyn Fn(P<SourceFile>) -> Option<Vec<crate::diagnostics::NgDiagnostic>>
              + Sync),
        extended_check: Option<(
            &crate::core::NgCompilerOptions,
            &(dyn Fn(P<SourceFile>) -> Vec<ClassDeclaration> + Sync),
        )>,
    ) -> Option<crate::typecheck::api::FusedWholeProgramDiagnostics> {
        use rayon::prelude::*;

        self.ensure_all_shims_for_all_files();

        let tc_program = self.program_driver.get_program();
        if tc_program.single_threaded() || self.has_any_inline_type_check_blocks() {
            return None;
        }

        let state_ref = &self.state;
        let mut tc_sfs = Vec::with_capacity(files.len());
        let mut group_anchors = Vec::with_capacity(files.len());
        for &orig_sf in files {
            let tc_sf = tc_program.get_source_file_by_path(orig_sf.path())?;
            let tc_t = tc_sf.text();
            let orig_t = orig_sf.text();
            if tc_t.len() != orig_t.len()
                || (!std::ptr::eq(tc_t.as_ptr(), orig_t.as_ptr()) && tc_t != orig_t)
            {
                return None;
            }
            let sf_path = source_file_to_abs_path(&orig_sf);
            let anchor = state_ref
                .get(&sf_path)
                .and_then(|rec| rec.shim_data.keys().next())
                .and_then(|shim_path| tc_program.get_source_file(shim_path.as_str()))
                .unwrap_or(tc_sf);
            tc_sfs.push(tc_sf);
            group_anchors.push(anchor);
        }

        tc_program.bind_source_files();

        let inlining_mode = self.program_driver.inlining_mode();
        let config_ref = &self.config;
        let prepared_ext_plan = extended_check.map(|(ext_opts, _)| {
            crate::typecheck::extended::extended_template_checker::PreparedExtendedCheckPlan::from_options(
                ext_opts,
            )
        });
        let prepared_ext_ref = prepared_ext_plan.as_ref();

        type SlotPair = (
            Vec<P<tsrs_ast::Diagnostic>>,
            Vec<crate::diagnostics::NgDiagnostic>,
        );
        let slots: Vec<std::sync::Mutex<SlotPair>> = (0..files.len())
            .map(|_| std::sync::Mutex::new((Vec::new(), Vec::new())))
            .collect();

        if !tc_program.single_threaded() {
            drop(tc_program.get_type_checker(&TsCompilerContext::default()));
        }

        let caller_fs = crate::file_system::active_file_system_opt();
        let val_results: Vec<Option<Vec<crate::diagnostics::NgDiagnostic>>> =
            crate::worker_pool().install(|| {
                let (_, vals) = rayon::join(
                    || {
                        let group_ctx = TsCompilerContext::default();
                        tc_program.for_each_checker_group(&group_ctx, &group_anchors, |checker, idx, _| {
                            tsrs_ast::use_id_blocks();
                            let _fs_guard =
                                crate::file_system::ScopedThreadFileSystemGuard::enter_opt(
                                    caller_fs.as_ref(),
                                );
                            let orig_sf = files[idx];
                            let tc_sf = tc_sfs[idx];
                            let ctx = TsCompilerContext::default();

                            let syn = orig_program.get_syntactic_diagnostics(&ctx, Some(orig_sf));
                            let bind = tc_program.get_bind_diagnostics(&ctx, Some(tc_sf));
                            let sem_raw =
                                tc_program.get_semantic_diagnostics_with_checker(&ctx, checker, tc_sf);
                            let sem = tsrs_compiler::sort_and_deduplicate_diagnostics(&sem_raw);
                            let mut raw_ts =
                                Vec::with_capacity(syn.len() + bind.len() + sem.len());
                            raw_ts.extend_from_slice(&syn);
                            raw_ts.extend_from_slice(&bind);
                            raw_ts.extend(sem);

                            let checker_addr = std::ptr::from_ref(checker) as usize;
                            let saved_brand_cache = GROUP_SIGNAL_BRAND_CACHE.with(|cell| {
                                let mut guard = cell.borrow_mut();
                                if guard.0 != checker_addr {
                                    guard.0 = checker_addr;
                                    guard.1.clear();
                                }
                                std::mem::take(&mut guard.1)
                            });

                            let mut worker_ttc = WorkerReadOnlyTypeChecker {
                                state: state_ref,
                                tc_program,
                                inlining_mode,
                                config: config_ref,
                                par_scope_reader,
                                par_tc_scope_reg,
                                symbol_builder_cache: FxHashMap::default(),
                                type_at_node_cache: FxHashMap::default(),
                                signal_brand_cache: saved_brand_cache,
                                borrowed_checker: Some(std::ptr::from_mut(checker)),
                                last_component_data: std::cell::Cell::new(None),
                            };

                            let mut per_file_ng = Vec::new();
                            for tpl_diag in worker_ttc
                                .collect_file_diagnostics_with_borrowed_checker(orig_sf, checker)
                            {
                                per_file_ng.push(tpl_diag.into_ng_diagnostic());
                            }
                            if let (Some((ext_opts, get_ext_classes)), Some(plan)) =
                                (extended_check, prepared_ext_ref)
                            {
                                let ext_classes = get_ext_classes(orig_sf);
                                for cls in &ext_classes {
                                    for tpl_diag in
                                        plan.check_component(&mut worker_ttc, ext_opts, cls)
                                    {
                                        per_file_ng.push(tpl_diag.into_ng_diagnostic());
                                    }
                                }
                            }

                            GROUP_SIGNAL_BRAND_CACHE.with(|cell| {
                                cell.borrow_mut().1 =
                                    std::mem::take(&mut worker_ttc.signal_brand_cache);
                            });

                            *slots[idx].lock().unwrap() = (raw_ts, per_file_ng);
                        });
                    },
                    || {
                        files
                            .par_iter()
                            .map(|&sf| {
                                tsrs_ast::use_id_blocks();
                                let _fs_guard =
                                    crate::file_system::ScopedThreadFileSystemGuard::enter_opt(
                                        caller_fs.as_ref(),
                                    );
                                par_validator(sf)
                            })
                            .collect()
                    },
                );
                vals
            });

        let mut per_file_raw_ts = Vec::with_capacity(files.len());
        let mut per_file_ng = Vec::with_capacity(files.len());
        for (slot, val_opt) in slots.into_iter().zip(val_results) {
            let (raw_ts, tpl_and_ext) = slot.into_inner().unwrap();
            per_file_raw_ts.push(raw_ts);
            let combined_ng = match val_opt {
                Some(mut v) => {
                    if !tpl_and_ext.is_empty() {
                        v.extend(tpl_and_ext);
                    }
                    v
                }
                None => tpl_and_ext,
            };
            per_file_ng.push(combined_ng);
        }

        Some(crate::typecheck::api::FusedWholeProgramDiagnostics {
            per_file_raw_ts,
            per_file_ng,
        })
    }

    fn make_template_diagnostic(
        &self,
        clazz: &ClassDeclaration,
        source_span: TemplateSpan,
        category: NgDiagnosticCategory,
        error_code: ErrorCode,
        message: NgDiagnosticMessageText,
        related_information: Option<Vec<TemplateRelatedMessage>>,
    ) -> Option<TemplateDiagnostic> {
        let sf = get_source_file_of_node(clazz.node)?;
        let sf_path = source_file_to_abs_path(&sf);
        let file_record = self.state.get(&sf_path)?;
        let id = file_record.source_manager.get_type_check_id(clazz);
        let mapping = file_record.source_manager.get_template_source_mapping(&id)?;
        let span = match source_span {
            TemplateSpan::Parse(p) => p,
            TemplateSpan::Absolute(abs) => file_record
                .source_manager
                .to_template_parse_source_span(&id, abs)?,
        };

        let mut diag = make_template_diagnostic(
            id,
            &mapping,
            &span,
            category,
            ng_error_code(error_code),
            message,
            related_information.as_deref(),
            None,
        );
        diag.error_code = Some(error_code);
        Some(diag)
    }
}

// ============================================================================
// Internal TypeCheckingHost Implementations & Helpers
// ============================================================================

fn clear_shim_data_using_inlines_on_map(
    state: &mut IndexMap<AbsoluteFsPath, FileTypeCheckingData>,
    is_complete: &mut bool,
) {
    for file_data in state.values_mut() {
        if !file_data.has_inlines {
            continue;
        }
        file_data.shim_data.retain(|_, shim| !shim.has_inlines);
        file_data.has_inlines = false;
        file_data.is_complete = false;
        *is_complete = false;
    }
}

struct WholeProgramHost<'a> {
    state: &'a mut IndexMap<AbsoluteFsPath, FileTypeCheckingData>,
}

impl TypeCheckingHost for WholeProgramHost<'_> {
    fn get_source_manager(&mut self, sf_path: &AbsoluteFsPath) -> Arc<TemplateSourceManager> {
        let entry = self.state.entry(sf_path.clone()).or_default();
        Arc::clone(&entry.source_manager)
    }

    fn should_check_class(&mut self, node: &ClassDeclaration) -> bool {
        let Some(sf) = get_source_file_of_node(node.node) else {
            return false;
        };
        let sf_path = source_file_to_abs_path(&sf);
        let shim_path = TypeCheckShimGenerator::shim_for(&sf_path);
        let entry = self.state.entry(sf_path).or_default();
        !entry.is_complete && !entry.shim_data.contains_key(&shim_path)
    }

    fn record_shim_data(&mut self, sf_path: &AbsoluteFsPath, data: ShimTypeCheckingData) {
        let entry = self.state.entry(sf_path.clone()).or_default();
        if data.has_inlines {
            entry.has_inlines = true;
        }
        entry.shim_data.insert(data.path.clone(), data);
    }

    fn record_complete(&mut self, sf_path: &AbsoluteFsPath) {
        self.state.entry(sf_path.clone()).or_default().is_complete = true;
    }
}

struct SingleFileHost<'a> {
    sf_path: AbsoluteFsPath,
    target_shim_path: Option<AbsoluteFsPath>,
    seen_inlines: bool,
    state: &'a mut IndexMap<AbsoluteFsPath, FileTypeCheckingData>,
    is_complete: &'a mut bool,
}

impl TypeCheckingHost for SingleFileHost<'_> {
    fn get_source_manager(&mut self, sf_path: &AbsoluteFsPath) -> Arc<TemplateSourceManager> {
        debug_assert_eq!(&self.sf_path, sf_path);
        let entry = self.state.entry(sf_path.clone()).or_default();
        Arc::clone(&entry.source_manager)
    }

    fn should_check_class(&mut self, node: &ClassDeclaration) -> bool {
        let Some(sf) = get_source_file_of_node(node.node) else {
            return false;
        };
        let node_sf_path = source_file_to_abs_path(&sf);
        if node_sf_path != self.sf_path {
            return false;
        }
        let shim_path = TypeCheckShimGenerator::shim_for(&self.sf_path);
        if let Some(expected_shim) = &self.target_shim_path
            && &shim_path != expected_shim
        {
            return false;
        }
        !self
            .state
            .get(&self.sf_path)
            .is_some_and(|fd| fd.shim_data.contains_key(&shim_path))
    }

    fn record_shim_data(&mut self, sf_path: &AbsoluteFsPath, data: ShimTypeCheckingData) {
        debug_assert_eq!(&self.sf_path, sf_path);
        if data.has_inlines && !self.seen_inlines {
            clear_shim_data_using_inlines_on_map(self.state, self.is_complete);
            self.seen_inlines = true;
        }
        let entry = self.state.entry(sf_path.clone()).or_default();
        if data.has_inlines {
            entry.has_inlines = true;
        }
        entry.shim_data.insert(data.path.clone(), data);
    }

    fn record_complete(&mut self, sf_path: &AbsoluteFsPath) {
        debug_assert_eq!(&self.sf_path, sf_path);
        self.state.entry(sf_path.clone()).or_default().is_complete = true;
    }
}

fn collect_generated_tcb_ranges(sf: P<SourceFile>) -> Vec<GeneratedRange> {
    let mut ranges = Vec::new();
    collect_ranges_recursive(sf.as_node(), sf, &mut ranges);
    ranges
}

fn collect_ranges_recursive(node: P<Node>, sf: P<SourceFile>, ranges: &mut Vec<GeneratedRange>) {
    if is_interface_declaration(node) {
        return;
    }
    if is_function_declaration(node)
        && let Some(name) = node.name()
        && name.text().starts_with(TCB_FUNCTION_PREFIX)
    {
        if let (Some(pos), Some(end)) = (node_start(node, Some(sf)), node.end().source_offset()) {
            ranges.push(GeneratedRange { pos, end });
        }
        return;
    }
    node.for_each_child(&mut |child| {
        collect_ranges_recursive(child, sf, ranges);
        false
    });
}

fn find_class_decl_containing(root: P<Node>, pos: u32) -> Option<P<Node>> {
    let mut found = None;
    root.for_each_child(&mut |child| {
        let Some(c_pos) = child.pos().source_offset() else {
            return false;
        };
        let Some(c_end) = child.end().source_offset() else {
            return false;
        };
        if c_pos <= pos && pos < c_end {
            if let Some(nested) = find_class_decl_containing(child, pos) {
                found = Some(nested);
                return true;
            }
            if is_class_declaration(child) {
                found = Some(child);
                return true;
            }
        }
        false
    });
    found
}

fn collect_classes_in_source_file(sf: P<SourceFile>) -> Vec<ClassDeclaration> {
    let mut out = Vec::new();
    let src = sf.text();
    for &stmt in sf.statements().nodes() {
        let k = stmt.kind();
        if matches!(
            k,
            tsrs_ast::Kind::ImportDeclaration
                | tsrs_ast::Kind::InterfaceDeclaration
                | tsrs_ast::Kind::TypeAliasDeclaration
                | tsrs_ast::Kind::EnumDeclaration
        ) {
            continue;
        }
        if k == tsrs_ast::Kind::ClassDeclaration {
            if let Some(cls) = ClassDeclaration::try_from_node(stmt) {
                out.push(cls);
            }
            // Only recurse into class members if a nested `class` keyword exists inside the class body.
            if let (Some(pos), Some(end)) = (stmt.pos().source_offset(), stmt.end().source_offset())
                && let Some(slice) = src.get(pos as usize..end as usize)
            {
                let mut matches_it = slice.match_indices("class");
                let _ = matches_it.next();
                if matches_it.next().is_some() {
                    stmt.for_each_child(&mut |child| {
                        collect_classes_recursive(child, &mut out);
                        false
                    });
                }
            } else {
                stmt.for_each_child(&mut |child| {
                    collect_classes_recursive(child, &mut out);
                    false
                });
            }
            continue;
        }
        if let (Some(pos), Some(end)) = (stmt.pos().source_offset(), stmt.end().source_offset())
            && let Some(slice) = src.get(pos as usize..end as usize)
            && !slice.contains("class")
        {
            continue;
        }
        collect_classes_recursive(stmt, &mut out);
    }
    out
}

fn collect_classes_recursive(node: P<Node>, out: &mut Vec<ClassDeclaration>) {
    if matches!(
        node.kind(),
        tsrs_ast::Kind::ImportDeclaration
            | tsrs_ast::Kind::InterfaceDeclaration
            | tsrs_ast::Kind::TypeAliasDeclaration
            | tsrs_ast::Kind::EnumDeclaration
            | tsrs_ast::Kind::TypeReference
            | tsrs_ast::Kind::Decorator
            | tsrs_ast::Kind::PropertyDeclaration
    ) {
        return;
    }
    if let Some(cls) = ClassDeclaration::try_from_node(node) {
        out.push(cls);
    }
    node.for_each_child(&mut |child| {
        collect_classes_recursive(child, out);
        false
    });
}

fn program_supports_signal_brand(program: &Program) -> bool {
    static CACHE: std::sync::LazyLock<std::sync::Mutex<FxHashMap<usize, bool>>> =
        std::sync::LazyLock::new(|| std::sync::Mutex::new(FxHashMap::default()));
    let key = std::ptr::from_ref(program) as usize;
    if let Some(&cached) = CACHE.lock().unwrap().get(&key) {
        return cached;
    }
    let val = program.get_source_files().iter().copied().any(|sf| {
        let name = sf.file_name();
        (name.contains("@angular/core") || name.contains("packages/core"))
            && sf.text().contains("ɵINPUT_SIGNAL_BRAND_WRITE_TYPE")
    });
    let mut guard = CACHE.lock().unwrap();
    if guard.len() > 32 {
        guard.clear();
    }
    guard.insert(key, val);
    val
}

fn build_missing_nolib_ambient_dts(program: &Program) -> Option<String> {
    let mut has_pick = false;
    let mut has_document = false;
    let mut has_symbol = false;
    let mut has_iterable_iterator = false;
    let mut has_array_symbol_iterator = false;
    let mut has_html_element = false;
    let mut has_tag_name_map = false;
    let mut has_event = false;

    for &sf in program.get_source_files() {
        let text = sf.text();
        if text.contains("type Pick<") || text.contains("interface Pick<") {
            has_pick = true;
        }
        if text.contains("var document") || text.contains("const document") {
            has_document = true;
        }
        if text.contains("var Symbol")
            || text.contains("const Symbol")
            || text.contains("interface SymbolConstructor")
        {
            has_symbol = true;
        }
        if text.contains("IterableIterator") {
            has_iterable_iterator = true;
        }
        if text.contains("[Symbol.iterator]") {
            has_array_symbol_iterator = true;
        }
        if text.contains("interface HTMLElement") || text.contains("class HTMLElement") {
            has_html_element = true;
        }
        if text.contains("HTMLElementTagNameMap") {
            has_tag_name_map = true;
        }
        if text.contains("interface Event") || text.contains("class Event") {
            has_event = true;
        }
    }

    let mut dts = String::new();
    if !has_pick {
        dts.push_str("type Pick<T, K extends keyof T> = { [P in K]: T[P]; };\n");
    }
    if !has_symbol {
        dts.push_str(
            "interface Symbol {}\n\
             interface SymbolConstructor { readonly iterator: unique symbol; }\n\
             declare var Symbol: SymbolConstructor;\n",
        );
    }
    if !has_iterable_iterator {
        dts.push_str(
            "interface IteratorYieldResult<TYield> { done?: false; value: TYield; }\n\
             interface IteratorReturnResult<TReturn> { done: true; value: TReturn; }\n\
             type IteratorResult<T, TReturn = any> = IteratorYieldResult<T> | IteratorReturnResult<TReturn>;\n\
             interface Iterator<T, TReturn = any, TNext = undefined> { next(...args: [] | [TNext]): IteratorResult<T, TReturn>; }\n\
             interface Iterable<T> { [Symbol.iterator](): Iterator<T>; }\n\
             interface IterableIterator<T> extends Iterator<T> { [Symbol.iterator](): IterableIterator<T>; }\n",
        );
    }
    if !has_array_symbol_iterator {
        dts.push_str(
            "interface Array<T> { [Symbol.iterator](): IterableIterator<T>; }\n\
             interface ReadonlyArray<T> { [Symbol.iterator](): IterableIterator<T>; }\n",
        );
    }
    if !has_event {
        dts.push_str("interface Event { target: any; }\n");
    }
    if !has_html_element {
        dts.push_str(
            "interface HTMLElement { addEventListener(name: string, cb: (e: Event) => any): any; }\n\
             interface HTMLInputElement extends HTMLElement { value: string; checked: boolean; }\n\
             interface HTMLButtonElement extends HTMLElement { disabled: boolean; }\n\
             interface HTMLDivElement extends HTMLElement {}\n\
             interface HTMLSpanElement extends HTMLElement {}\n",
        );
    }
    if !has_tag_name_map {
        dts.push_str(
            "interface HTMLElementTagNameMap {\n\
               div: HTMLDivElement;\n\
               span: HTMLSpanElement;\n\
               input: HTMLInputElement;\n\
               button: HTMLButtonElement;\n\
             }\n",
        );
    }
    if !has_document {
        dts.push_str(
            "declare var document: {\n\
               createElement<K extends keyof HTMLElementTagNameMap>(tag: K): HTMLElementTagNameMap[K];\n\
               createElement(tag: string): HTMLElement;\n\
             };\n",
        );
    }

    (!dts.is_empty()).then_some(dts)
}

fn apply_tsconfig_type_checking_overrides(program: &Program, config: &mut TypeCheckingConfig) {
    let config_path = &program.options().config_file_path;
    if config_path.is_empty() || !crate::file_system::is_file_system_configured() {
        return;
    }

    let fs = crate::file_system::get_file_system();
    let abs_config = fs.resolve(&[config_path.as_str()]);
    let mut visited = rustc_hash::FxHashSet::default();
    let Some(ng_opts) = read_merged_ng_options_from_tsconfig(&abs_config, &*fs, &mut visited)
    else {
        return;
    };

    let strict_templates = ng_opts
        .get("strictTemplates")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(config.check_template_bodies);

    // Mirror `NgCompiler.getTypeCheckingConfig()` in `@angular/compiler-cli/src/ngtsc/core/src/compiler.ts`:
    // 1. `allowDomEventAssertion` is `true` for modern `@angular/core` (`>= 20.2.0` or unversioned
    //    when `@angular/core` actually declares `ɵassertType`).
    let allow_dom_event_assertion = if let Some(explicit_ver) = ng_opts
        .get("_angularCoreVersion")
        .and_then(serde_json::Value::as_str)
    {
        core_version_at_least(explicit_ver, (20, 2, 0))
    } else {
        let config_dir = AbsoluteFsPath::new_unchecked(fs.dirname_str(abs_config.as_str()));
        let version_ok = crate::perform_compile::detect_angular_core_version(&config_dir, &*fs)
            .is_none_or(|v| core_version_at_least(&v, (20, 2, 0)));
        version_ok && program_angular_core_declares_assert_type(program)
    };
    config.allow_dom_event_assertion = allow_dom_event_assertion;

    // 2. `checkUnknownElements` and `checkTypeOfNgTemplateBindings` default to `false` in 3p Angular
    //    unless explicitly overridden via `strictUnknownElements` / `strictNgTemplateTypes`.
    config.check_unknown_elements = ng_opts
        .get("strictUnknownElements")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    config.check_type_of_ng_template_bindings = ng_opts
        .get("strictNgTemplateTypes")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    config.check_unclaimed_event_names = ng_opts
        .get("strictUnclaimedEventNames")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);

    // 3. `strictTemplates: false` disables `checkTemplateBodies`, `checkControlFlowBodies`,
    //    `checkTypeOfNonDomReferences`, and `checkTypeOfPipes` regardless of legacy `fullTemplateTypeCheck`.
    config.check_template_bodies = strict_templates;
    config.check_control_flow_bodies = strict_templates;
    config.always_check_schema_in_template_bodies = strict_templates
        || ng_opts
            .get("annotateForClosureCompiler")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
    config.check_type_of_non_dom_references = strict_templates;
    config.check_type_of_pipes = strict_templates;

    // 4. `strictInputTypes` controls both `checkTypeOfInputBindings` and `applyTemplateContextGuards`.
    if let Some(strict_inputs) = ng_opts
        .get("strictInputTypes")
        .and_then(serde_json::Value::as_bool)
    {
        config.check_type_of_input_bindings = strict_inputs;
        config.apply_template_context_guards = strict_inputs;
    } else {
        config.apply_template_context_guards = strict_templates;
    }

    // 5. `strictNullInputTypes` overrides `strictNullInputBindings` directly (`strictTemplates` default).
    config.strict_null_input_bindings = ng_opts
        .get("strictNullInputTypes")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(strict_templates);

    // 6. `_enableTemplateTypeChecker` forces non-skipping of optional TCB ops (e.g. directive type ops).
    if let Some(enable_ttc) = ng_opts
        .get("_enableTemplateTypeChecker")
        .and_then(serde_json::Value::as_bool)
    {
        config.enable_template_type_checker = enable_ttc;
    }
}

fn read_merged_ng_options_from_tsconfig(
    config_file: &AbsoluteFsPath,
    fs: &dyn crate::file_system::FileSystem,
    visited: &mut rustc_hash::FxHashSet<AbsoluteFsPath>,
) -> Option<serde_json::Map<String, serde_json::Value>> {
    if !visited.insert(config_file.clone()) {
        return None;
    }
    let raw_text = fs.read_file(config_file).ok()?;
    let json_val = crate::perform_compile::parse_jsonc(&raw_text).ok()?;

    let mut merged = serde_json::Map::new();
    let config_dir = fs.dirname_str(config_file.as_str());
    let extends_list: Vec<&str> = match json_val.get("extends") {
        Some(serde_json::Value::String(s)) => vec![s.as_str()],
        Some(serde_json::Value::Array(arr)) => {
            arr.iter().filter_map(serde_json::Value::as_str).collect()
        }
        _ => Vec::new(),
    };

    for ext in extends_list {
        for cand in [ext.to_owned(), format!("{ext}.json")] {
            let resolved = fs.resolve(&[&config_dir, &cand]);
            if fs.exists(&resolved)
                && let Some(inherited) =
                    read_merged_ng_options_from_tsconfig(&resolved, fs, visited)
            {
                for (k, v) in inherited {
                    merged.insert(k, v);
                }
                break;
            }
        }
    }

    if let Some(own) = json_val
        .get("angularCompilerOptions")
        .and_then(serde_json::Value::as_object)
    {
        for (k, v) in own {
            merged.insert(k.clone(), v.clone());
        }
    }

    visited.remove(config_file);
    Some(merged)
}

fn program_angular_core_declares_assert_type(program: &Program) -> bool {
    let mut saw_core_dts = false;
    for &sf in program.get_source_files() {
        if !sf.is_declaration_file() {
            continue;
        }
        let name = sf.file_name();
        if name.contains("/@angular/core/") || name.contains("\\@angular\\core\\") {
            saw_core_dts = true;
            if sf.text().contains("ɵassertType") {
                return true;
            }
        }
    }
    !saw_core_dts
}

fn core_version_at_least(version: &str, min: (u32, u32, u32)) -> bool {
    if version.starts_with("0.0.0") {
        return true;
    }
    let core = version.split('-').next().unwrap_or(version);
    let mut parts = core.split('.');
    let major = parts.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
    let minor = parts.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
    let patch = parts.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
    (major, minor, patch) >= min
}

// ============================================================================
// Worker-Local Read-Only `TemplateTypeChecker` View for Parallel Diagnostics
// ============================================================================

thread_local! {
    static GROUP_SIGNAL_BRAND_CACHE: std::cell::RefCell<(usize, FxHashMap<P<TsType>, bool>)> =
        std::cell::RefCell::new((0, FxHashMap::default()));
}

struct WorkerReadOnlyTypeChecker<'a> {
    state: &'a IndexMap<AbsoluteFsPath, FileTypeCheckingData>,
    tc_program: &'static Program,
    inlining_mode: InliningMode,
    config: &'a TypeCheckingConfig,
    par_scope_reader: &'a (dyn ComponentScopeReader + Sync),
    par_tc_scope_reg: &'a (dyn crate::scope::TypeCheckScopeLookup + Sync),
    symbol_builder_cache: FxHashMap<NodeId, SymbolBuilder>,
    type_at_node_cache: FxHashMap<P<Node>, P<TsType>>,
    signal_brand_cache: FxHashMap<P<TsType>, bool>,
    borrowed_checker: Option<*mut tsrs_checker::Checker>,
    last_component_data: std::cell::Cell<Option<(NodeId, Option<&'a TypeCheckData>)>>,
}

impl<'a> WorkerReadOnlyTypeChecker<'a> {
    #[inline]
    fn with_worker_checker<R>(
        &self,
        sf_hint: Option<P<SourceFile>>,
        f: impl FnOnce(&mut tsrs_checker::Checker) -> R,
    ) -> R {
        if let Some(ptr) = self.borrowed_checker {
            return f(unsafe { &mut *ptr });
        }
        let ctx = TsCompilerContext::default();
        let mut checker = if let Some(prog_sf) =
            sf_hint.and_then(|sf| self.tc_program.get_source_file_by_path(sf.path()))
        {
            self.tc_program.get_type_checker_for_file(&ctx, prog_sf)
        } else {
            self.tc_program.get_type_checker(&ctx)
        };
        f(&mut checker)
    }

    #[inline]
    fn get_component_data(&self, component: &ClassDeclaration) -> Option<&'a TypeCheckData> {
        if let Some((last_id, cached)) = self.last_component_data.get()
            && last_id == component.id
        {
            return cached;
        }

        let sf_path = get_source_file_of_node(component.node).map_or_else(
            || {
                AbsoluteFsPath::try_new(&component.source_file_path)
                    .unwrap_or_else(|_| AbsoluteFsPath::new_unchecked(&component.source_file_path))
            },
            |sf| source_file_to_abs_path(&sf),
        );
        let found = self.state.get(&sf_path).and_then(|file_record| {
            let id = file_record.source_manager.get_type_check_id(component);
            if file_record.shim_data.len() == 1 {
                file_record
                    .shim_data
                    .values()
                    .next()
                    .and_then(|shim_rec| shim_rec.data.get(&id))
            } else {
                let shim_path = TypeCheckShimGenerator::shim_for(&sf_path);
                file_record
                    .shim_data
                    .get(&shim_path)
                    .and_then(|shim_rec| shim_rec.data.get(&id))
            }
        });
        self.last_component_data.set(Some((component.id, found)));
        found
    }

    fn get_component_state(&self, component: &ClassDeclaration) -> LatestComponentState {
        let sf_path = get_source_file_of_node(component.node).map_or_else(
            || {
                AbsoluteFsPath::try_new(&component.source_file_path)
                    .unwrap_or_else(|_| AbsoluteFsPath::new_unchecked(&component.source_file_path))
            },
            |sf| source_file_to_abs_path(&sf),
        );
        let shim_path = TypeCheckShimGenerator::shim_for(&sf_path);

        let Some(file_record) = self.state.get(&sf_path) else {
            return LatestComponentState {
                data: None,
                tcb: None,
                tcb_path: shim_path,
                tcb_is_shim: true,
            };
        };
        let Some(shim_record) = file_record.shim_data.get(&shim_path) else {
            return LatestComponentState {
                data: None,
                tcb: None,
                tcb_path: shim_path,
                tcb_is_shim: true,
            };
        };

        let id = file_record.source_manager.get_type_check_id(component);
        let data = shim_record.data.get(&id).cloned();

        let mut tcb = self
            .tc_program
            .get_source_file(shim_path.as_str())
            .and_then(|shim_sf| find_type_check_block(shim_sf, &id, false));
        let mut tcb_path = shim_path.clone();

        if tcb.is_none()
            && let Some(inline_sf) = self.tc_program.get_source_file(sf_path.as_str())
            && let Some(inline_tcb) = find_type_check_block(inline_sf, &id, false)
        {
            tcb = Some(inline_tcb);
            tcb_path = sf_path;
        }

        let tcb_is_shim = tcb_path == shim_path;
        LatestComponentState {
            data,
            tcb,
            tcb_path,
            tcb_is_shim,
        }
    }

    fn filter_shim_diagnostics(
        &self,
        shim_sf: P<SourceFile>,
        semantic_diagnostics: Vec<P<tsrs_ast::Diagnostic>>,
    ) -> Vec<P<tsrs_ast::Diagnostic>> {
        if self.inlining_mode != InliningMode::CopySourceToTcb {
            return semantic_diagnostics;
        }
        let ranges = collect_generated_tcb_ranges(shim_sf);
        semantic_diagnostics
            .into_iter()
            .filter(|&diag| match diag.pos() {
                None => true,
                Some(start) => ranges.iter().any(|r| start >= r.pos && start < r.end),
            })
            .collect()
    }

    fn get_file_and_shim_records_for_path(
        &self,
        shim_path: &AbsoluteFsPath,
    ) -> Option<(&FileTypeCheckingData, &ShimTypeCheckingData)> {
        if let Some(stem) = shim_path.as_str().strip_suffix(".ngtypecheck.ts") {
            let ts_candidate = AbsoluteFsPath::new_unchecked(format!("{stem}.ts"));
            if let Some(file_record) = self.state.get(&ts_candidate)
                && let Some(shim_record) = file_record.shim_data.get(shim_path)
            {
                return Some((file_record, shim_record));
            }
        }
        for file_record in self.state.values() {
            if let Some(shim_record) = file_record.shim_data.get(shim_path) {
                return Some((file_record, shim_record));
            }
        }
        None
    }

    fn resolve_node_at_tcb_location(&self, location: &TcbLocation) -> Option<P<Node>> {
        if let Some(resolved) = location.resolved_node {
            return Some(resolved);
        }
        let sf = self
            .tc_program
            .get_source_file(location.tcb_path.as_str())?;
        let mut node = get_token_at_position(sf, location.position_in_file);
        let mut best_match = node;

        if let Some(end_in_file) = location.end_in_file {
            while let Some(n_end) = node.end().source_offset() {
                if n_end > end_in_file {
                    break;
                }
                if let Some(n_start) = node_start(node, Some(sf))
                    && n_start >= location.position_in_file
                {
                    best_match = node;
                    if n_start == location.position_in_file && n_end == end_in_file {
                        break;
                    }
                }
                let Some(parent) = node.parent() else {
                    break;
                };
                node = parent;
            }
        }
        Some(best_match)
    }

    fn get_ts_symbol_of_reference(&self, sym_ref: &SymbolReference) -> Option<P<TsSymbol>> {
        let sf = self.tc_program.get_source_file(&sym_ref.file_path)?;
        let class_decl = find_class_decl_containing(sf.as_node(), sym_ref.position)?;
        let name_node = class_decl.name().unwrap_or(class_decl);
        self.with_worker_checker(Some(sf), |checker| {
            checker.get_symbol_at_location_exported(name_node)
        })
    }

    fn ensure_symbol_builder(&mut self, component: &ClassDeclaration) -> Option<&SymbolBuilder> {
        if !self.symbol_builder_cache.contains_key(&component.id) {
            let state = self.get_component_state(component);
            let tcb = state.tcb?;
            let data = state.data?;

            let mut module_map = FxHashMap::default();
            for dir in data.bound_target.get_used_directives() {
                if !dir.is_standalone {
                    let ng_mod = self
                        .par_scope_reader
                        .get_scope_for_component(&dir.r#ref.node)
                        .and_then(|s| match s {
                            ComponentScope::NgModule(m) => Some(m.ng_module.clone()),
                            ComponentScope::Standalone(_) => None,
                        });
                    module_map.insert(dir.r#ref.node.id, ng_mod);
                }
            }

            let adapter = BoundTargetSymbolAdapter {
                delegate: Arc::clone(&data.bound_target),
                module_map,
            };
            let builder = SymbolBuilder::new(
                state.tcb_path,
                state.tcb_is_shim,
                tcb,
                Box::new(adapter),
                self.config.clone(),
            );
            self.symbol_builder_cache.insert(component.id, builder);
        }
        self.symbol_builder_cache.get(&component.id)
    }

    fn collect_file_diagnostics(
        &mut self,
        sf: P<SourceFile>,
        precomputed_shims: &FxHashMap<AbsoluteFsPath, Vec<P<tsrs_ast::Diagnostic>>>,
    ) -> Vec<TemplateDiagnostic> {
        let sf_path = source_file_to_abs_path(&sf);
        let mut diagnostics = if let Some(file_record) = self.state.get(&sf_path) {
            let ctx = TsCompilerContext::default();
            let mut out: Vec<TemplateDiagnostic> = Vec::new();

            if file_record.has_inlines
                && let Some(inline_sf) = self.tc_program.get_source_file(sf_path.as_str())
            {
                let ts_diags = self.with_worker_checker(Some(inline_sf), |checker| {
                    let raw = self
                        .tc_program
                        .get_semantic_diagnostics_with_checker(&ctx, checker, inline_sf);
                    tsrs_compiler::sort_and_deduplicate_diagnostics(&raw)
                });
                for diag in ts_diags {
                    if let Some(converted) =
                        convert_diagnostic(diag, file_record.source_manager.as_ref())
                    {
                        out.push(converted);
                    }
                }
            }

            for (shim_path, shim_record) in &file_record.shim_data {
                if let Some(pre) = precomputed_shims.get(shim_path) {
                    if !pre.is_empty()
                        && let Some(shim_sf) = self.tc_program.get_source_file(shim_path.as_str())
                    {
                        let filtered = self.filter_shim_diagnostics(shim_sf, pre.clone());
                        for diag in filtered {
                            if let Some(converted) =
                                convert_diagnostic(diag, file_record.source_manager.as_ref())
                            {
                                out.push(converted);
                            }
                        }
                    }
                } else if let Some(shim_sf) = self.tc_program.get_source_file(shim_path.as_str()) {
                    let semantic_diags = self.with_worker_checker(Some(shim_sf), |checker| {
                        let raw = self
                            .tc_program
                            .get_semantic_diagnostics_with_checker(&ctx, checker, shim_sf);
                        tsrs_compiler::sort_and_deduplicate_diagnostics(&raw)
                    });
                    if !semantic_diags.is_empty() {
                        let filtered = self.filter_shim_diagnostics(shim_sf, semantic_diags);
                        for diag in filtered {
                            if let Some(converted) =
                                convert_diagnostic(diag, file_record.source_manager.as_ref())
                            {
                                out.push(converted);
                            }
                        }
                    }
                }
                out.extend(shim_record.genesis_diagnostics.iter().cloned());
                for template_data in shim_record.data.values() {
                    out.extend(template_data.template_parsing_diagnostics.iter().cloned());
                }
            }
            out
        } else {
            Vec::new()
        };

        let classes_in_sf = collect_classes_in_source_file(sf);
        for cls in classes_in_sf {
            if let Some(tpl) = self.get_template(&cls, OptimizeFor::WholeProgram) {
                let sem_diags =
                    TemplateSemanticsCheckerImpl::check_template_nodes(self, &cls, &tpl);
                diagnostics.extend(sem_diags);
            }
        }
        diagnostics
    }

    fn collect_file_diagnostics_with_borrowed_checker(
        &mut self,
        sf: P<SourceFile>,
        checker: &mut tsrs_checker::Checker,
    ) -> Vec<TemplateDiagnostic> {
        let sf_path = source_file_to_abs_path(&sf);
        let mut diagnostics = if let Some(file_record) = self.state.get(&sf_path) {
            let ctx = TsCompilerContext::default();
            let mut out: Vec<TemplateDiagnostic> = Vec::new();

            if file_record.has_inlines
                && let Some(inline_sf) = self.tc_program.get_source_file(sf_path.as_str())
            {
                let raw = self
                    .tc_program
                    .get_semantic_diagnostics_with_checker(&ctx, checker, inline_sf);
                if !raw.is_empty() {
                    for diag in tsrs_compiler::sort_and_deduplicate_diagnostics(&raw) {
                        if let Some(converted) =
                            convert_diagnostic(diag, file_record.source_manager.as_ref())
                        {
                            out.push(converted);
                        }
                    }
                }
            }

            for (shim_path, shim_record) in &file_record.shim_data {
                if let Some(shim_sf) = self.tc_program.get_source_file(shim_path.as_str()) {
                    let raw = self
                        .tc_program
                        .get_semantic_diagnostics_with_checker(&ctx, checker, shim_sf);
                    if !raw.is_empty() {
                        let sorted = tsrs_compiler::sort_and_deduplicate_diagnostics(&raw);
                        let filtered = self.filter_shim_diagnostics(shim_sf, sorted);
                        for diag in filtered {
                            if let Some(converted) =
                                convert_diagnostic(diag, file_record.source_manager.as_ref())
                            {
                                out.push(converted);
                            }
                        }
                    }
                }
                out.extend(shim_record.genesis_diagnostics.iter().cloned());
                for template_data in shim_record.data.values() {
                    out.extend(template_data.template_parsing_diagnostics.iter().cloned());
                }
            }
            out
        } else {
            Vec::new()
        };

        let classes_in_sf = collect_classes_in_source_file(sf);
        for cls in classes_in_sf {
            if let Some(tpl) = self.get_template(&cls, OptimizeFor::WholeProgram) {
                let sem_diags =
                    TemplateSemanticsCheckerImpl::check_template_nodes(self, &cls, &tpl);
                diagnostics.extend(sem_diags);
            }
        }
        diagnostics
    }
}

impl TemplateTypeChecker for WorkerReadOnlyTypeChecker<'_> {
    fn get_template(
        &mut self,
        component: &ClassDeclaration,
        _optimize_for: OptimizeFor,
    ) -> Option<Arc<[r3_ast::Node]>> {
        self.get_component_data(component)
            .and_then(|d| d.template.as_ref().map(Arc::clone))
    }

    fn get_host_element(
        &mut self,
        directive: &ClassDeclaration,
        _optimize_for: OptimizeFor,
    ) -> Option<HostElement> {
        self.get_component_data(directive)
            .and_then(|d| d.host_element.clone())
    }

    fn get_diagnostics_for_file(
        &mut self,
        sf: P<SourceFile>,
        _optimize_for: OptimizeFor,
    ) -> Vec<TemplateDiagnostic> {
        let empty = FxHashMap::default();
        self.collect_file_diagnostics(sf, &empty)
    }

    fn get_diagnostics_for_component(
        &mut self,
        _component: &ClassDeclaration,
    ) -> Vec<TemplateDiagnostic> {
        Vec::new()
    }

    fn get_source_mapping_at_tcb_location(
        &self,
        tcb_location: &TcbLocation,
    ) -> Option<FullTemplateMapping> {
        let file_record = if !tcb_location.is_shim_file {
            self.state.get(&tcb_location.tcb_path)?
        } else {
            self.get_file_and_shim_records_for_path(&tcb_location.tcb_path)?
                .0
        };
        let shim_sf = self
            .tc_program
            .get_source_file(tcb_location.tcb_path.as_str())?;
        get_source_mapping(
            shim_sf,
            tcb_location.position_in_file,
            file_record.source_manager.as_ref(),
            false,
        )
    }

    fn generate_all_type_check_blocks(&mut self) {}

    fn is_tracked_type_check_file(&self, file_path: &AbsoluteFsPath) -> bool {
        self.get_file_and_shim_records_for_path(file_path).is_some()
    }

    fn get_type_check_block(&mut self, component: &ClassDeclaration) -> Option<P<Node>> {
        self.get_component_state(component).tcb
    }

    fn get_symbol_of_node(
        &mut self,
        node: SymbolNode,
        component: &ClassDeclaration,
    ) -> Option<Symbol> {
        self.ensure_symbol_builder(component)?.get_symbol(node)
    }

    fn get_type_of_symbol(&mut self, symbol: &Symbol) -> Option<P<TsType>> {
        let location = symbol.type_tcb_location()?;
        self.get_type_at_tcb_location(location)
    }

    fn get_type_at_tcb_location(&mut self, location: &TcbLocation) -> Option<P<TsType>> {
        let node = self.resolve_node_at_tcb_location(location)?;
        if let Some(&cached) = self.type_at_node_cache.get(&node) {
            return Some(cached);
        }
        let sf_opt = if self.borrowed_checker.is_some() {
            None
        } else {
            get_source_file_of_node(node)
        };
        let ty = self.with_worker_checker(sf_opt, |checker| checker.get_type_at_location(node));
        self.type_at_node_cache.insert(node, ty);
        Some(ty)
    }

    fn has_callable_signal_brand(&mut self, ts_type: P<TsType>, location: &TcbLocation) -> bool {
        let non_callable = tsrs_checker::TypeFlags::Intrinsic
            | tsrs_checker::TypeFlags::PossiblyFalsy
            | tsrs_checker::TypeFlags::Enum
            | tsrs_checker::TypeFlags::UniqueESSymbol
            | tsrs_checker::TypeFlags::StringLike;
        if !ts_type
            .flags()
            .intersects(tsrs_checker::TypeFlags::Union | tsrs_checker::TypeFlags::Intersection)
            && ts_type.flags().intersects(non_callable)
        {
            return false;
        }
        if let Some(&cached) = self.signal_brand_cache.get(&ts_type) {
            return cached;
        }
        let sf_opt = if self.borrowed_checker.is_some() {
            None
        } else {
            self.tc_program.get_source_file(location.tcb_path.as_str())
        };
        let res = self.with_worker_checker(sf_opt, |checker| {
            let call_sigs =
                checker.get_signatures_of_type_exported(ts_type, tsrs_checker::SignatureKind::Call);
            if !call_sigs.is_empty() {
                let props = checker.get_properties_of_type(ts_type);
                return props.iter().copied().any(|prop| {
                    let name = prop.name();
                    name == "SIGNAL"
                        || name == "ɵSIGNAL"
                        || name == "ɵINPUT_SIGNAL_BRAND_WRITE_TYPE"
                        || name.contains("__@SIGNAL")
                        || name.contains("ɵINPUT_SIGNAL_BRAND")
                });
            }
            false
        });
        self.signal_brand_cache.insert(ts_type, res);
        res
    }

    fn is_non_nullable_type(&mut self, ts_type: P<TsType>, location: &TcbLocation) -> bool {
        let sf_opt = if self.borrowed_checker.is_some() {
            None
        } else {
            self.tc_program.get_source_file(location.tcb_path.as_str())
        };
        self.with_worker_checker(sf_opt, |checker| {
            checker.get_non_nullable_type(ts_type) == ts_type
        })
    }

    fn get_ts_symbol_of_symbol(&mut self, symbol: &Symbol) -> Option<P<TsSymbol>> {
        let location = symbol.primary_tcb_location()?;
        let node = self.resolve_node_at_tcb_location(location)?;

        if let Symbol::Directive(dir_sym) = symbol
            && let Some(ts_sym) = self.get_ts_symbol_of_reference(&dir_sym.r#ref)
        {
            return Some(ts_sym);
        }

        if let Symbol::Reference(ref_sym) = symbol {
            if let super::api::ReferenceSymbolTarget::Directive(dir_ref) = &ref_sym.target
                && let Some(ts_sym) = self.get_ts_symbol_of_reference(dir_ref)
            {
                return Some(ts_sym);
            }
            if is_call_expression(node) {
                return None;
            }
        }

        let sf_opt = if self.borrowed_checker.is_some() {
            None
        } else {
            get_source_file_of_node(node)
        };
        self.with_worker_checker(sf_opt, |checker| {
            resolve_ts_symbol_at_node_with_checker(checker, node, false)
        })
    }

    fn get_ts_symbol_of_binding(
        &mut self,
        binding: &super::api::BindingSymbol,
    ) -> Option<P<TsSymbol>> {
        let node = self.resolve_node_at_tcb_location(&binding.tcb_location)?;
        let sf_opt = if self.borrowed_checker.is_some() {
            None
        } else {
            get_source_file_of_node(node)
        };
        self.with_worker_checker(sf_opt, |checker| {
            resolve_ts_symbol_at_node_with_checker(checker, node, false)
        })
    }

    fn get_ts_symbol_of_class_symbol(
        &mut self,
        class_symbol: &super::api::ClassSymbol,
    ) -> Option<P<TsSymbol>> {
        let node = self.resolve_node_at_tcb_location(&class_symbol.tcb_location)?;
        let sf_opt = if self.borrowed_checker.is_some() {
            None
        } else {
            get_source_file_of_node(node)
        };
        let is_pipe = class_symbol.is_pipe_class_symbol;
        self.with_worker_checker(sf_opt, |checker| {
            resolve_ts_symbol_at_node_with_checker(checker, node, is_pipe)
        })
    }

    fn get_global_completions(
        &mut self,
        _context: Option<&Template>,
        _component: &ClassDeclaration,
        _node: Option<SymbolNode>,
    ) -> Option<GlobalCompletion> {
        None
    }

    fn get_global_ts_context(&mut self, _component: &ClassDeclaration) -> Option<TcbLocation> {
        None
    }

    fn get_expression_completion_location(
        &mut self,
        _expr: ExpressionCompletionTarget,
        _component: &ClassDeclaration,
    ) -> Option<TcbLocation> {
        None
    }

    fn get_expression_completions(
        &mut self,
        _expr: ExpressionCompletionTarget,
        _component: &ClassDeclaration,
    ) -> Option<Vec<ExpressionCompletion>> {
        None
    }

    fn get_literal_completion_location(
        &mut self,
        _node: LiteralCompletionTarget,
        _component: &ClassDeclaration,
    ) -> Option<TcbLocation> {
        None
    }

    fn get_potential_template_directives(
        &mut self,
        _component: &ClassDeclaration,
        _options: GetPotentialAngularMetaOptions,
    ) -> Vec<PotentialDirective> {
        Vec::new()
    }

    fn get_potential_pipes(&mut self, _component: &ClassDeclaration) -> Vec<PotentialPipe> {
        Vec::new()
    }

    fn get_potential_element_tags(
        &mut self,
        _component: &ClassDeclaration,
        _options: GetPotentialAngularMetaOptions,
    ) -> IndexMap<String, Option<PotentialDirective>> {
        IndexMap::new()
    }

    fn get_elements_in_file_scope(
        &mut self,
        _component: &ClassDeclaration,
    ) -> IndexMap<String, Option<PotentialDirective>> {
        IndexMap::new()
    }

    fn get_potential_imports_for(
        &mut self,
        _to_import: &Reference<ClassDeclaration>,
        _in_context: P<Node>,
        _import_mode: PotentialImportMode,
        _resolver: Option<&dyn PotentialDirectiveModuleSpecifierResolver>,
    ) -> Vec<PotentialImport> {
        Vec::new()
    }

    fn get_primary_angular_decorator(&mut self, _target: &ClassDeclaration) -> Option<P<Node>> {
        None
    }

    fn get_owning_ng_module(&self, component: &ClassDeclaration) -> Option<ClassDeclaration> {
        let ref_ = Reference::new(component.clone());
        if self
            .par_tc_scope_reg
            .get_type_check_directive_metadata(&ref_)
            .is_some_and(|m| m.is_standalone)
        {
            return None;
        }
        match self.par_scope_reader.get_scope_for_component(component)? {
            ComponentScope::NgModule(m) => Some(m.ng_module.clone()),
            ComponentScope::Standalone(_) => None,
        }
    }

    fn get_potential_dom_bindings(&self, tag_name: &str) -> Vec<PotentialDomBinding> {
        DOM_REGISTRY
            .all_known_attributes_of_element(tag_name)
            .into_iter()
            .map(|attr| PotentialDomBinding {
                attribute: attr.to_owned(),
                property: DOM_REGISTRY.get_mapped_prop_name(attr).to_owned(),
            })
            .collect()
    }

    fn get_potential_dom_events(&self, tag_name: &str) -> Vec<String> {
        DOM_REGISTRY
            .all_known_events_of_element(tag_name)
            .into_iter()
            .map(str::to_owned)
            .collect()
    }

    fn get_directive_metadata(
        &self,
        dir: &ClassDeclaration,
    ) -> Option<TypeCheckableDirectiveMeta> {
        self.par_tc_scope_reg
            .get_type_check_directive_metadata(&Reference::new(dir.clone()))
    }

    fn get_ng_module_metadata(&self, _module: &ClassDeclaration) -> Option<NgModuleMeta> {
        None
    }

    fn get_pipe_metadata(&self, _pipe: &ClassDeclaration) -> Option<PipeMeta> {
        None
    }

    fn get_directives_of_node(
        &mut self,
        component: &ClassDeclaration,
        node: &DirectiveOwner,
    ) -> Option<Vec<TypeCheckableDirectiveMeta>> {
        self.get_component_data(component)?
            .bound_target
            .get_directives_of_node(node)
            .map(<[TypeCheckableDirectiveMeta]>::to_vec)
    }

    fn get_foreign_component(
        &mut self,
        component: &ClassDeclaration,
        element: &Element,
    ) -> Option<T2ForeignComponentMeta> {
        self.get_component_data(component)?
            .bound_target
            .get_foreign_component(element)
            .cloned()
    }

    fn get_used_directives(
        &mut self,
        component: &ClassDeclaration,
    ) -> Option<Vec<TypeCheckableDirectiveMeta>> {
        Some(
            self.get_component_data(component)?
                .bound_target
                .get_used_directives(),
        )
    }

    fn get_used_pipes(&mut self, component: &ClassDeclaration) -> Option<Vec<String>> {
        Some(
            self.get_component_data(component)?
                .bound_target
                .get_used_pipes(),
        )
    }

    fn invalidate_class(&mut self, _clazz: &ClassDeclaration) {}

    fn get_expression_target(
        &mut self,
        expression: &AST,
        clazz: &ClassDeclaration,
    ) -> Option<TemplateEntity> {
        self.get_component_data(clazz)?
            .bound_target
            .get_expression_target(expression)
            .cloned()
    }

    fn get_type_check_program(&self) -> &'static Program {
        self.tc_program
    }

    fn make_template_diagnostic(
        &self,
        clazz: &ClassDeclaration,
        source_span: TemplateSpan,
        category: NgDiagnosticCategory,
        error_code: ErrorCode,
        message: NgDiagnosticMessageText,
        related_information: Option<Vec<TemplateRelatedMessage>>,
    ) -> Option<TemplateDiagnostic> {
        let sf = get_source_file_of_node(clazz.node)?;
        let sf_path = source_file_to_abs_path(&sf);
        let file_record = self.state.get(&sf_path)?;
        let id = file_record.source_manager.get_type_check_id(clazz);
        let mapping = file_record.source_manager.get_template_source_mapping(&id)?;
        let span = match source_span {
            TemplateSpan::Parse(p) => p,
            TemplateSpan::Absolute(abs) => file_record
                .source_manager
                .to_template_parse_source_span(&id, abs)?,
        };

        let mut diag = make_template_diagnostic(
            id,
            &mapping,
            &span,
            category,
            ng_error_code(error_code),
            message,
            related_information.as_deref(),
            None,
        );
        diag.error_code = Some(error_code);
        Some(diag)
    }
}

fn resolve_ts_symbol_at_node_with_checker(
    checker: &mut tsrs_checker::Checker,
    node: P<Node>,
    is_pipe_class_symbol: bool,
) -> Option<P<TsSymbol>> {
    if is_pipe_class_symbol {
        let t = checker.get_type_at_location(node);
        if let Some(sym) = t.symbol() {
            return Some(sym);
        }
    }

    let mut ts_symbol = if is_property_access_expression(node) {
        checker.get_symbol_at_location_exported(node.as_property_access_expression().name())
    } else if is_call_expression(node) {
        checker.get_symbol_at_location_exported(node.as_call_expression().expression)
    } else if is_element_access_expression(node) {
        let ea = node.as_element_access_expression();
        if is_string_literal(ea.argument_expression) {
            let obj_type = checker.get_type_at_location(ea.expression);
            checker.get_property_of_type_exported(obj_type, ea.argument_expression.text())
        } else {
            checker.get_symbol_at_location_exported(node)
        }
    } else {
        checker.get_symbol_at_location_exported(node)
    };

    if ts_symbol.is_some_and(|s| s.name().starts_with("_t"))
        || (ts_symbol.is_none() && is_identifier(node) && node.text().starts_with("_t"))
    {
        let t = checker.get_type_at_location(node);
        ts_symbol = t.alias().and_then(|a| a.symbol()).or_else(|| t.symbol());
    }

    ts_symbol.or_else(|| checker.get_type_at_location(node).symbol())
}
