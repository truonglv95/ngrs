//! `TraitCompiler` and `ClassRecord` — orchestrating decorator detection, analysis, symbol
//! registration, resolution, template type-checking hooks, and Ivy field compilation across all
//! classes in a TypeScript program.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/transform/src/compilation.ts`.

use std::any::Any;

use indexmap::{IndexMap, IndexSet};
use ngrs_compiler::ConstantPool;
use rustc_hash::FxHashMap;
use tsrs_ast::{Node, SourceFile};
use tsrs_core::P;
use tsrs_printer::EmitContext;

use crate::diagnostics::{
    ErrorCode, NgDiagnostic, NgDiagnosticCategory, make_diagnostic,
};
use crate::incremental::semantic_graph::{SemanticDepGraphUpdater, SemanticSymbolRef};
use crate::incremental::{AnalyzedRecordsProvider, IncrementalBuild, NOOP_INCREMENTAL_BUILD};
use crate::perf::{NOOP_PERF_RECORDER, PerfEvent, PerfRecorder};
use crate::reflection::{ClassDeclaration, DeclarationNode, Decorator, ReflectionHost};
use crate::util::typescript::{get_source_file, is_dts_path};

use super::api::{
    CompilationMode, CompileResult, DynDecoratorHandler, HandlerPrecedence,
    NoopSourceFileTypeIdentifier, PrecompiledComponentOutput, PreparedComponentPrecompile,
    SourceFileTypeIdentifier, TraitData,
};
use super::declaration::{DtsTransformRegistry, IvyDeclarationField};
use super::trait_::{TraitRecord, TraitState};

/// Records all matched Angular traits and class-level meta-diagnostics for a single
/// [`ClassDeclaration`].
///
/// Mirrors `ClassRecord` in `@angular/compiler-cli/src/ngtsc/transform/src/compilation.ts`.
#[derive(Debug, Clone)]
pub struct ClassRecord {
    /// Class declaration to which Angular traits apply.
    pub node: ClassDeclaration,
    /// All traits matched on this class.
    pub traits: Vec<TraitRecord>,
    /// Class-level diagnostics (such as multiple incompatible `Primary` decorators or custom
    /// decorators in local compilation mode).
    pub meta_diagnostics: Option<Vec<NgDiagnostic>>,
    /// Whether `traits` currently contains any `HandlerPrecedence::Weak` traits.
    pub has_weak_handlers: bool,
    /// Whether `traits` currently contains a `HandlerPrecedence::Primary` trait.
    pub has_primary_handler: bool,
}

/// Configuration options for constructing a [`TraitCompiler`].
pub struct TraitCompilerOptions<'a> {
    pub perf: &'a dyn PerfRecorder,
    pub incremental_build: &'a dyn IncrementalBuild<ClassRecord, ()>,
    pub compile_non_exported_classes: bool,
    pub compilation_mode: CompilationMode,
    pub dts_transforms: &'a DtsTransformRegistry,
    pub semantic_dep_graph_updater: Option<&'a mut SemanticDepGraphUpdater>,
    pub source_file_type_identifier: &'a dyn SourceFileTypeIdentifier,
    pub emit_declaration_only: bool,
    pub emit_intermediate_ts: bool,
}

impl<'a> TraitCompilerOptions<'a> {
    /// Creates baseline [`TraitCompilerOptions`] for `dts_transforms` with `CompilationMode::Full`
    /// and `compile_non_exported_classes = true`.
    pub fn new(dts_transforms: &'a DtsTransformRegistry) -> Self {
        static NOOP_SF_ID: NoopSourceFileTypeIdentifier = NoopSourceFileTypeIdentifier;
        Self {
            perf: &NOOP_PERF_RECORDER,
            incremental_build: &NOOP_INCREMENTAL_BUILD,
            compile_non_exported_classes: true,
            compilation_mode: CompilationMode::Full,
            dts_transforms,
            semantic_dep_graph_updater: None,
            source_file_type_identifier: &NOOP_SF_ID,
            emit_declaration_only: false,
            emit_intermediate_ts: false,
        }
    }

    #[must_use]
    pub fn with_compilation_mode(mut self, mode: CompilationMode) -> Self {
        self.compilation_mode = mode;
        self
    }

    #[must_use]
    pub fn with_compile_non_exported_classes(mut self, compile_non_exported: bool) -> Self {
        self.compile_non_exported_classes = compile_non_exported;
        self
    }

    #[must_use]
    pub fn with_perf(mut self, perf: &'a dyn PerfRecorder) -> Self {
        self.perf = perf;
        self
    }

    #[must_use]
    pub fn with_incremental_build(
        mut self,
        incremental_build: &'a dyn IncrementalBuild<ClassRecord, ()>,
    ) -> Self {
        self.incremental_build = incremental_build;
        self
    }

    #[must_use]
    pub fn with_semantic_dep_graph_updater(
        mut self,
        updater: &'a mut SemanticDepGraphUpdater,
    ) -> Self {
        self.semantic_dep_graph_updater = Some(updater);
        self
    }

    #[must_use]
    pub fn with_source_file_type_identifier(
        mut self,
        identifier: &'a dyn SourceFileTypeIdentifier,
    ) -> Self {
        self.source_file_type_identifier = identifier;
        self
    }

    #[must_use]
    pub fn with_emit_declaration_only(mut self, emit_declaration_only: bool) -> Self {
        self.emit_declaration_only = emit_declaration_only;
        self
    }

    #[must_use]
    pub fn with_emit_intermediate_ts(mut self, emit_intermediate_ts: bool) -> Self {
        self.emit_intermediate_ts = emit_intermediate_ts;
        self
    }
}

/// The heart of Angular Ivy compilation: scans classes in `SourceFile`s, matches
/// [`super::api::DecoratorHandler`]s, enforces `Primary`/`Shared`/`Weak` precedence rules, drives
/// traits through `analyze` -> `symbol` -> `register` -> `resolve` -> `compile`, populates
/// [`DtsTransformRegistry`], and collects all diagnostics and re-exports.
///
/// Mirrors `TraitCompiler` in `@angular/compiler-cli/src/ngtsc/transform/src/compilation.ts`.
pub struct TraitCompiler<'a> {
    handlers: Vec<Box<dyn DynDecoratorHandler + 'a>>,
    handlers_by_name: FxHashMap<String, usize>,
    reflector: &'a dyn ReflectionHost,
    perf: &'a dyn PerfRecorder,
    incremental_build: &'a dyn IncrementalBuild<ClassRecord, ()>,
    compile_non_exported_classes: bool,
    compilation_mode: CompilationMode,
    dts_transforms: &'a DtsTransformRegistry,
    semantic_dep_graph_updater: Option<&'a mut SemanticDepGraphUpdater>,
    source_file_type_identifier: &'a dyn SourceFileTypeIdentifier,
    emit_declaration_only: bool,
    #[allow(dead_code)]
    emit_intermediate_ts: bool,

    classes: IndexMap<ClassDeclaration, ClassRecord>,
    file_to_classes: IndexMap<P<SourceFile>, IndexSet<ClassDeclaration>>,
    files_without_traits: IndexSet<P<SourceFile>>,
    /// `file_name -> (alias_name -> (from_module, symbol_name))`.
    reexport_map: IndexMap<String, IndexMap<String, (String, String)>>,
    compile_diagnostics: Vec<NgDiagnostic>,
}

