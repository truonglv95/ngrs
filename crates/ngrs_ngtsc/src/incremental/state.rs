//! State types persisted across incremental Angular builds.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/incremental/src/state.ts`.

use std::sync::Arc;

use indexmap::{IndexMap, IndexSet};
use tsrs_ast::SourceFile;
use tsrs_core::P;

use super::dependency_tracking::FileDependencyGraph;
use super::semantic_graph::SemanticDepGraph;
use crate::file_system::AbsoluteFsPath;

/// Discriminant of [`IncrementalState`].
///
/// Mirrors `IncrementalStateKind` in `@angular/compiler-cli/src/ngtsc/incremental/src/state.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IncrementalStateKind {
    Fresh,
    Delta,
    Analyzed,
}

/// State captured from a compilation that completed analysis successfully and can serve as a
/// starting point for a future incremental build.
///
/// Mirrors `AnalyzedIncrementalState` in
/// `@angular/compiler-cli/src/ngtsc/incremental/src/state.ts`.
#[derive(Debug, Clone)]
pub struct AnalyzedIncrementalState<AnalysisT = (), FileTypeCheckDataT = ()> {
    /// Dependency graph extracted from the build, used to determine logical impact of physical
    /// file changes.
    pub dep_graph: FileDependencyGraph<P<SourceFile>>,

    /// Semantic dependency graph used for fine-grained comparison of Angular decorated classes.
    pub semantic_dep_graph: SemanticDepGraph,

    /// Trait analysis data from the prior compilation per `SourceFile`.
    pub prior_analysis: IndexMap<P<SourceFile>, Vec<AnalysisT>>,

    /// Generated template type-checking data produced as part of this compilation, or `None` if
    /// type-checking was not (yet) performed.
    pub type_check_results: Option<IndexMap<AbsoluteFsPath, FileTypeCheckDataT>>,

    /// Cumulative set of source file paths definitively emitted by this compilation or carried
    /// forward from a prior one.
    pub emitted: IndexSet<AbsoluteFsPath>,

    /// Map of source file paths to their file versions as seen in this compilation.
    pub versions: Option<IndexMap<AbsoluteFsPath, String>>,

    /// Rendered `.ngtypecheck.ts` shim contents captured from the latest type-check program so
    /// subsequent incremental builds can carry unchanged TCB shims forward in-memory.
    pub type_check_shim_texts: IndexMap<AbsoluteFsPath, String>,
}

/// Incremental state for a compilation that has not yet completed its own analysis, carrying
/// forward the cumulative physical delta relative to `last_analyzed_state` so failed intermediate
/// builds never lose change tracking.
///
/// Mirrors `DeltaIncrementalState` in
/// `@angular/compiler-cli/src/ngtsc/incremental/src/state.ts`.
#[derive(Debug, Clone)]
pub struct DeltaIncrementalState<AnalysisT = (), FileTypeCheckDataT = ()> {
    /// Most recent ancestor state that completed analysis successfully.
    pub last_analyzed_state: Arc<AnalyzedIncrementalState<AnalysisT, FileTypeCheckDataT>>,

    /// Cumulative `.ts` file paths physically changed since `last_analyzed_state`.
    pub physically_changed_ts_files: IndexSet<AbsoluteFsPath>,

    /// Cumulative resource file paths changed since `last_analyzed_state`.
    pub changed_resource_files: IndexSet<AbsoluteFsPath>,
}

/// State produced by a compilation that is usable as the starting point for a subsequent build.
///
/// Mirrors `IncrementalState` in `@angular/compiler-cli/src/ngtsc/incremental/src/state.ts`.
#[derive(Debug, Clone)]
pub enum IncrementalState<AnalysisT = (), FileTypeCheckDataT = ()> {
    /// Placeholder state for a fresh compilation that has never been successfully analyzed.
    Fresh,
    /// Delta state relative to an earlier analyzed compilation.
    Delta(DeltaIncrementalState<AnalysisT, FileTypeCheckDataT>),
    /// Successfully analyzed compilation state.
    Analyzed(Arc<AnalyzedIncrementalState<AnalysisT, FileTypeCheckDataT>>),
}

impl<AnalysisT, FileTypeCheckDataT> IncrementalState<AnalysisT, FileTypeCheckDataT> {
    /// Returns the [`IncrementalStateKind`] discriminant of this state.
    #[inline]
    pub fn kind(&self) -> IncrementalStateKind {
        match self {
            Self::Fresh => IncrementalStateKind::Fresh,
            Self::Delta(_) => IncrementalStateKind::Delta,
            Self::Analyzed(_) => IncrementalStateKind::Analyzed,
        }
    }

    /// Returns a reference to the [`AnalyzedIncrementalState`] if in `Analyzed` state.
    #[inline]
    pub fn as_analyzed(&self) -> Option<&Arc<AnalyzedIncrementalState<AnalysisT, FileTypeCheckDataT>>> {
        match self {
            Self::Analyzed(state) => Some(state),
            _ => None,
        }
    }

    /// Returns a reference to the [`DeltaIncrementalState`] if in `Delta` state.
    #[inline]
    pub fn as_delta(&self) -> Option<&DeltaIncrementalState<AnalysisT, FileTypeCheckDataT>> {
        match self {
            Self::Delta(delta) => Some(delta),
            _ => None,
        }
    }

    /// Returns any rendered `.ngtypecheck.ts` shim texts persisted from the last analyzed build.
    #[inline]
    pub fn prior_type_check_shim_texts(&self) -> Option<&IndexMap<AbsoluteFsPath, String>> {
        match self {
            Self::Analyzed(state) => Some(&state.type_check_shim_texts),
            Self::Delta(delta) => Some(&delta.last_analyzed_state.type_check_shim_texts),
            Self::Fresh => None,
        }
    }
}
