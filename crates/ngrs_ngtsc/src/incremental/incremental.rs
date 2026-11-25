//! Core `IncrementalCompilation` driver reconciling physical, logical, and semantic changes.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/incremental/src/incremental.ts`.

use std::sync::{Arc, RwLock};

use indexmap::{IndexMap, IndexSet};
use rustc_hash::FxHashSet;
use tsrs_ast::SourceFile;
use tsrs_compiler::Program;
use tsrs_core::P;

use super::api::{
    AnalyzedRecordsProvider, IncrementalBuild, ReusableTypeCheckData, path_str_to_abs_path,
    source_file_to_abs_path,
};
use super::dependency_tracking::FileDependencyGraph;
use super::semantic_graph::SemanticDepGraphUpdater;
use super::state::{AnalyzedIncrementalState, DeltaIncrementalState, IncrementalState};
use crate::file_system::AbsoluteFsPath;
use crate::perf::{PerfPhase, PerfRecorder};
use crate::program_driver::to_original_source_file;

#[derive(Debug, Clone)]
struct IncrementalStep<AnalysisT, FileTypeCheckDataT> {
    prior_state: Arc<AnalyzedIncrementalState<AnalysisT, FileTypeCheckDataT>>,
    logically_changed_ts_files: IndexSet<AbsoluteFsPath>,
    physically_changed_ts_files: IndexSet<AbsoluteFsPath>,
    deleted_ts_files: IndexSet<AbsoluteFsPath>,
}

#[derive(Debug)]
enum Phase {
    Analysis {
        semantic_dep_graph_updater: Box<SemanticDepGraphUpdater>,
    },
    TypeCheckAndEmit {
        needs_emit: IndexSet<AbsoluteFsPath>,
        needs_type_check_emit: IndexSet<AbsoluteFsPath>,
    },
}

#[derive(Debug)]
struct CompilationInner<AnalysisT, FileTypeCheckDataT> {
    phase: Phase,
    state: IncrementalState<AnalysisT, FileTypeCheckDataT>,
}

/// Manages the incremental portion of an Angular compilation, reusing prior analysis, semantic
/// graph, template type-checking, and emit work when safe, and producing a new [`IncrementalState`]
/// for subsequent builds.
///
/// Mirrors `IncrementalCompilation` in
/// `@angular/compiler-cli/src/ngtsc/incremental/src/incremental.ts`.
#[derive(Debug)]
pub struct IncrementalCompilation<AnalysisT = (), FileTypeCheckDataT = ()> {
    pub dep_graph: FileDependencyGraph<P<SourceFile>>,
    versions: Option<IndexMap<AbsoluteFsPath, String>>,
    step: Option<IncrementalStep<AnalysisT, FileTypeCheckDataT>>,
    inner: RwLock<CompilationInner<AnalysisT, FileTypeCheckDataT>>,
}

impl<AnalysisT, FileTypeCheckDataT> IncrementalCompilation<AnalysisT, FileTypeCheckDataT> {
    /// Visits every cached `AnalysisT` record stored across `step` and `inner.state`.
    pub fn for_each_analysis_record(&self, mut f: impl FnMut(&AnalysisT)) {
        if let Some(ref step) = self.step {
            for list in step.prior_state.prior_analysis.values() {
                for rec in list {
                    f(rec);
                }
            }
        }
        let guard = self.inner.read().unwrap();
        match &guard.state {
            IncrementalState::Fresh => {}
            IncrementalState::Delta(delta) => {
                for list in delta.last_analyzed_state.prior_analysis.values() {
                    for rec in list {
                        f(rec);
                    }
                }
            }
            IncrementalState::Analyzed(analyzed) => {
                for list in analyzed.prior_analysis.values() {
                    for rec in list {
                        f(rec);
                    }
                }
            }
        }
    }
}