impl<'a> TraitCompiler<'a> {
    /// Creates a new [`TraitCompiler`] from heterogeneous boxed [`DynDecoratorHandler`]s and
    /// [`TraitCompilerOptions`].
    pub fn new(
        handlers: Vec<Box<dyn DynDecoratorHandler + 'a>>,
        reflector: &'a dyn ReflectionHost,
        options: TraitCompilerOptions<'a>,
    ) -> Self {
        let mut handlers_by_name = FxHashMap::default();
        for (idx, handler) in handlers.iter().enumerate() {
            handlers_by_name.insert(handler.name().to_owned(), idx);
        }
        Self {
            handlers,
            handlers_by_name,
            reflector,
            perf: options.perf,
            incremental_build: options.incremental_build,
            compile_non_exported_classes: options.compile_non_exported_classes,
            compilation_mode: options.compilation_mode,
            dts_transforms: options.dts_transforms,
            semantic_dep_graph_updater: options.semantic_dep_graph_updater,
            source_file_type_identifier: options.source_file_type_identifier,
            emit_declaration_only: options.emit_declaration_only,
            emit_intermediate_ts: options.emit_intermediate_ts,
            classes: IndexMap::new(),
            file_to_classes: IndexMap::new(),
            files_without_traits: IndexSet::new(),
            reexport_map: IndexMap::new(),
            compile_diagnostics: Vec::new(),
        }
    }

    /// Registers an additional strongly-typed [`super::api::DecoratorHandler`] onto this compiler.
    pub fn add_handler<H: super::api::DecoratorHandler + 'a>(&mut self, handler: H) {
        let idx = self.handlers.len();
        self.handlers_by_name
            .insert(handler.name().to_owned(), idx);
        self.handlers.push(Box::new(handler));
    }

    /// Returns the configured [`CompilationMode`].
    #[inline]
    pub const fn compilation_mode(&self) -> CompilationMode {
        self.compilation_mode
    }

    /// Returns whether declaration-only emission is enabled.
    #[inline]
    pub const fn emit_declaration_only(&self) -> bool {
        self.emit_declaration_only
    }

    /// Synchronously analyzes all classes in `sf` (`preanalyze = false`).
    pub fn analyze_sync(&mut self, sf: P<SourceFile>) {
        self.analyze_internal(sf, false);
    }

    /// Preloads external component resources and pre-parses component HTML templates in parallel
    /// across worker threads for all unanalyzed `files` that have no reusable incremental records.
    pub fn preparse_component_templates_parallel(
        &self,
        files: &[P<SourceFile>],
        preload_resources: &dyn Fn(&[(String, String)]),
    ) {
        self.preanalyze_components_parallel(files, preload_resources, None);
    }

    /// Preloads external component resources, pre-parses component HTML templates, and optionally
    /// runs full `@Component` static analysis across worker threads.
    pub fn preanalyze_components_parallel(
        &self,
        files: &[P<SourceFile>],
        preload_resources: &dyn Fn(&[(String, String)]),
        ctx: Option<&super::api::ParallelAnalysisContext<'_>>,
    ) {
        if self.compilation_mode == CompilationMode::Local || files.len() <= 4 {
            return;
        }
        let fresh_files: Vec<P<SourceFile>> = files
            .iter()
            .copied()
            .filter(|&sf| {
                !sf.is_declaration_file.get()
                    && !is_dts_path(sf.file_name())
                    && !self.source_file_type_identifier.is_shim(sf)
                    && !self.source_file_type_identifier.is_resource(sf)
                    && self.incremental_build.prior_analysis_for(sf).is_none()
            })
            .collect();
        if fresh_files.len() <= 4 {
            return;
        }
        for handler in &self.handlers {
            handler.preanalyze_components_parallel_erased(&fresh_files, preload_resources, ctx);
        }
    }

    /// Runs `preanalyze` followed by `analyze` on all classes in `sf` (`preanalyze = true`).
    pub fn analyze_async(&mut self, sf: P<SourceFile>) {
        self.analyze_internal(sf, true);
    }

    fn analyze_internal(&mut self, sf: P<SourceFile>, preanalyze: bool) {
        if sf.is_declaration_file.get()
            || is_dts_path(sf.file_name())
            || self.source_file_type_identifier.is_shim(sf)
            || self.source_file_type_identifier.is_resource(sf)
        {
            return;
        }

        let prior_work = if self.compilation_mode != CompilationMode::Local {
            self.incremental_build.prior_analysis_for(sf)
        } else {
            None
        };

        if let Some(prior_work) = prior_work {
            self.perf.event_count(PerfEvent::SourceFileReuseAnalysis);
            if !prior_work.is_empty() {
                let count = prior_work.len() as u64;
                for prior_record in prior_work {
                    self.adopt(prior_record);
                }
                self.perf.event_count_by(PerfEvent::TraitReuseAnalysis, count);
            } else {
                self.files_without_traits.insert(sf);
            }
            return;
        }

        self.visit_node_for_analysis(sf.as_node(), preanalyze);

        if !self.file_to_classes.contains_key(&sf) {
            self.files_without_traits.insert(sf);
        }
    }

    fn visit_node_for_analysis(&mut self, node: P<Node>, preanalyze: bool) {
        if let Some(clazz) = self.reflector.as_class_declaration(node) {
            self.analyze_class(&clazz, preanalyze);
        }
        node.for_each_child(&mut |child| {
            self.visit_node_for_analysis(child, preanalyze);
            false
        });
    }

    /// Returns the [`ClassRecord`] recorded for `clazz`, if any.
    pub fn record_for(&self, clazz: &ClassDeclaration) -> Option<&ClassRecord> {
        self.classes.get(clazz)
    }

    /// Borrows all tracked [`ClassRecord`]s without cloning.
    #[inline]
    pub fn class_records(&self) -> &IndexMap<ClassDeclaration, ClassRecord> {
        &self.classes
    }

    /// Returns all analyzed [`ClassRecord`]s grouped by [`SourceFile`] (including empty `Vec`
    /// entries for analyzed files that contained no Angular traits).
    pub fn get_analyzed_records(&self) -> IndexMap<P<SourceFile>, Vec<ClassRecord>> {
        let mut result = IndexMap::new();
        for (&sf, class_set) in &self.file_to_classes {
            let mut records = Vec::with_capacity(class_set.len());
            for clazz in class_set {
                if let Some(record) = self.classes.get(clazz) {
                    records.push(record.clone());
                }
            }
            result.insert(sf, records);
        }
        for &sf in &self.files_without_traits {
            result.insert(sf, Vec::new());
        }
        result
    }

    fn adopt(&mut self, prior_record: ClassRecord) {
        let node = prior_record.node.clone();
        let mut traits = Vec::with_capacity(prior_record.traits.len());

        for prior_trait in prior_record.traits {
            let Some(&handler_idx) = self.handlers_by_name.get(&prior_trait.handler_name) else {
                continue;
            };
            let precedence = self.handlers[handler_idx].precedence();
            let handler_name = self.handlers[handler_idx].name().to_owned();
            let mut trait_rec =
                TraitRecord::pending(handler_name, precedence, prior_trait.detected);
            trait_rec.is_standalone = prior_trait.is_standalone;

            match prior_trait.state {
                TraitState::Analyzed | TraitState::Resolved => {
                    let can_reuse_resolution = prior_trait.state == TraitState::Resolved
                        && prior_trait.analysis_diagnostics.is_none()
                        && prior_trait.resolve_diagnostics.is_none();
                    let symbol = self.make_symbol_for_trait(
                        handler_idx,
                        &node,
                        prior_trait.analysis.as_ref(),
                    );
                    if let Some(ref analysis) = prior_trait.analysis {
                        self.handlers[handler_idx].register_erased(&node, analysis);
                    }
                    if can_reuse_resolution {
                        trait_rec.prior_symbol = prior_trait.symbol;
                        trait_rec.prior_resolution = prior_trait.resolution;
                    }
                    trait_rec.to_analyzed(
                        prior_trait.analysis,
                        prior_trait.analysis_diagnostics,
                        symbol,
                    );
                }
                TraitState::Skipped => {
                    trait_rec.to_skipped();
                }
                TraitState::Pending => {}
            }

            traits.push(trait_rec);
        }

        let record = ClassRecord {
            node: node.clone(),
            traits,
            meta_diagnostics: prior_record.meta_diagnostics,
            has_weak_handlers: prior_record.has_weak_handlers,
            has_primary_handler: prior_record.has_primary_handler,
        };

        if let Some(sf) = get_source_file(node.node) {
            self.file_to_classes
                .entry(sf)
                .or_default()
                .insert(node.clone());
        }
        self.classes.insert(node, record);
    }

    fn detect_traits(
        &mut self,
        clazz: &ClassDeclaration,
        decorators: Option<&[Decorator]>,
    ) -> bool {
        let mut remaining_local_decorators: Option<Vec<Decorator>> =
            (self.compilation_mode == CompilationMode::Local)
                .then(|| decorators.map_or_else(Vec::new, <[Decorator]>::to_vec));

        let mut matched_any = false;

        for handler in &self.handlers {
            let Some(detected) = handler.detect_erased(clazz, decorators) else {
                continue;
            };

            if let (Some(rem), Some(matched_dec)) =
                (&mut remaining_local_decorators, &detected.decorator)
            {
                rem.retain(|d| d.node != matched_dec.node);
            }

            let precedence = handler.precedence();
            let is_primary = precedence == HandlerPrecedence::Primary;
            let is_weak = precedence == HandlerPrecedence::Weak;
            let trait_rec = TraitRecord::pending(handler.name(), precedence, detected);

            if !self.classes.contains_key(clazz) {
                let record = ClassRecord {
                    node: clazz.clone(),
                    traits: vec![trait_rec],
                    meta_diagnostics: None,
                    has_weak_handlers: is_weak,
                    has_primary_handler: is_primary,
                };
                self.classes.insert(clazz.clone(), record);
                if let Some(sf) = get_source_file(clazz.node) {
                    self.file_to_classes
                        .entry(sf)
                        .or_default()
                        .insert(clazz.clone());
                }
                matched_any = true;
            } else {
                let record = self.classes.get_mut(clazz).expect("checked contains_key");
                if !is_weak && record.has_weak_handlers {
                    record
                        .traits
                        .retain(|t| t.precedence != HandlerPrecedence::Weak);
                    record.has_weak_handlers = false;
                } else if is_weak && !record.has_weak_handlers {
                    continue;
                }

                if is_primary && record.has_primary_handler {
                    record.meta_diagnostics = Some(vec![make_diagnostic(
                        ErrorCode::DecoratorCollision,
                        clazz.node,
                        "Two incompatible decorators on class",
                        None,
                    )]);
                    record.traits.clear();
                    matched_any = false;
                    break;
                }

                record.traits.push(trait_rec);
                record.has_primary_handler = record.has_primary_handler || is_primary;
                matched_any = true;
            }
        }

        if let Some(non_ng_decorators) = remaining_local_decorators
            && !non_ng_decorators.is_empty()
            && let Some(record) = self.classes.get_mut(clazz)
            && record.meta_diagnostics.is_none()
        {
            let mode_name = if self.emit_declaration_only {
                "experimental declaration-only emission"
            } else {
                "local compilation"
            };
            let diags = non_ng_decorators
                .iter()
                .map(|dec| {
                    make_diagnostic(
                        ErrorCode::DecoratorUnexpected,
                        dec.node,
                        format!(
                            "In {mode_name} mode, Angular does not support custom decorators. Ensure all class decorators are from Angular."
                        ),
                        None,
                    )
                })
                .collect();
            record.meta_diagnostics = Some(diags);
            record.traits.clear();
            return false;
        }

        matched_any && self.classes.get(clazz).is_some_and(|r| !r.traits.is_empty())
    }

    fn make_symbol_for_trait(
        &mut self,
        handler_idx: usize,
        decl: &ClassDeclaration,
        analysis: Option<&TraitData>,
    ) -> Option<SemanticSymbolRef> {
        let analysis = analysis?;
        let handler = &self.handlers[handler_idx];
        let symbol = handler.symbol_erased(decl, analysis);
        if let (Some(sym), Some(updater)) =
            (symbol.as_ref(), self.semantic_dep_graph_updater.as_deref_mut())
        {
            assert!(
                handler.precedence() == HandlerPrecedence::Primary,
                "AssertionError: {} returned a symbol but is not a primary handler.",
                handler.name()
            );
            updater.register_symbol(sym.clone());
        }
        symbol
    }

    fn analyze_class(&mut self, clazz: &ClassDeclaration, preanalyze: bool) {
        let decorators = self.reflector.get_decorators_of_declaration(clazz.node);
        if !self.detect_traits(clazz, decorators.as_deref()) {
            return;
        }

        let trait_len = self.classes.get(clazz).map_or(0, |r| r.traits.len());
        for trait_idx in 0..trait_len {
            let (handler_name, metadata) = {
                let record = self.classes.get(clazz).expect("class record exists");
                let tr = &record.traits[trait_idx];
                assert!(
                    tr.state == TraitState::Pending,
                    "Attempt to analyze trait of {} in state {} (expected Pending)",
                    clazz.name,
                    tr.state.as_str()
                );
                (tr.handler_name.clone(), tr.detected.metadata.clone())
            };

            let handler_idx = self.handlers_by_name[&handler_name];

            if preanalyze
                && let Err(err) = self.handlers[handler_idx].preanalyze_erased(clazz, &metadata)
            {
                let record = self.classes.get_mut(clazz).expect("class record exists");
                record.traits[trait_idx].to_analyzed(None, Some(vec![err.to_diagnostic()]), None);
                return;
            }

            self.perf.event_count(PerfEvent::TraitAnalyze);

            let result = match self.handlers[handler_idx].analyze_erased(clazz, &metadata) {
                Ok(out) => out,
                Err(err) => {
                    let record = self.classes.get_mut(clazz).expect("class record exists");
                    record.traits[trait_idx]
                        .to_analyzed(None, Some(vec![err.to_diagnostic()]), None);
                    continue;
                }
            };

            let symbol =
                self.make_symbol_for_trait(handler_idx, clazz, result.analysis.as_ref());

            let is_statically_exported = self.reflector.is_statically_exported(clazz.node);
            let is_standalone = result.is_standalone;
            let should_skip_resolution =
                !is_statically_exported && !self.compile_non_exported_classes && !is_standalone;

            let mut analysis_result = result.analysis;
            if should_skip_resolution {
                analysis_result = None;
            } else if let Some(ref analysis) = analysis_result {
                self.handlers[handler_idx].register_erased(clazz, analysis);
            }

            let record = self.classes.get_mut(clazz).expect("class record exists");
            record.traits[trait_idx].is_standalone = is_standalone;
            record.traits[trait_idx].to_analyzed(analysis_result, result.diagnostics, symbol);
        }
    }

    /// Runs whole-program resolution across all analyzed traits.
    pub fn resolve(&mut self) {
        self.resolve_with_parallelism(false);
    }

    /// Runs whole-program resolution across all analyzed traits, optionally pre-binding component
    /// templates in parallel across worker threads when multiple components require resolution.
    pub fn resolve_with_parallelism(&mut self, parallel: bool) {
        self.resolve_with_parallel_scope(parallel, None, None, None);
    }

    /// Runs whole-program resolution across all analyzed traits, computing component scopes,
    /// `SelectorMatcher` + `R3TargetBinder` bindings, and optional TCB pre-bindings in a single
    /// parallel pass across worker threads when `par_scope_reader` is supplied.
    pub fn resolve_with_parallel_scope<'r>(
        &mut self,
        parallel: bool,
        par_scope_reader: Option<&(dyn crate::scope::ComponentScopeReader + Sync)>,
        par_tc_scope_reg: Option<&(dyn crate::scope::TypeCheckScopeLookup + Sync)>,
        make_ref_emitter: Option<&'r (dyn Fn() -> crate::imports::ReferenceEmitter<'r> + Sync)>,
    ) {
        let class_keys: Vec<ClassDeclaration> = self.classes.keys().cloned().collect();

        // Pass 1: Fast per-component semantic resolution reuse for adopted, unaffected traits.
        for clazz in &class_keys {
            let trait_len = self.classes.get(clazz).map_or(0, |r| r.traits.len());
            for trait_idx in 0..trait_len {
                let candidate = {
                    let record = self.classes.get(clazz).expect("class record exists");
                    let tr = &record.traits[trait_idx];
                    if tr.state == TraitState::Analyzed
                        && let (Some(analysis), Some(prior_res)) =
                            (tr.analysis.as_ref(), tr.prior_resolution.as_ref())
                    {
                        Some((
                            tr.handler_name.clone(),
                            analysis.clone(),
                            tr.symbol.clone(),
                            tr.prior_symbol.clone(),
                            prior_res.clone(),
                        ))
                    } else {
                        None
                    }
                };

                let Some((handler_name, analysis, symbol, prior_symbol, prior_res)) = candidate
                else {
                    continue;
                };

                let handler_idx = self.handlers_by_name[&handler_name];
                if self.handlers[handler_idx].try_reuse_prior_resolution_erased(
                    clazz,
                    &analysis,
                    symbol.as_ref(),
                    prior_symbol.as_ref(),
                    &prior_res,
                ) {
                    let record = self.classes.get_mut(clazz).expect("class record exists");
                    record.traits[trait_idx].to_resolved(Some(prior_res), None);
                } else {
                    let record = self.classes.get_mut(clazz).expect("class record exists");
                    record.traits[trait_idx].prior_symbol = None;
                    record.traits[trait_idx].prior_resolution = None;
                }
            }
        }

        // Pass 2: Parallel `SelectorMatcher` + `R3TargetBinder` pre-resolution across worker
        // threads when > 4 components still need full resolution.
        if parallel
            && self.compilation_mode != CompilationMode::Local
            && let Some(&comp_idx) = self.handlers_by_name.get("ComponentDecoratorHandler")
        {
            let mut remaining_components: Vec<(ClassDeclaration, TraitData)> = Vec::new();
            for clazz in &class_keys {
                if let Some(record) = self.classes.get(clazz) {
                    for tr in &record.traits {
                        if tr.state == TraitState::Analyzed
                            && tr.handler_name == "ComponentDecoratorHandler"
                            && let Some(ref analysis) = tr.analysis
                        {
                            remaining_components.push((clazz.clone(), analysis.clone()));
                        }
                    }
                }
            }
            if remaining_components.len() > 4 {
                self.handlers[comp_idx].preresolve_components_parallel_with_scope_erased(
                    &remaining_components,
                    par_scope_reader,
                    par_tc_scope_reg,
                    make_ref_emitter,
                );
            }
        }

        // Pass 3: Full resolution on all remaining unresolved traits.
        for clazz in class_keys {
            let trait_len = self.classes.get(&clazz).map_or(0, |r| r.traits.len());
            for trait_idx in 0..trait_len {
                let (state, handler_name, analysis, symbol) = {
                    let record = self.classes.get(&clazz).expect("class record exists");
                    let tr = &record.traits[trait_idx];
                    (
                        tr.state,
                        tr.handler_name.clone(),
                        tr.analysis.clone(),
                        tr.symbol.clone(),
                    )
                };

                match state {
                    TraitState::Skipped | TraitState::Resolved => continue,
                    TraitState::Pending => panic!(
                        "Resolving a trait that hasn't been analyzed: {} / {handler_name}",
                        clazz.name
                    ),
                    TraitState::Analyzed => {}
                }

                let Some(analysis) = analysis else {
                    continue;
                };

                let handler_idx = self.handlers_by_name[&handler_name];
                let resolve_res = self.handlers[handler_idx].resolve_erased(
                    &clazz,
                    &analysis,
                    symbol.as_ref(),
                );

                match resolve_res {
                    Err(err) => {
                        let record = self.classes.get_mut(&clazz).expect("class record exists");
                        record.traits[trait_idx]
                            .to_resolved(None, Some(vec![err.to_diagnostic()]));
                    }
                    Ok(res) => {
                        if let Some(reexports) = res.reexports
                            && !clazz.source_file_path.is_empty()
                        {
                            let file_reexports = self
                                .reexport_map
                                .entry(clazz.source_file_path.clone())
                                .or_default();
                            for reexport in reexports {
                                file_reexports.insert(
                                    reexport.as_alias,
                                    (reexport.from_module, reexport.symbol_name),
                                );
                            }
                        }
                        let record = self.classes.get_mut(&clazz).expect("class record exists");
                        record.traits[trait_idx].to_resolved(res.data, res.diagnostics);
                    }
                }
            }
        }
    }

    /// Generates template type-checking code into `ctx` for resolved components in `sf`.
    pub fn type_check(&self, sf: P<SourceFile>, ctx: &mut dyn Any) {
        if self.compilation_mode == CompilationMode::Local {
            return;
        }
        let Some(classes) = self.file_to_classes.get(&sf) else {
            return;
        };

        for clazz in classes {
            let Some(record) = self.classes.get(clazz) else {
                continue;
            };
            for tr in &record.traits {
                if tr.state != TraitState::Resolved || tr.resolution.is_none() {
                    continue;
                }
                let Some(analysis) = tr.analysis.as_ref() else {
                    continue;
                };
                let handler_idx = self.handlers_by_name[&tr.handler_name];
                self.handlers[handler_idx].type_check_erased(
                    ctx,
                    clazz,
                    analysis,
                    tr.resolution.as_ref(),
                );
            }
        }
    }

    /// Pre-binds `SelectorMatcher` + `R3TargetBinder` template targets across Rayon worker threads
    /// for all resolved components in `files` before `generate_all_type_check_blocks`.
    pub fn prebind_typecheck_parallel(&self, files: &[P<SourceFile>]) {
        self.prebind_typecheck_parallel_with_scope(files, None);
    }

    /// Pre-binds `PreparedTypeCheckScope`, `HostElement`, `SelectorMatcher`, and `R3TargetBinder`
    /// template targets across Rayon worker threads for all resolved components in `files`.
    pub fn prebind_typecheck_parallel_with_scope(
        &self,
        files: &[P<SourceFile>],
        par_tc_scope_reg: Option<&(dyn crate::scope::TypeCheckScopeLookup + Sync)>,
    ) {
        if self.compilation_mode == CompilationMode::Local || files.len() <= 4 {
            return;
        }
        let Some(&comp_idx) = self.handlers_by_name.get("ComponentDecoratorHandler") else {
            return;
        };
        let mut comp_items: Vec<(ClassDeclaration, TraitData)> = Vec::new();
        for &sf in files {
            let Some(classes) = self.file_to_classes.get(&sf) else {
                continue;
            };
            for clazz in classes {
                let Some(record) = self.classes.get(clazz) else {
                    continue;
                };
                for tr in &record.traits {
                    if tr.state != TraitState::Resolved
                        || tr.resolution.is_none()
                        || tr.handler_name != "ComponentDecoratorHandler"
                    {
                        continue;
                    }
                    if let Some(analysis) = tr.analysis.as_ref() {
                        comp_items.push((clazz.clone(), analysis.clone()));
                    }
                }
            }
        }
        if comp_items.len() > 4 {
            self.handlers[comp_idx]
                .prebind_typecheck_parallel_with_scope_erased(&comp_items, par_tc_scope_reg);
        }
    }

    /// Runs an arbitrary additional check closure over all matched classes/handlers in `sf`.
    pub fn run_additional_checks(
        &self,
        sf: P<SourceFile>,
        mut check: impl FnMut(&ClassDeclaration, &dyn DynDecoratorHandler) -> Option<Vec<NgDiagnostic>>,
    ) -> Vec<NgDiagnostic> {
        if self.compilation_mode == CompilationMode::Local {
            return Vec::new();
        }
        let Some(classes) = self.file_to_classes.get(&sf) else {
            return Vec::new();
        };

        let mut diagnostics = Vec::new();
        for clazz in classes {
            if !crate::reflection::is_named_class_declaration(clazz.node) {
                continue;
            }
            let Some(record) = self.classes.get(clazz) else {
                continue;
            };
            for tr in &record.traits {
                let handler_idx = self.handlers_by_name[&tr.handler_name];
                if let Some(more) = check(clazz, &*self.handlers[handler_idx]) {
                    diagnostics.extend(more);
                }
            }
        }
        diagnostics
    }

    /// Populates `ctx` (`IndexingContext`) across all resolved traits.
    pub fn index(&self, ctx: &mut dyn Any) {
        for (clazz, record) in &self.classes {
            for tr in &record.traits {
                if tr.state != TraitState::Resolved || tr.resolution.is_none() {
                    continue;
                }
                let Some(analysis) = tr.analysis.as_ref() else {
                    continue;
                };
                let handler_idx = self.handlers_by_name[&tr.handler_name];
                self.handlers[handler_idx].index_erased(
                    ctx,
                    clazz,
                    analysis,
                    tr.resolution.as_ref(),
                );
            }
        }
    }

    /// Extracts i18n messages into `bundle` (`Xi18nContext`) across all analyzed/resolved traits.
    pub fn xi18n(&self, bundle: &mut dyn Any) {
        for (clazz, record) in &self.classes {
            for tr in &record.traits {
                if tr.state != TraitState::Analyzed && tr.state != TraitState::Resolved {
                    continue;
                }
                let Some(analysis) = tr.analysis.as_ref() else {
                    continue;
                };
                let handler_idx = self.handlers_by_name[&tr.handler_name];
                self.handlers[handler_idx].xi18n_erased(bundle, clazz, analysis);
            }
        }
    }

    /// Updates external resources for `clazz` during incremental rebuilds.
    pub fn update_resources(&mut self, clazz: DeclarationNode) {
        if self.compilation_mode == CompilationMode::Local {
            return;
        }
        let Some(cls_decl) = self.reflector.as_class_declaration(clazz) else {
            return;
        };
        let Some(record) = self.classes.get_mut(&cls_decl) else {
            return;
        };

        for tr in &mut record.traits {
            if tr.state != TraitState::Resolved {
                continue;
            }
            let Some(analysis) = tr.analysis.as_ref() else {
                continue;
            };
            let handler_idx = self.handlers_by_name[&tr.handler_name];
            if let Some(updated_analysis) = self.handlers[handler_idx].update_resources_erased(
                &cls_decl,
                analysis,
                tr.resolution.as_ref(),
            ) {
                let resolve_res = self.handlers[handler_idx].resolve_erased(
                    &cls_decl,
                    &updated_analysis,
                    tr.symbol.as_ref(),
                );
                tr.analysis = Some(updated_analysis);
                match resolve_res {
                    Ok(res) => {
                        tr.resolution = res.data;
                        tr.resolve_diagnostics = res.diagnostics;
                    }
                    Err(err) => {
                        tr.resolution = None;
                        tr.resolve_diagnostics = Some(vec![err.to_diagnostic()]);
                    }
                }
            }
        }
    }

    /// Returns the number of matched Angular classes recorded in `sf`.
    #[inline]
    pub fn matched_class_count_in_file(&self, sf: P<SourceFile>) -> usize {
        self.file_to_classes.get(&sf).map_or(0, IndexSet::len)
    }

    /// Extracts thread-safe `@Component` precompilation jobs for `files` without running them yet.
    pub fn extract_precompile_file_jobs(
        &self,
        files: &[P<SourceFile>],
    ) -> Vec<(P<SourceFile>, Vec<PreparedComponentPrecompile>)> {
        if self.compilation_mode == CompilationMode::Partial
            || self.emit_declaration_only
            || files.len() <= 1
        {
            return Vec::new();
        }
        let Some(&comp_handler_idx) = self.handlers_by_name.get("ComponentDecoratorHandler") else {
            return Vec::new();
        };

        let mut file_jobs: Vec<(P<SourceFile>, Vec<PreparedComponentPrecompile>)> = Vec::new();

        for &sf in files {
            let Some(class_set) = self.file_to_classes.get(&sf) else {
                continue;
            };
            if class_set.is_empty() {
                continue;
            }

            // Ensure top-level AST statement order covers all matched classes in `sf` and no
            // `@Directive` handler in `sf` shares the file-level `ConstantPool`.
            let mut top_level_classes: Vec<ClassDeclaration> = Vec::with_capacity(class_set.len());
            for &stmt in sf.statements().nodes() {
                if let Some(cls) = self.reflector.as_class_declaration(stmt)
                    && class_set.contains(&cls)
                {
                    top_level_classes.push(cls);
                }
            }
            if top_level_classes.len() != class_set.len() {
                continue;
            }

            let mut can_precompile_file = true;
            let mut prepared_for_sf: Vec<PreparedComponentPrecompile> = Vec::new();

            for cls in &top_level_classes {
                let Some(record) = self.classes.get(cls) else {
                    continue;
                };
                for tr in &record.traits {
                    if tr.state != TraitState::Resolved
                        || contains_errors(tr.analysis_diagnostics.as_deref())
                        || contains_errors(tr.resolve_diagnostics.as_deref())
                    {
                        continue;
                    }
                    if tr.handler_name == "DirectiveDecoratorHandler" {
                        can_precompile_file = false;
                        break;
                    }
                    if tr.handler_name == "ComponentDecoratorHandler"
                        && let Some(analysis) = tr.analysis.as_ref()
                        && let Some(prep) = self.handlers[comp_handler_idx]
                            .prepare_component_precompile_erased(
                                cls,
                                analysis,
                                tr.resolution.as_ref(),
                                self.compilation_mode,
                            )
                    {
                        prepared_for_sf.push(prep);
                    }
                }
                if !can_precompile_file {
                    break;
                }
            }

            if can_precompile_file && !prepared_for_sf.is_empty() {
                file_jobs.push((sf, prepared_for_sf));
            }
        }

        file_jobs
    }

    /// Executes extracted `@Component` precompilation jobs across the Rayon worker pool.
    pub fn execute_precompile_file_jobs(
        file_jobs: Vec<(P<SourceFile>, Vec<PreparedComponentPrecompile>)>,
        is_closure_compiler_enabled: bool,
    ) -> Vec<(P<SourceFile>, ConstantPool, Vec<PrecompiledComponentOutput>)> {
        use ngrs_compiler::render3::view::compiler::compile_component_from_metadata;
        use ngrs_compiler::render3::view::template::make_binding_parser;
        use rayon::prelude::*;

        if file_jobs.is_empty() {
            return Vec::new();
        }
        crate::worker_pool().install(|| {
            file_jobs
                .into_par_iter()
                .map(|(sf, comps)| {
                    let mut pool = ConstantPool::new(is_closure_compiler_enabled);
                    let mut outputs = Vec::with_capacity(comps.len());
                    for comp in comps {
                        let mut binding_parser = make_binding_parser();
                        let def = compile_component_from_metadata(
                            &comp.meta,
                            &mut pool,
                            &mut binding_parser,
                        );
                        outputs.push(PrecompiledComponentOutput {
                            class_decl: comp.class_decl,
                            def,
                            per_component_deferred_deps: comp.per_component_deferred_deps,
                            defer: comp.defer,
                        });
                    }
                    (sf, pool, outputs)
                })
                .collect()
        })
    }

    /// Stores precompiled `@Component` outputs on `ComponentDecoratorHandler` and returns the
    /// per-file [`ConstantPool`] map.
    pub fn commit_precompiled_file_jobs(
        &self,
        compiled_files: Vec<(P<SourceFile>, ConstantPool, Vec<PrecompiledComponentOutput>)>,
    ) -> FxHashMap<P<SourceFile>, ConstantPool> {
        let Some(&comp_handler_idx) = self.handlers_by_name.get("ComponentDecoratorHandler") else {
            return FxHashMap::default();
        };
        let comp_handler = &self.handlers[comp_handler_idx];
        let mut pools = FxHashMap::with_capacity_and_hasher(
            compiled_files.len(),
            rustc_hash::FxBuildHasher,
        );
        for (sf, pool, outputs) in compiled_files {
            for out in outputs {
                comp_handler.store_precompiled_component_erased(out);
            }
            pools.insert(sf, pool);
        }
        pools
    }

    /// Precompiles `@Component` templates in `files` across Rayon worker threads.
    pub fn precompile_components_parallel(
        &self,
        files: &[P<SourceFile>],
        is_closure_compiler_enabled: bool,
    ) -> FxHashMap<P<SourceFile>, ConstantPool> {
        let mut pre_t = crate::perf::recorder::ClockInstant::now();
        let file_jobs = self.extract_precompile_file_jobs(files);
        crate::core::compiler::log_phase("    04a1_prepare_precompile_jobs", &mut pre_t);
        if file_jobs.len() <= 1 {
            return FxHashMap::default();
        }
        let compiled_files = Self::execute_precompile_file_jobs(file_jobs, is_closure_compiler_enabled);
        crate::core::compiler::log_phase("    04a2_rayon_compile_components", &mut pre_t);
        self.commit_precompiled_file_jobs(compiled_files)
    }

    /// Returns `true` when `@Component` compilation can stream inside the fused JS Rayon worker
    /// instead of running a separate bulk `precompile_components_parallel` barrier.
    pub fn can_stream_components_in_emit(&self) -> bool {
        self.compilation_mode != CompilationMode::Partial
            && !self.emit_declaration_only
            && self.handlers_by_name.contains_key("ComponentDecoratorHandler")
    }

    /// Extracts streaming `@Component` compilation inputs for `sf` (and registers `.d.ts`
    /// [`IvyDeclarationField`]s immediately on the main thread) when every matched class in `sf`
    /// is a top-level error-free `@Component` with `streaming_shell.is_some()`.
    pub fn try_prepare_streaming_file_components(
        &self,
        sf: P<SourceFile>,
    ) -> Option<Vec<(P<Node>, PreparedComponentPrecompile, Vec<P<Node>>)>> {
        if !self.can_stream_components_in_emit() {
            return None;
        }
        let comp_handler_idx = *self.handlers_by_name.get("ComponentDecoratorHandler")?;
        let class_set = self.file_to_classes.get(&sf)?;
        if class_set.is_empty() {
            return None;
        }

        let mut top_level_classes: Vec<ClassDeclaration> = Vec::with_capacity(class_set.len());
        for &stmt in sf.statements().nodes() {
            if let Some(cls) = self.reflector.as_class_declaration(stmt)
                && class_set.contains(&cls)
            {
                top_level_classes.push(cls);
            }
        }
        if top_level_classes.len() != class_set.len() {
            return None;
        }

        let mut out = Vec::with_capacity(top_level_classes.len());
        for cls in &top_level_classes {
            let record = self.classes.get(cls)?;
            let mut active_comp: Option<PreparedComponentPrecompile> = None;
            for tr in &record.traits {
                if tr.state != TraitState::Resolved
                    || contains_errors(tr.analysis_diagnostics.as_deref())
                    || contains_errors(tr.resolve_diagnostics.as_deref())
                {
                    continue;
                }
                if tr.handler_name != "ComponentDecoratorHandler" {
                    return None;
                }
                let analysis = tr.analysis.as_ref()?;
                let prep = self.handlers[comp_handler_idx].prepare_component_precompile_erased(
                    cls,
                    analysis,
                    tr.resolution.as_ref(),
                    self.compilation_mode,
                )?;
                if prep.streaming_shell.is_none() || active_comp.is_some() {
                    return None;
                }
                active_comp = Some(prep);
            }
            let prep = active_comp?;
            let decs_to_remove = self.decorators_for(cls.node, None);
            out.push((cls.node, prep, decs_to_remove));
        }

        let dts_tx = self.dts_transforms.get_ivy_declaration_transform(sf);
        for (_, prep, _) in &out {
            let shell = prep
                .streaming_shell
                .as_ref()
                .expect("checked streaming_shell.is_some()");
            let input_tx_fields = shell.input_transform_fields();
            let mut dts_fields = Vec::with_capacity(2 + input_tx_fields.len());
            let fac_type = match shell {
                super::api::StreamingComponentShell::Eager { fac, .. } => fac.type_.clone(),
                super::api::StreamingComponentShell::Deferred { .. } => {
                    ngrs_compiler::render3::r3_factory::create_factory_type(
                        &crate::annotations::component::to_factory_metadata(
                            &prep.meta.directive,
                            ngrs_compiler::render3::FactoryTarget::Component,
                        ),
                    )
                }
            };
            dts_fields.push(IvyDeclarationField::new("ɵfac", fac_type));
            dts_fields.push(IvyDeclarationField::new(
                "ɵcmp",
                ngrs_compiler::render3::view::compiler::create_component_type(&prep.meta),
            ));
            dts_fields.extend(input_tx_fields.iter().map(IvyDeclarationField::from));
            dts_tx.add_fields(prep.class_decl.clone(), dts_fields);
        }

        Some(out)
    }

    /// Compiles all resolved, error-free traits on `clazz` into static Ivy [`CompileResult`]s and
    /// registers their `.d.ts` declaration types in [`DtsTransformRegistry`].
    pub fn compile(
        &mut self,
        clazz: DeclarationNode,
        constant_pool: &mut ConstantPool,
    ) -> Option<Vec<CompileResult>> {
        self.compile_with_context(clazz, constant_pool, None)
    }

    /// Variant of [`Self::compile`] resolving `EmitContext::most_original(clazz)` when `clazz`
    /// may have been cloned/updated by an earlier AST pass.
    pub fn compile_with_context(
        &mut self,
        clazz: DeclarationNode,
        constant_pool: &mut ConstantPool,
        emit_context: Option<P<EmitContext>>,
    ) -> Option<Vec<CompileResult>> {
        let original = emit_context
            .and_then(|ctx| ctx.most_original(Some(clazz)))
            .unwrap_or(clazz);

        let original_cls = self.reflector.as_class_declaration(original)?;
        let record = self.classes.get(&original_cls)?;

        let mut res: Vec<CompileResult> = Vec::new();

        for tr in &record.traits {
            if tr.state != TraitState::Resolved
                || contains_errors(tr.analysis_diagnostics.as_deref())
                || contains_errors(tr.resolve_diagnostics.as_deref())
            {
                continue;
            }
            let Some(analysis) = tr.analysis.as_ref() else {
                continue;
            };

            let handler_idx = self.handlers_by_name[&tr.handler_name];
            let handler = &self.handlers[handler_idx];

            let compiled = match self.compilation_mode {
                CompilationMode::Local => handler.compile_local_erased(
                    &original_cls,
                    analysis,
                    tr.resolution.as_ref(),
                    constant_pool,
                ),
                CompilationMode::Partial => handler
                    .compile_partial_erased(&original_cls, analysis, tr.resolution.as_ref())
                    .unwrap_or_else(|| {
                        handler.compile_full_erased(
                            &original_cls,
                            analysis,
                            tr.resolution.as_ref(),
                            constant_pool,
                        )
                    }),
                CompilationMode::Full => handler.compile_full_erased(
                    &original_cls,
                    analysis,
                    tr.resolution.as_ref(),
                    constant_pool,
                ),
            };

            for item in compiled {
                if !item.diagnostics.is_empty() {
                    self.compile_diagnostics.extend(item.diagnostics.iter().cloned());
                }
                if !res.iter().any(|existing| existing.name == item.name) {
                    res.push(item);
                }
            }
        }

        if let Some(sf) = get_source_file(original_cls.node) {
            let fields: Vec<IvyDeclarationField> =
                res.iter().map(IvyDeclarationField::from).collect();
            self.dts_transforms
                .get_ivy_declaration_transform(sf)
                .add_fields(original_cls, fields);
        }

        (!res.is_empty()).then_some(res)
    }

    /// Generates an HMR update callback `FunctionDeclaration` for `clazz`, if any trait supports it.
    pub fn compile_hmr_update_callback(
        &self,
        clazz: DeclarationNode,
        emit_context: Option<P<EmitContext>>,
    ) -> Option<P<Node>> {
        let original = emit_context
            .and_then(|ctx| ctx.most_original(Some(clazz)))
            .unwrap_or(clazz);

        let current_cls = self.reflector.as_class_declaration(clazz)?;
        let original_cls = self.reflector.as_class_declaration(original)?;
        let record = self.classes.get(&original_cls)?;

        for tr in &record.traits {
            if tr.state == TraitState::Resolved
                && !contains_errors(tr.analysis_diagnostics.as_deref())
                && !contains_errors(tr.resolve_diagnostics.as_deref())
                && let Some(analysis) = tr.analysis.as_ref()
            {
                let handler_idx = self.handlers_by_name[&tr.handler_name];
                if let Some(fn_decl) = self.handlers[handler_idx]
                    .compile_hmr_update_declaration_erased(
                        &current_cls,
                        analysis,
                        tr.resolution.as_ref(),
                    )
                {
                    return Some(fn_decl);
                }
            }
        }

        None
    }

    /// Returns all `Kind::Decorator` AST nodes that triggered matched traits on `node` and should
    /// be stripped from the emitted class declaration.
    pub fn decorators_for(
        &self,
        node: P<Node>,
        emit_context: Option<P<EmitContext>>,
    ) -> Vec<P<Node>> {
        let original = emit_context
            .and_then(|ctx| ctx.most_original(Some(node)))
            .unwrap_or(node);

        let Some(original_cls) = self.reflector.as_class_declaration(original) else {
            return Vec::new();
        };
        let Some(record) = self.classes.get(&original_cls) else {
            return Vec::new();
        };

        let mut decorators = Vec::new();
        for tr in &record.traits {
            if self.compilation_mode != CompilationMode::Local && tr.state != TraitState::Resolved {
                continue;
            }
            if let Some(trigger) = tr.detected.trigger
                && tsrs_ast::is_decorator(trigger)
            {
                decorators.push(trigger);
            }
        }
        decorators
    }

    /// Collects all meta, analysis, resolution, and compilation [`NgDiagnostic`]s accumulated by
    /// this compiler.
    pub fn diagnostics(&self) -> Vec<NgDiagnostic> {
        let mut diagnostics = Vec::new();
        for record in self.classes.values() {
            if let Some(meta) = &record.meta_diagnostics {
                diagnostics.extend(meta.iter().cloned());
            }
            for tr in &record.traits {
                if (tr.state == TraitState::Analyzed || tr.state == TraitState::Resolved)
                    && let Some(analysis_diags) = &tr.analysis_diagnostics
                {
                    diagnostics.extend(analysis_diags.iter().cloned());
                }
                if tr.state == TraitState::Resolved
                    && let Some(resolve_diags) = &tr.resolve_diagnostics
                {
                    diagnostics.extend(resolve_diags.iter().cloned());
                }
            }
        }
        diagnostics.extend(self.compile_diagnostics.iter().cloned());
        diagnostics
    }

    /// Returns the per-file alias re-exports (`file_name -> (alias_name -> (from_module, symbol_name))`)
    /// collected during `resolve`.
    #[inline]
    pub fn export_statements(&self) -> &IndexMap<String, IndexMap<String, (String, String)>> {
        &self.reexport_map
    }

    /// Releases type-checking-only data (`diag_nodes`, `host_binding_nodes`, `type_check_meta`,
    /// `used_directive_decls`, `used_pipe_names`, and `SemanticSymbolRef`s) across all resolved
    /// traits in one-shot CLI mode once `get_diagnostics()` has finished.
    pub fn drop_post_typecheck_one_shot_data(&mut self) {
        for rec in self.classes.values_mut() {
            rec.meta_diagnostics = None;
            for tr in &mut rec.traits {
                tr.analysis_diagnostics = None;
                tr.resolve_diagnostics = None;
                tr.symbol = None;
                tr.prior_symbol = None;
                tr.prior_resolution = None;
                if let Some(ref mut analysis) = tr.analysis
                    && let Some(cmp) =
                        analysis.downcast_mut::<crate::annotations::ComponentAnalysisData>()
                {
                    cmp.template.diag_nodes = std::sync::Arc::clone(&cmp.template.nodes_arc);
                    cmp.host_binding_nodes = Default::default();
                    cmp.type_check_meta = Default::default();
                    cmp.resources = Default::default();
                    cmp.style_urls = None;
                    cmp.inline_styles = None;
                    cmp.resolved_imports = None;
                    cmp.resolved_deferred_imports = None;
                    cmp.resolved_deferred_imports_by_block = None;
                    cmp.decorator_fields = IndexMap::new();
                }
                if let Some(ref mut res) = tr.resolution
                    && let Some(cmp_res) =
                        res.downcast_mut::<crate::annotations::ComponentResolutionData>()
                {
                    cmp_res.used_directive_decls = rustc_hash::FxHashSet::default();
                    cmp_res.used_pipe_names = Vec::new();
                }
            }
        }
    }

    /// Drops all analyzed and resolved class records after `04b1_prepare_ivy_transforms` has
    /// extracted every `PreparedIvyTransform` and `.d.ts` field in one-shot mode, freeing
    /// `ComponentAnalysisData` + `ComponentResolutionData` before `04bc` parallel JS/`.d.ts` emit!
    pub fn clear_one_shot_records_after_prepare(&mut self) {
        self.file_to_classes = IndexMap::new();
        self.classes = IndexMap::new();
    }

    /// Transfers thread ownership of all [`TraitRecord`]s stored in this [`TraitCompiler`] to the
    /// calling OS thread.
    ///
    /// # Safety
    /// Caller must hold exclusive `&mut self` ownership of the enclosing compiler.
    pub(crate) unsafe fn adopt_current_thread(&self) {
        for rec in self.classes.values() {
            for tr in &rec.traits {
                unsafe {
                    tr.adopt_current_thread();
                }
            }
        }
    }
}

impl AnalyzedRecordsProvider<ClassRecord> for TraitCompiler<'_> {
    fn get_analyzed_records(&self) -> IndexMap<P<SourceFile>, Vec<ClassRecord>> {
        Self::get_analyzed_records(self)
    }
}

fn contains_errors(diagnostics: Option<&[NgDiagnostic]>) -> bool {
    diagnostics.is_some_and(|diags| {
        diags
            .iter()
            .any(|diag| diag.category == NgDiagnosticCategory::Error)
    })
}