impl<AnalysisT: Clone, FileTypeCheckDataT: ReusableTypeCheckData>
    IncrementalCompilation<AnalysisT, FileTypeCheckDataT>
{
    fn new_internal(
        state: IncrementalState<AnalysisT, FileTypeCheckDataT>,
        dep_graph: FileDependencyGraph<P<SourceFile>>,
        versions: Option<IndexMap<AbsoluteFsPath, String>>,
        step: Option<IncrementalStep<AnalysisT, FileTypeCheckDataT>>,
    ) -> Self {
        let prior_semantic_graph = step
            .as_ref()
            .map(|s| s.prior_state.semantic_dep_graph.clone());
        let phase = Phase::Analysis {
            semantic_dep_graph_updater: Box::new(SemanticDepGraphUpdater::new(
                prior_semantic_graph,
            )),
        };
        Self {
            dep_graph,
            versions,
            step,
            inner: RwLock::new(CompilationInner { phase, state }),
        }
    }

    /// Begins a fresh [`IncrementalCompilation`] with no reusable prior compilation state.
    ///
    /// Mirrors `IncrementalCompilation.fresh`.
    pub fn fresh(versions: Option<IndexMap<AbsoluteFsPath, String>>) -> Self {
        Self::new_internal(
            IncrementalState::Fresh,
            FileDependencyGraph::new(),
            versions,
            None,
        )
    }

    /// Reconciles `program` against `old_program` and `old_state`, computing physically and
    /// logically changed files inside `PerfPhase::Reconciliation`.
    ///
    /// Mirrors `IncrementalCompilation.incremental`.
    pub fn incremental(
        program: &Program,
        new_versions: Option<IndexMap<AbsoluteFsPath, String>>,
        old_program: &Program,
        old_state: &IncrementalState<AnalysisT, FileTypeCheckDataT>,
        modified_resource_files: Option<&IndexSet<AbsoluteFsPath>>,
        perf: &dyn PerfRecorder,
    ) -> Self {
        run_in_perf_phase(perf, PerfPhase::Reconciliation, || {
            let mut physically_changed_ts_files = IndexSet::new();
            let mut changed_resource_files: IndexSet<AbsoluteFsPath> =
                modified_resource_files.cloned().unwrap_or_default();

            let prior_analysis = match old_state {
                IncrementalState::Fresh => return Self::fresh(new_versions),
                IncrementalState::Analyzed(analyzed) => Arc::clone(analyzed),
                IncrementalState::Delta(delta) => {
                    for sf_path in &delta.physically_changed_ts_files {
                        physically_changed_ts_files.insert(sf_path.clone());
                    }
                    for res_path in &delta.changed_resource_files {
                        changed_resource_files.insert(res_path.clone());
                    }
                    Arc::clone(&delta.last_analyzed_state)
                }
            };

            let old_versions = prior_analysis.versions.as_ref();

            let old_files_vec: Vec<P<SourceFile>> = old_program
                .get_source_files()
                .iter()
                .map(|&sf| to_original_source_file(sf))
                .filter(|&sf| {
                    !sf.file_name().ends_with(".ngtypecheck.ts") && !crate::shims::is_shim(sf)
                })
                .collect();
            let old_files_set: FxHashSet<P<SourceFile>> = old_files_vec.iter().copied().collect();
            let mut deleted_ts_files: IndexSet<AbsoluteFsPath> = old_files_vec
                .iter()
                .map(|sf| source_file_to_abs_path(sf))
                .collect();

            for &possibly_redirected_new_file in program.get_source_files() {
                let sf = to_original_source_file(possibly_redirected_new_file);
                if sf.file_name().ends_with(".ngtypecheck.ts") || crate::shims::is_shim(sf) {
                    continue;
                }
                let sf_path = source_file_to_abs_path(&sf);

                deleted_ts_files.shift_remove(&sf_path);

                if old_files_set.contains(&sf) {
                    // Same `SourceFile` AST identity as the previous program: check optional
                    // version map in case host mutated version metadata without replacing identity.
                    let (Some(old_ver_map), Some(new_ver_map)) =
                        (old_versions, new_versions.as_ref())
                    else {
                        continue;
                    };

                    match (old_ver_map.get(&sf_path), new_ver_map.get(&sf_path)) {
                        (Some(old_v), Some(new_v)) if old_v == new_v => continue,
                        (None, None) if sf.is_declaration_file() => continue,
                        _ => {}
                    }
                }

                // Bail out to a fresh build if any `.d.ts` declaration file changed, since the
                // semantic dependency graph does not diff external `.d.ts` changes.
                if sf.is_declaration_file() {
                    return Self::fresh(new_versions);
                }

                physically_changed_ts_files.insert(sf_path);
            }

            for deleted_path in &deleted_ts_files {
                let resolved_deleted = path_str_to_abs_path(deleted_path.as_str());
                physically_changed_ts_files.shift_remove(&resolved_deleted);
                physically_changed_ts_files.shift_remove(deleted_path);
            }

            let dep_graph = FileDependencyGraph::new();
            let mut logically_changed_ts_files = dep_graph.update_with_physical_changes(
                &prior_analysis.dep_graph,
                &physically_changed_ts_files,
                &deleted_ts_files,
                &changed_resource_files,
            );

            for sf_path in &physically_changed_ts_files {
                logically_changed_ts_files.insert(sf_path.clone());
            }

            let step_physical = physically_changed_ts_files.clone();
            let state = IncrementalState::Delta(DeltaIncrementalState {
                last_analyzed_state: Arc::clone(&prior_analysis),
                physically_changed_ts_files,
                changed_resource_files,
            });

            Self::new_internal(
                state,
                dep_graph,
                new_versions,
                Some(IncrementalStep {
                    prior_state: prior_analysis,
                    logically_changed_ts_files,
                    physically_changed_ts_files: step_physical,
                    deleted_ts_files,
                }),
            )
        })
    }

    /// Alias for [`Self::incremental`] reconciling an incoming `Program` with a prior state.
    pub fn reconcile(
        program: &Program,
        new_versions: Option<IndexMap<AbsoluteFsPath, String>>,
        old_program: &Program,
        old_state: &IncrementalState<AnalysisT, FileTypeCheckDataT>,
        modified_resource_files: Option<&IndexSet<AbsoluteFsPath>>,
        perf: &dyn PerfRecorder,
    ) -> Self {
        Self::incremental(
            program,
            new_versions,
            old_program,
            old_state,
            modified_resource_files,
            perf,
        )
    }

    /// Returns a snapshot of the current [`IncrementalState`].
    pub fn state(&self) -> IncrementalState<AnalysisT, FileTypeCheckDataT> {
        self.inner
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .state
            .clone()
    }

    /// Mutates the [`SemanticDepGraphUpdater`] during the `Analysis` phase.
    ///
    /// # Panics
    /// Panics if called after `record_successful_analysis` has transitioned the compilation out
    /// of the `Analysis` phase.
    pub fn with_semantic_dep_graph_updater<R>(
        &self,
        f: impl FnOnce(&mut SemanticDepGraphUpdater) -> R,
    ) -> R {
        let mut guard = self
            .inner
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match &mut guard.phase {
            Phase::Analysis {
                semantic_dep_graph_updater,
            } => f(semantic_dep_graph_updater),
            Phase::TypeCheckAndEmit { .. } => {
                panic!("AssertionError: Cannot update the SemanticDepGraph after analysis completes")
            }
        }
    }

    /// Returns the set of logically changed `.ts` files computed during reconciliation (empty on
    /// a fresh compilation).
    pub fn logically_changed_ts_files(&self) -> IndexSet<AbsoluteFsPath> {
        self.step
            .as_ref()
            .map_or_else(IndexSet::new, |s| s.logically_changed_ts_files.clone())
    }

    /// Returns whether this compilation is a fresh build (`step.is_none()`).
    #[inline]
    pub fn is_fresh(&self) -> bool {
        self.step.is_none()
    }

    /// Returns physically changed and deleted `.ts` files computed during reconciliation.
    pub fn physically_changed_and_deleted_ts_files(
        &self,
    ) -> (IndexSet<AbsoluteFsPath>, IndexSet<AbsoluteFsPath>) {
        self.step.as_ref().map_or_else(
            || (IndexSet::new(), IndexSet::new()),
            |s| {
                (
                    s.physically_changed_ts_files.clone(),
                    s.deleted_ts_files.clone(),
                )
            },
        )
    }

    /// Transitions an already-analyzed [`IncrementalCompilation`] in place for a resource-only
    /// (`CompilationTicket::IncrementalResource`) rebuild, preserving `emitted` for all unaffected
    /// `.ts` files so [`Self::safe_to_skip_emit`] skips every unaffected file.
    pub fn record_resource_only_invalidation(
        &mut self,
        affected_ts_files: &IndexSet<AbsoluteFsPath>,
    ) {
        let mut guard = self
            .inner
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let IncrementalState::Analyzed(ref mut arc_state) = guard.state else {
            return;
        };
        let mut updated_emitted = arc_state.emitted.clone();
        for p in affected_ts_files {
            updated_emitted.shift_remove(p);
        }
        Arc::make_mut(arc_state).emitted = updated_emitted;
        let snapshot = Arc::clone(arc_state);

        let mut merged_emit = affected_ts_files.clone();
        let mut merged_tc = affected_ts_files.clone();
        if let Phase::TypeCheckAndEmit {
            needs_emit,
            needs_type_check_emit,
        } = &guard.phase
        {
            for p in needs_emit {
                merged_emit.insert(p.clone());
            }
            for p in needs_type_check_emit {
                merged_tc.insert(p.clone());
            }
        }
        guard.phase = Phase::TypeCheckAndEmit {
            needs_emit: merged_emit,
            needs_type_check_emit: merged_tc,
        };
        drop(guard);

        self.step = Some(IncrementalStep {
            prior_state: snapshot,
            logically_changed_ts_files: affected_ts_files.clone(),
            physically_changed_ts_files: IndexSet::new(),
            deleted_ts_files: IndexSet::new(),
        });
    }

    /// Finalizes the semantic dependency graph and transitions this compilation from `Analysis`
    /// to `TypeCheckAndEmit`, recording analyzed trait records from `provider`.
    ///
    /// Mirrors `IncrementalCompilation.recordSuccessfulAnalysis`.
    pub fn record_successful_analysis<PProvider: AnalyzedRecordsProvider<AnalysisT> + ?Sized>(
        &self,
        provider: &PProvider,
    ) {
        let analyzed_records = provider.get_analyzed_records();
        let mut guard = self
            .inner
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        let updater = match std::mem::replace(
            &mut guard.phase,
            Phase::TypeCheckAndEmit {
                needs_emit: IndexSet::new(),
                needs_type_check_emit: IndexSet::new(),
            },
        ) {
            Phase::Analysis {
                semantic_dep_graph_updater,
            } => semantic_dep_graph_updater,
            other @ Phase::TypeCheckAndEmit { .. } => {
                guard.phase = other;
                panic!(
                    "AssertionError: Incremental compilation in phase TypeCheckAndEmit, expected Analysis"
                );
            }
        };

        let result = (*updater).finalize();

        let mut emitted = match &self.step {
            None => IndexSet::new(),
            Some(step) => {
                let mut set = step.prior_state.emitted.clone();
                for sf_path in &step.logically_changed_ts_files {
                    set.shift_remove(sf_path);
                }
                for sf_path in &result.needs_emit {
                    set.shift_remove(sf_path);
                }
                set
            }
        };
        let _ = &mut emitted;

        let prior_shims = self
            .step
            .as_ref()
            .map_or_else(IndexMap::new, |s| s.prior_state.type_check_shim_texts.clone());

        let analyzed_state = Arc::new(AnalyzedIncrementalState {
            dep_graph: self.dep_graph.clone(),
            semantic_dep_graph: result.new_graph,
            prior_analysis: analyzed_records,
            type_check_results: None,
            emitted,
            versions: self.versions.clone(),
            type_check_shim_texts: prior_shims,
        });

        guard.state = IncrementalState::Analyzed(analyzed_state);
        guard.phase = Phase::TypeCheckAndEmit {
            needs_emit: result.needs_emit,
            needs_type_check_emit: result.needs_type_check_emit,
        };
    }

    /// Records the latest rendered `.ngtypecheck.ts` shim contents on the analyzed state.
    pub fn record_type_check_shim_texts(&self, shims: IndexMap<AbsoluteFsPath, String>) {
        let mut guard = self
            .inner
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let IncrementalState::Analyzed(ref mut arc_state) = guard.state {
            Arc::make_mut(arc_state).type_check_shim_texts = shims;
        }
    }

    /// Marks `sf` as having been emitted in this compilation.
    ///
    /// Mirrors `IncrementalCompilation.recordSuccessfulEmit`.
    pub fn record_successful_emit(&self, sf: P<SourceFile>) {
        let sf_path = source_file_to_abs_path(&sf);
        let mut guard = self
            .inner
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let IncrementalState::Analyzed(ref mut arc_state) = guard.state else {
            panic!("AssertionError: Expected successfully analyzed compilation.");
        };
        Arc::make_mut(arc_state).emitted.insert(sf_path);
    }

    /// Determines whether emitting `sf` can be safely skipped because neither `sf` nor any of its
    /// file/resource/semantic dependencies changed since it was last emitted.
    ///
    /// Mirrors `IncrementalCompilation.safeToSkipEmit`.
    pub fn safe_to_skip_emit(&self, sf: P<SourceFile>) -> bool {
        let Some(step) = &self.step else {
            return false;
        };

        let sf_path = source_file_to_abs_path(&sf);
        if step.logically_changed_ts_files.contains(&sf_path) {
            return false;
        }

        let guard = self
            .inner
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Phase::TypeCheckAndEmit { needs_emit, .. } = &guard.phase else {
            panic!("AssertionError: Expected successful analysis before attempting to emit files");
        };

        if needs_emit.contains(&sf_path) {
            return false;
        }

        step.prior_state.emitted.contains(&sf_path)
    }

    /// Returns the files invalidated semantically for emit (`needsEmit`).
    pub fn semantic_needs_emit(&self) -> IndexSet<AbsoluteFsPath> {
        let guard = self
            .inner
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match &guard.phase {
            Phase::TypeCheckAndEmit { needs_emit, .. } => needs_emit.clone(),
            Phase::Analysis { .. } => {
                panic!("AssertionError: Expected successful analysis before querying needs_emit")
            }
        }
    }

    /// Returns the files invalidated semantically for TCB regeneration (`needsTypeCheckEmit`).
    pub fn semantic_needs_type_check_emit(&self) -> IndexSet<AbsoluteFsPath> {
        let guard = self
            .inner
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match &guard.phase {
            Phase::TypeCheckAndEmit {
                needs_type_check_emit,
                ..
            } => needs_type_check_emit.clone(),
            Phase::Analysis { .. } => {
                panic!(
                    "AssertionError: Expected successful analysis before querying needs_type_check_emit"
                )
            }
        }
    }
}

fn run_in_perf_phase<T>(perf: &dyn PerfRecorder, phase: PerfPhase, f: impl FnOnce() -> T) -> T {
    struct Guard<'a> {
        perf: &'a dyn PerfRecorder,
        prev: PerfPhase,
    }
    impl Drop for Guard<'_> {
        fn drop(&mut self) {
            self.perf.phase(self.prev);
        }
    }

    if !perf.is_active() {
        return f();
    }
    let prev = perf.phase(phase);
    let _guard = Guard { perf, prev };
    f()
}

impl<AnalysisT: Clone, FileTypeCheckDataT: ReusableTypeCheckData>
    IncrementalBuild<AnalysisT, FileTypeCheckDataT>
    for IncrementalCompilation<AnalysisT, FileTypeCheckDataT>
{
    fn prior_analysis_for(&self, sf: P<SourceFile>) -> Option<Vec<AnalysisT>> {
        let step = self.step.as_ref()?;
        let sf_path = source_file_to_abs_path(&sf);
        if step.logically_changed_ts_files.contains(&sf_path) {
            return None;
        }
        step.prior_state.prior_analysis.get(&sf).cloned()
    }

    fn prior_type_checking_results_for(&self, sf: P<SourceFile>) -> Option<FileTypeCheckDataT> {
        let guard = self
            .inner
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Phase::TypeCheckAndEmit {
            needs_type_check_emit,
            ..
        } = &guard.phase
        else {
            panic!("AssertionError: Expected successfully analyzed compilation.");
        };

        let step = self.step.as_ref()?;
        let sf_path = source_file_to_abs_path(&sf);

        if step.logically_changed_ts_files.contains(&sf_path)
            || needs_type_check_emit.contains(&sf_path)
        {
            return None;
        }

        let prior_results = step
            .prior_state
            .type_check_results
            .as_ref()?
            .get(&sf_path)?;
        if prior_results.has_inlines() {
            return None;
        }

        Some(prior_results.clone())
    }

    fn record_successful_type_check(&self, results: IndexMap<AbsoluteFsPath, FileTypeCheckDataT>) {
        let mut guard = self
            .inner
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        assert!(
            matches!(guard.phase, Phase::TypeCheckAndEmit { .. }),
            "AssertionError: Incremental compilation in phase Analysis, expected TypeCheckAndEmit"
        );
        let IncrementalState::Analyzed(ref mut arc_state) = guard.state else {
            panic!("AssertionError: Expected successfully analyzed compilation.");
        };
        Arc::make_mut(arc_state).type_check_results = Some(results);
    }
}
